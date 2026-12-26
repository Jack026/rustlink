//! Full live RustLink CLI — QUIC (`quinn`) + TCP/TLS 1.3 (`rustls`) file sharing, mDNS/UDP
//! discovery, QR pairing generation, DPAPI identity storage, loopback benchmarks, and diagnostics.

#![forbid(unsafe_code)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use core::net::{IpAddr, Ipv4Addr, SocketAddr};
use rustlink_clipboard::{ClipboardConfig, ClipboardEvent, ClipboardPayload, ClipboardSyncEngine};
use rustlink_compression::{decide_compression, DecompressionLimits};
use rustlink_core::{
    CapabilityFlags, ConflictPolicy, DeviceId, DeviceKind, Endpoint, EndpointKind, EventId,
    FileKind, PairingSessionId, SafeRelativePath, TransferId, PROTOCOL_VERSION_CURRENT,
};
use rustlink_diagnostics::{DiagnosticBuffer, LogLevel};
use rustlink_discovery::{
    detect_local_endpoints, listen_udp_beacons, send_udp_beacon, DiscoveryBeacon,
    DiscoveryRegistry, DiscoverySource, MdnsService, DEFAULT_DISCOVERY_PORT, DEFAULT_TRANSFER_PORT,
};
use rustlink_pairing::{format_sas_code, QrMatrix, QrPairingPayload};
use rustlink_platform_android::{clipboard_strategy, AndroidClipboardStrategy};
use rustlink_platform_windows::recommended_firewall_rules;
use rustlink_protocol::{
    BatchOfferMsg, ClipboardWireKind, ClipboardWireMsg, Frame, FrameFlags, FrameType, HelloMsg,
    TransferOfferMsg,
};
use rustlink_security::{
    blake3_hash, pairing_sas_digest, CryptoProvider, DeviceIdentity, PeerPinPolicy, ReplayWindow,
    TrustStore, TrustedPeer,
};
use rustlink_storage::{collect_batch_items, BatchSourceItem, LocalDiskStorage};
use rustlink_transfer::{
    choose_chunk_size, chunk_count_for_file, receive_batch_stream, receive_file_offer_frame,
    receive_file_stream, receive_stripe_lane, receive_stripe_lane_with_batch, send_batch_stream,
    send_file_stream, send_file_striped_tcp, ApprovedBatches, StripeCoordinator, StripedTarget,
    DEFAULT_STRIPE_LANES, MAX_CHUNK_BYTES, MIN_STRIPE_FILE_BYTES,
};
use rustlink_transport::{rank_links, read_frame, write_frame, LinkMetrics, QuicNode, TcpTlsNode};
use rustlink_ui::{format_bytes, format_speed};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn load_or_create_identity(alias: &str) -> Result<DeviceIdentity, String> {
    #[cfg(windows)]
    {
        use rustlink_security::KeyStore;
        let dir = rustlink_platform_windows::default_app_data_dir().join("keys");
        if let Ok(ks) = rustlink_platform_windows::DpapiKeyStore::open(&dir) {
            if let Ok(Some(bytes)) = ks.load_secret("identity_ed25519") {
                if let Ok(id) = DeviceIdentity::from_pkcs8_der(bytes, alias) {
                    return Ok(id);
                }
            }
            let id = DeviceIdentity::generate(alias).map_err(|e| e.to_string())?;
            let _ = ks.store_secret("identity_ed25519", id.pkcs8_der());
            return Ok(id);
        }
    }
    DeviceIdentity::generate(alias).map_err(|e| e.to_string())
}

fn default_alias() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "RustLink-Node".to_owned())
}

fn default_caps() -> CapabilityFlags {
    CapabilityFlags::default_caps()
}

fn build_qr(identity: &DeviceIdentity, port: u16) -> Result<(QrPairingPayload, String), String> {
    let mut endpoints = detect_local_endpoints(port);
    if endpoints.is_empty() {
        endpoints.push(Endpoint {
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            kind: EndpointKind::ManualIp,
            supports_quic: true,
            supports_tcp_tls: true,
        });
    }
    let session_id =
        PairingSessionId::from_bytes(identity.random_bytes().map_err(|e| e.to_string())?);
    let nonce = identity.random_bytes::<16>().map_err(|e| e.to_string())?;
    let payload = QrPairingPayload {
        version: PROTOCOL_VERSION_CURRENT,
        session_id,
        device_id: identity.local_device_id(),
        nonce,
        expires_at_unix_secs: now_unix_secs().saturating_add(180),
        capabilities: default_caps(),
        endpoints,
    };
    let uri = payload.encode_uri().map_err(|e| e.to_string())?;
    Ok((payload, uri))
}

#[allow(clippy::too_many_arguments)]
async fn handle_incoming_stream<S>(
    mut stream: S,
    peer_id: DeviceId,
    storage: Arc<LocalDiskStorage>,
    stripes: Arc<StripeCoordinator>,
    approved_batches: Arc<ApprovedBatches>,
    local_identity: Arc<DeviceIdentity>,
    auto_accept: bool,
    transport_label: &'static str,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let first = match read_frame(&mut stream).await {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "[{transport_label}] peer {} read error: {e}",
                peer_id.short_hex()
            );
            return;
        }
    };

    match first.header.frame_type {
        FrameType::Hello => {
            if let Ok(hello) = HelloMsg::decode(&first.payload) {
                let sas_digest =
                    pairing_sas_digest(&local_identity.local_device_id(), &peer_id, &[0u8; 16]);
                println!(
                    "[{transport_label}] Connected peer '{}' ({}) SAS={}",
                    hello.alias,
                    peer_id.short_hex(),
                    format_sas_code(&sas_digest)
                );
            }
            let reply = HelloMsg {
                device_id: local_identity.local_device_id(),
                alias: local_identity.alias().to_owned(),
                kind: if cfg!(windows) {
                    DeviceKind::Windows
                } else {
                    DeviceKind::Cli
                },
                capabilities: default_caps(),
                listen_port: DEFAULT_TRANSFER_PORT,
            };
            if let Ok(bytes) = reply.encode() {
                if let Ok(f) = Frame::new(FrameType::Hello, FrameFlags::default(), 0, bytes) {
                    let _ = write_frame(&mut stream, &f).await;
                }
            }
            let next = match read_frame(&mut stream).await {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("[{transport_label}] Stream read error: {e}");
                    return;
                }
            };
            match next.header.frame_type {
                FrameType::BatchOffer => {
                    let offer = match BatchOfferMsg::decode(&next.payload) {
                        Ok(o) => o,
                        Err(e) => {
                            eprintln!("[{transport_label}] Invalid BatchOffer: {e}");
                            return;
                        }
                    };
                    match receive_batch_stream(
                        &mut stream,
                        next.header.stream_id,
                        offer,
                        peer_id,
                        &storage,
                        &approved_batches,
                        ConflictPolicy::KeepBoth,
                        |batch_offer| {
                            println!(
                                "[{transport_label}] Incoming batch: {} item(s) ({}) from {}",
                                batch_offer.items.len(),
                                format_bytes(batch_offer.total_bytes),
                                peer_id.short_hex()
                            );
                            if auto_accept {
                                true
                            } else {
                                eprintln!("  Use --auto-accept for non-interactive CLI receiving.");
                                false
                            }
                        },
                        |p| {
                            println!(
                                "  [{}/{}] [{}] {} / {} ({})",
                                p.current_index.saturating_add(1),
                                p.total_items,
                                p.current_relative_path,
                                format_bytes(p.transferred_bytes),
                                format_bytes(p.total_bytes),
                                format_speed(p.avg_speed_bps)
                            );
                        },
                    )
                    .await
                    {
                        Ok(out) => println!(
                            "[{transport_label}] DONE batch {} item(s) ({}) in {} ms",
                            out.completed_items,
                            format_bytes(out.total_bytes_transferred),
                            out.elapsed_ms
                        ),
                        Err(e) => eprintln!("[{transport_label}] Batch transfer failed: {e}"),
                    }
                }
                FrameType::TransferOffer => {
                    let offer = match TransferOfferMsg::decode(&next.payload) {
                        Ok(o) => o,
                        Err(e) => {
                            eprintln!("[{transport_label}] Invalid TransferOffer: {e}");
                            return;
                        }
                    };
                    match receive_file_offer_frame(
                        &mut stream,
                        next.header.stream_id,
                        offer,
                        &storage,
                        ConflictPolicy::KeepBoth,
                        |offer| {
                            println!(
                                "[{transport_label}] Incoming file '{}' ({}) from {}",
                                offer.relative_path,
                                format_bytes(offer.size_bytes),
                                peer_id.short_hex()
                            );
                            if auto_accept {
                                true
                            } else {
                                eprintln!("  Use --auto-accept for non-interactive CLI receiving.");
                                false
                            }
                        },
                        |p| {
                            println!(
                                "  [{}] {} / {} ({})",
                                p.relative_path,
                                format_bytes(p.transferred_bytes),
                                format_bytes(p.total_bytes),
                                format_speed(p.avg_speed_bps)
                            );
                        },
                    )
                    .await
                    {
                        Ok(out) => println!(
                            "[{transport_label}] DONE '{}' ({}) BLAKE3={} in {} ms",
                            out.saved_path
                                .as_ref()
                                .and_then(|p| p.file_name())
                                .and_then(|n| n.to_str())
                                .unwrap_or("skipped"),
                            format_bytes(out.total_bytes),
                            &out.blake3_hex[..16.min(out.blake3_hex.len())],
                            out.elapsed_ms
                        ),
                        Err(e) => eprintln!("[{transport_label}] Transfer failed: {e}"),
                    }
                }
                FrameType::ClipboardEvent => {
                    if let Ok(msg) = ClipboardWireMsg::decode(&next.payload) {
                        if !msg.marked_sensitive && msg.kind == ClipboardWireKind::PlainText {
                            let text = String::from_utf8_lossy(&msg.payload);
                            println!(
                                "[{transport_label}] Clipboard received from {} ({} bytes)",
                                peer_id.short_hex(),
                                text.len()
                            );
                            #[cfg(windows)]
                            {
                                use rustlink_clipboard::ClipboardProvider;
                                let _ = rustlink_platform_windows::WindowsClipboard
                                    .write_current(&ClipboardPayload::Text(text.into_owned()));
                            }
                        }
                    }
                }
                FrameType::Close => {}
                other => {
                    eprintln!("[{transport_label}] Unexpected post-hello frame: {other:?}");
                }
            }
        }
        FrameType::StripeLane => {
            match receive_stripe_lane_with_batch(
                &mut stream,
                &first.payload,
                &storage,
                &stripes,
                ConflictPolicy::KeepBoth,
                peer_id,
                &approved_batches,
                |rel, sz| {
                    println!(
                        "[{transport_label}-STRIPE] Incoming '{}' ({}) from {}",
                        rel,
                        format_bytes(sz),
                        peer_id.short_hex()
                    );
                    if auto_accept {
                        true
                    } else {
                        eprintln!("  Use --auto-accept for non-interactive CLI receiving.");
                        false
                    }
                },
            )
            .await
            {
                Ok(Some(out)) => println!(
                    "[{transport_label}-STRIPE] DONE '{}' ({}) BLAKE3={} in {} ms",
                    out.saved_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("skipped"),
                    format_bytes(out.total_bytes),
                    &out.blake3_hex[..16.min(out.blake3_hex.len())],
                    out.elapsed_ms
                ),
                Ok(None) => {}
                Err(e) => eprintln!("[{transport_label}-STRIPE] Lane failed: {e}"),
            }
        }
        FrameType::ClipboardEvent => {
            if let Ok(msg) = ClipboardWireMsg::decode(&first.payload) {
                if msg.marked_sensitive {
                    println!("[{transport_label}] Skipped sensitive clipboard event.");
                    return;
                }
                if msg.kind == ClipboardWireKind::PlainText {
                    let text = String::from_utf8_lossy(&msg.payload);
                    println!(
                        "[{transport_label}] Clipboard received from {} ({} bytes)",
                        peer_id.short_hex(),
                        text.len()
                    );
                    #[cfg(windows)]
                    {
                        use rustlink_clipboard::ClipboardProvider;
                        let _ = rustlink_platform_windows::WindowsClipboard
                            .write_current(&ClipboardPayload::Text(text.into_owned()));
                    }
                }
            }
        }
        other => {
            eprintln!("[{transport_label}] Unexpected initial frame: {other:?}");
        }
    }
}

async fn cmd_serve(port: u16, download_dir: PathBuf, auto_accept: bool) -> Result<(), String> {
    let alias = default_alias();
    let identity = Arc::new(load_or_create_identity(&alias)?);
    let storage = Arc::new(LocalDiskStorage::open(&download_dir).map_err(|e| e.to_string())?);
    let stripes = Arc::new(StripeCoordinator::new());
    let approved_batches = Arc::new(ApprovedBatches::new());
    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);

    let quic = Arc::new(
        QuicNode::bind_server(
            bind_addr,
            &identity,
            Arc::new(PeerPinPolicy::InteractivePairing),
        )
        .map_err(|e| e.to_string())?,
    );
    let tcp = Arc::new(
        TcpTlsNode::bind_server(
            bind_addr,
            &identity,
            Arc::new(PeerPinPolicy::InteractivePairing),
        )
        .await
        .map_err(|e| e.to_string())?,
    );

    println!("RustLink Server listening on 0.0.0.0:{port} (QUIC/UDP + TLS 1.3/TCP)");
    println!("Device ID: {}", identity.local_device_id().short_hex());
    println!("Downloads: {}", storage.root().display());
    println!("Auto-accept: {auto_accept}");

    let (_qr, uri) = build_qr(&identity, port)?;
    println!("Pairing URI: {uri}");
    if let Ok(mat) = QrMatrix::from_payload(&uri) {
        print!("{}", mat.to_terminal_string());
    }

    // Best-effort mDNS + UDP beacon announcements.
    let mdns = MdnsService::advertise(
        identity.local_device_id(),
        identity.alias(),
        if cfg!(windows) {
            DeviceKind::Windows
        } else {
            DeviceKind::Cli
        },
        default_caps(),
        port,
    )
    .ok();
    let _ = send_udp_beacon(
        identity.local_device_id(),
        identity.alias(),
        if cfg!(windows) {
            DeviceKind::Windows
        } else {
            DeviceKind::Cli
        },
        default_caps(),
        port,
        DEFAULT_DISCOVERY_PORT,
    );

    let q_id = identity.clone();
    let q_st = storage.clone();
    let q_sp = stripes.clone();
    let q_ab = approved_batches.clone();
    let q_node = quic.clone();
    let quic_task = tokio::spawn(async move {
        loop {
            match q_node.accept().await {
                Ok((conn, peer_id)) => {
                    let st = q_st.clone();
                    let sp = q_sp.clone();
                    let ab = q_ab.clone();
                    let id = q_id.clone();
                    tokio::spawn(async move {
                        if let Ok((send, recv)) = conn.accept_bi().await {
                            let joined = tokio::io::join(recv, send);
                            handle_incoming_stream(
                                joined,
                                peer_id,
                                st,
                                sp,
                                ab,
                                id,
                                auto_accept,
                                "QUIC",
                            )
                            .await;
                            let _ =
                                tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
                        }
                    });
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
        }
    });

    let t_id = identity.clone();
    let t_st = storage.clone();
    let t_sp = stripes;
    let t_ab = approved_batches;
    let tcp_task = tokio::spawn(async move {
        loop {
            match tcp.accept().await {
                Ok((tls, peer_id)) => {
                    let st = t_st.clone();
                    let sp = t_sp.clone();
                    let ab = t_ab.clone();
                    let id = t_id.clone();
                    tokio::spawn(async move {
                        handle_incoming_stream(
                            tls,
                            peer_id,
                            st,
                            sp,
                            ab,
                            id,
                            auto_accept,
                            "TCP-TLS",
                        )
                        .await;
                    });
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
        }
    });

    println!("Press Ctrl+C to stop.");
    let _ = tokio::signal::ctrl_c().await;
    quic.close();
    quic_task.abort();
    tcp_task.abort();
    if let Some(m) = mdns {
        m.shutdown();
    }
    Ok(())
}

async fn send_over_stream<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    mut stream: S,
    identity: &DeviceIdentity,
    file_path: &Path,
    rel: SafeRelativePath,
    label: &str,
) -> Result<(), String> {
    let hello = HelloMsg {
        device_id: identity.local_device_id(),
        alias: identity.alias().to_owned(),
        kind: if cfg!(windows) {
            DeviceKind::Windows
        } else {
            DeviceKind::Cli
        },
        capabilities: default_caps(),
        listen_port: DEFAULT_TRANSFER_PORT,
    };
    write_frame(
        &mut stream,
        &Frame::new(
            FrameType::Hello,
            FrameFlags::default(),
            0,
            hello.encode().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
    )
    .await
    .map_err(|e| e.to_string())?;
    let _peer_hello = read_frame(&mut stream).await.map_err(|e| e.to_string())?;

    let tid = TransferId::from_bytes(identity.random_bytes().map_err(|e| e.to_string())?);
    let outcome = send_file_stream(&mut stream, tid, file_path, rel, 1, true, None, |p| {
        println!(
            "[{label}] {} / {} ({})",
            format_bytes(p.transferred_bytes),
            format_bytes(p.total_bytes),
            format_speed(p.avg_speed_bps)
        );
    })
    .await
    .map_err(|e| e.to_string())?;

    println!(
        "[{label}] SENT {} in {} ms | BLAKE3={} | zstd saved={}",
        format_bytes(outcome.total_bytes),
        outcome.elapsed_ms,
        &outcome.blake3_hex[..16.min(outcome.blake3_hex.len())],
        format_bytes(outcome.bytes_saved_by_compression)
    );
    Ok(())
}

async fn send_batch_over_stream<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    mut stream: S,
    identity: &DeviceIdentity,
    items: &[BatchSourceItem],
    striped: Option<StripedTarget>,
    label: &str,
) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;

    let hello = HelloMsg {
        device_id: identity.local_device_id(),
        alias: identity.alias().to_owned(),
        kind: if cfg!(windows) {
            DeviceKind::Windows
        } else {
            DeviceKind::Cli
        },
        capabilities: default_caps(),
        listen_port: DEFAULT_TRANSFER_PORT,
    };
    write_frame(
        &mut stream,
        &Frame::new(
            FrameType::Hello,
            FrameFlags::default(),
            0,
            hello.encode().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
    )
    .await
    .map_err(|e| e.to_string())?;
    let peer_hello_frame = read_frame(&mut stream).await.map_err(|e| e.to_string())?;
    let peer_caps = if peer_hello_frame.header.frame_type == FrameType::Hello {
        HelloMsg::decode(&peer_hello_frame.payload)
            .map(|h| h.capabilities)
            .unwrap_or_else(|_| CapabilityFlags::default())
    } else {
        CapabilityFlags::default()
    };

    let batch_id = TransferId::from_bytes(identity.random_bytes().map_err(|e| e.to_string())?);
    let outcome = send_batch_stream(
        &mut stream,
        batch_id,
        items,
        peer_caps,
        striped,
        true,
        None,
        |p| {
            println!(
                "[{label}] [{}/{}] [{}] {} / {} ({})",
                p.current_index.saturating_add(1),
                p.total_items,
                p.current_relative_path,
                format_bytes(p.transferred_bytes),
                format_bytes(p.total_bytes),
                format_speed(p.avg_speed_bps)
            );
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let _ = stream.shutdown().await;
    if let Some(err) = outcome.error {
        return Err(format!(
            "batch stopped after {}/{} item(s): {err}",
            outcome.completed_items,
            items.len()
        ));
    }
    println!(
        "[{label}] SENT batch {} item(s) ({}) in {} ms",
        outcome.completed_items,
        format_bytes(outcome.total_bytes_transferred),
        outcome.elapsed_ms
    );
    Ok(())
}

async fn cmd_send(addr_str: &str, paths: &[PathBuf], force_tcp: bool) -> Result<(), String> {
    let addr: SocketAddr = addr_str.parse().map_err(|e| format!("invalid addr: {e}"))?;
    let items = collect_batch_items(paths).map_err(|e| e.to_string())?;
    if items.is_empty() {
        return Err("no files found in provided path(s)".to_owned());
    }
    let identity = Arc::new(load_or_create_identity(&default_alias())?);
    let pin = Arc::new(PeerPinPolicy::InteractivePairing);

    let single_top_file =
        items.len() == 1 && !items[0].relative_path.as_unix_string().contains('/');

    if single_top_file {
        let file_path = &items[0].disk_path;
        let rel = items[0].relative_path.clone();
        let fsize = items[0].size_bytes;

        // Multi-core fast path: automatically stripe large files across 4 parallel TCP+TLS 1.3 lanes!
        if fsize >= MIN_STRIPE_FILE_BYTES {
            let tid = TransferId::from_bytes(identity.random_bytes().map_err(|e| e.to_string())?);
            match send_file_striped_tcp(
                addr,
                &identity,
                pin.clone(),
                tid,
                file_path,
                rel.clone(),
                DEFAULT_STRIPE_LANES,
            )
            .await
            {
                Ok(out) => {
                    let bps = out
                        .total_bytes
                        .saturating_mul(1000)
                        .checked_div(out.elapsed_ms.max(1))
                        .unwrap_or(0);
                    println!(
                        "[TCP-TLS-4X] SENT {} in {} ms ({}) | BLAKE3={}",
                        format_bytes(out.total_bytes),
                        out.elapsed_ms,
                        format_speed(bps),
                        &out.blake3_hex[..16.min(out.blake3_hex.len())]
                    );
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("Striped TCP unavailable ({e}), falling back to single stream...");
                }
            }
        }

        if !force_tcp {
            let client =
                QuicNode::bind_client(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0))
                    .map_err(|e| e.to_string())?;
            match client.connect(addr, &identity, pin.clone()).await {
                Ok((conn, peer_id)) => {
                    println!("Connected via QUIC/TLS 1.3 to {}", peer_id.short_hex());
                    let (send, recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
                    let res = send_over_stream(
                        tokio::io::join(recv, send),
                        &identity,
                        file_path,
                        rel,
                        "QUIC",
                    )
                    .await;
                    conn.close(0u32.into(), b"done");
                    client.close();
                    return res;
                }
                Err(e) => {
                    eprintln!("QUIC unavailable ({e}), falling back to TCP+TLS 1.3...");
                }
            }
        }

        let (tls, peer_id) = TcpTlsNode::connect(addr, &identity, pin)
            .await
            .map_err(|e| e.to_string())?;
        println!("Connected via TCP+TLS 1.3 to {}", peer_id.short_hex());
        return send_over_stream(tls, &identity, file_path, rel, "TCP-TLS").await;
    }

    let striped = Some(StripedTarget {
        addr,
        identity: identity.clone(),
        pin_policy: pin.clone(),
        lane_count: DEFAULT_STRIPE_LANES,
    });

    if !force_tcp {
        let client = QuicNode::bind_client(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0))
            .map_err(|e| e.to_string())?;
        match client.connect(addr, &identity, pin.clone()).await {
            Ok((conn, peer_id)) => {
                println!(
                    "Connected via QUIC/TLS 1.3 to {} (batch: {} item(s))",
                    peer_id.short_hex(),
                    items.len()
                );
                let (send, recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
                let res = send_batch_over_stream(
                    tokio::io::join(recv, send),
                    &identity,
                    &items,
                    striped,
                    "QUIC",
                )
                .await;
                tokio::time::sleep(Duration::from_millis(50)).await;
                conn.close(0u32.into(), b"done");
                client.close();
                return res;
            }
            Err(e) => {
                eprintln!("QUIC unavailable ({e}), falling back to TCP+TLS 1.3...");
            }
        }
    }

    let (tls, peer_id) = TcpTlsNode::connect(addr, &identity, pin)
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "Connected via TCP+TLS 1.3 to {} (batch: {} item(s))",
        peer_id.short_hex(),
        items.len()
    );
    send_batch_over_stream(tls, &identity, &items, striped, "TCP-TLS").await
}

async fn cmd_bench_loopback(size_mb: u64) -> Result<(), String> {
    let total_bytes = size_mb.saturating_mul(1024 * 1024);
    let tmp_root = std::env::temp_dir().join(format!("rustlink-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    std::fs::create_dir_all(&tmp_root).map_err(|e| e.to_string())?;
    let src_file = tmp_root.join("bench_payload.bin");
    let dst_dir = tmp_root.join("recv");

    // Generate pseudo-random incompressible payload so compression doesn't inflate numbers.
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&src_file).map_err(|e| e.to_string())?;
        let mut block = vec![0u8; 1024 * 1024];
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..size_mb {
            for chunk in block.as_chunks_mut::<8>().0 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                chunk.copy_from_slice(&state.to_le_bytes());
            }
            f.write_all(&block).map_err(|e| e.to_string())?;
        }
    }

    let server_id = Arc::new(DeviceIdentity::generate("BenchServer").map_err(|e| e.to_string())?);
    let client_id = Arc::new(DeviceIdentity::generate("BenchClient").map_err(|e| e.to_string())?);
    let storage = Arc::new(LocalDiskStorage::open(&dst_dir).map_err(|e| e.to_string())?);
    let server_pin = Arc::new(PeerPinPolicy::Exact(client_id.local_device_id()));
    let client_pin = Arc::new(PeerPinPolicy::Exact(server_id.local_device_id()));
    let rel = SafeRelativePath::parse("bench_payload.bin").map_err(|e| e.to_string())?;

    // 1. QUIC loopback
    let q_srv = QuicNode::bind_server(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        &server_id,
        server_pin.clone(),
    )
    .map_err(|e| e.to_string())?;
    let q_addr = q_srv.local_addr().map_err(|e| e.to_string())?;
    let st_q = storage.clone();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let srv_task = tokio::spawn(async move {
        let (conn, _) = q_srv.accept().await.map_err(|e| e.to_string())?;
        let (send, recv) = conn.accept_bi().await.map_err(|e| e.to_string())?;
        let mut s = tokio::io::join(recv, send);
        let res = receive_file_stream(&mut s, &st_q, ConflictPolicy::Overwrite, |_| true, |_| {})
            .await
            .map_err(|e| e.to_string());
        // Keep QUIC endpoint & connection alive until client confirms receipt of final ack.
        let _ = done_rx.await;
        drop(conn);
        q_srv.close();
        res
    });
    let q_cli = QuicNode::bind_client(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let (conn, _) = q_cli
        .connect(q_addr, &client_id, client_pin.clone())
        .await
        .map_err(|e| e.to_string())?;
    let (send, recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
    let mut s = tokio::io::join(recv, send);
    let tid1 = TransferId::from_bytes(client_id.random_bytes().map_err(|e| e.to_string())?);
    let q_send_res = send_file_stream(&mut s, tid1, &src_file, rel.clone(), 1, false, None, |_| {})
        .await
        .map_err(|e| e.to_string());
    let _ = done_tx.send(());
    let q_recv_res = srv_task.await.map_err(|e| e.to_string())?;
    let q_send = q_send_res.map_err(|se| {
        let re = q_recv_res
            .as_ref()
            .err()
            .map(String::as_str)
            .unwrap_or("ok");
        format!("QUIC sender err={se} | server err={re}")
    })?;
    let q_recv = q_recv_res.map_err(|re| format!("QUIC server err={re}"))?;
    let q_ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(1).max(1);
    q_cli.close();
    if q_send.blake3_hex != q_recv.blake3_hex {
        return Err("QUIC loopback BLAKE3 mismatch!".to_owned());
    }
    let q_bps = total_bytes
        .saturating_mul(1000)
        .checked_div(q_ms)
        .unwrap_or(0);

    // 2. TCP+TLS 1.3 loopback (1-stream)
    let t_srv = TcpTlsNode::bind_server(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        &server_id,
        server_pin.clone(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let t_addr = t_srv.local_addr().map_err(|e| e.to_string())?;
    let st_t = storage.clone();
    let tcp_task = tokio::spawn(async move {
        let (mut stream, _) = t_srv.accept().await.map_err(|e| e.to_string())?;
        receive_file_stream(
            &mut stream,
            &st_t,
            ConflictPolicy::Overwrite,
            |_| true,
            |_| {},
        )
        .await
        .map_err(|e| e.to_string())
    });
    let t1 = Instant::now();
    let (mut t_stream, _) = TcpTlsNode::connect(t_addr, &client_id, client_pin.clone())
        .await
        .map_err(|e| e.to_string())?;
    let tid2 = TransferId::from_bytes(client_id.random_bytes().map_err(|e| e.to_string())?);
    let t_send = send_file_stream(
        &mut t_stream,
        tid2,
        &src_file,
        rel.clone(),
        1,
        false,
        None,
        |_| {},
    )
    .await
    .map_err(|e| e.to_string())?;
    let t_recv = tcp_task.await.map_err(|e| e.to_string())??;
    let t_ms = u64::try_from(t1.elapsed().as_millis()).unwrap_or(1).max(1);
    if t_send.blake3_hex != t_recv.blake3_hex {
        return Err("TCP+TLS loopback BLAKE3 mismatch!".to_owned());
    }
    let t_bps = total_bytes
        .saturating_mul(1000)
        .checked_div(t_ms)
        .unwrap_or(0);

    // 3. Striped TCP+TLS 1.3 loopback (4 parallel AES-128-GCM + BLAKE3 lanes!)
    let s_srv = Arc::new(
        TcpTlsNode::bind_server(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            &server_id,
            server_pin,
        )
        .await
        .map_err(|e| e.to_string())?,
    );
    let s_addr = s_srv.local_addr().map_err(|e| e.to_string())?;
    let coord = Arc::new(StripeCoordinator::new());
    let mut lane_tasks = Vec::new();
    for _ in 0..DEFAULT_STRIPE_LANES {
        let srv = s_srv.clone();
        let st = storage.clone();
        let cr = coord.clone();
        lane_tasks.push(tokio::spawn(async move {
            let (mut tls, _) = srv.accept().await.map_err(|e| e.to_string())?;
            let f = read_frame(&mut tls).await.map_err(|e| e.to_string())?;
            receive_stripe_lane(
                &mut tls,
                &f.payload,
                &st,
                &cr,
                ConflictPolicy::Overwrite,
                |_, _| true,
            )
            .await
            .map_err(|e| e.to_string())
        }));
    }
    let tid3 = TransferId::from_bytes(client_id.random_bytes().map_err(|e| e.to_string())?);
    let t2 = Instant::now();
    let s_send = send_file_striped_tcp(
        s_addr,
        &client_id,
        client_pin,
        tid3,
        &src_file,
        rel,
        DEFAULT_STRIPE_LANES,
    )
    .await
    .map_err(|e| e.to_string())?;
    let mut s_recv_hash = String::new();
    for lt in lane_tasks {
        if let Some(out) = lt.await.map_err(|e| e.to_string())?? {
            s_recv_hash = out.blake3_hex;
        }
    }
    let s_ms = u64::try_from(t2.elapsed().as_millis()).unwrap_or(1).max(1);
    if s_send.blake3_hex != s_recv_hash {
        return Err("Striped TCP+TLS loopback BLAKE3 mismatch!".to_owned());
    }
    let s_bps = total_bytes
        .saturating_mul(1000)
        .checked_div(s_ms)
        .unwrap_or(0);

    println!(
        "=== RustLink Real Loopback Benchmark ({} incompressible) ===",
        format_bytes(total_bytes)
    );
    println!(
        "QUIC (Quinn + TLS 1.3 + BLAKE3):         {:>5} ms | {:>10} | BLAKE3 OK",
        q_ms,
        format_speed(q_bps)
    );
    println!(
        "TCP  1-Stream (TLS 1.3 + BLAKE3):        {:>5} ms | {:>10} | BLAKE3 OK",
        t_ms,
        format_speed(t_bps)
    );
    println!(
        "TCP  4-Stream Striped (TLS 1.3+BLAKE3):  {:>5} ms | {:>10} | BLAKE3 OK",
        s_ms,
        format_speed(s_bps)
    );

    let _ = std::fs::remove_dir_all(&tmp_root);
    Ok(())
}

/// Measures raw hardware/OS/crypto/transport ceilings without guesswork.
async fn cmd_bench_profile(size_mb: u64) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let total_bytes =
        usize::try_from(size_mb.saturating_mul(1024 * 1024)).unwrap_or(64 * 1024 * 1024);
    let mut payload = vec![0u8; total_bytes];
    let mut st: u64 = 0x9e37_79b9_7f4a_7c15;
    for chunk in payload.as_chunks_mut::<8>().0 {
        st ^= st << 13;
        st ^= st >> 7;
        st ^= st << 17;
        chunk.copy_from_slice(&st.to_le_bytes());
    }
    let payload = Arc::new(payload);
    let mb_f = total_bytes as f64 / (1024.0 * 1024.0);
    let report = |label: &str, ms: u128| {
        let m = (ms as f64).max(0.5);
        println!(
            "{:<42} {:>6.1} ms | {:>7.1} MiB/s",
            label,
            m,
            (mb_f * 1000.0) / m
        );
    };

    // 1. Raw BLAKE3 single-thread
    let t = Instant::now();
    let h = blake3_hash(&payload);
    std::hint::black_box(h);
    report("1. Raw BLAKE3 (1-thread, RAM)", t.elapsed().as_millis());

    // 2. Raw Disk Write + Read
    let tmp = std::env::temp_dir().join(format!("rl-prof-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let pf = tmp.join("p.bin");
    let t = Instant::now();
    std::fs::write(&pf, &*payload).map_err(|e| e.to_string())?;
    report("2. Raw Disk Write (OS cache)", t.elapsed().as_millis());
    let t = Instant::now();
    let rdata = std::fs::read(&pf).map_err(|e| e.to_string())?;
    std::hint::black_box(rdata.len());
    report("3. Raw Disk Read (OS cache)", t.elapsed().as_millis());

    // 3. Raw TCP plaintext loopback (RAM -> RAM, 2 MiB buffer)
    let tcp_l = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let tcp_a = tcp_l.local_addr().map_err(|e| e.to_string())?;
    let t_rx = tokio::spawn(async move {
        let (mut s, _) = tcp_l.accept().await.map_err(|e| e.to_string())?;
        let _ = s.set_nodelay(true);
        let mut b = vec![0u8; 2 * 1024 * 1024];
        let mut got = 0usize;
        while got < total_bytes {
            let n = s.read(&mut b).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            got = got.saturating_add(n);
        }
        Ok::<usize, String>(got)
    });
    let t = Instant::now();
    let mut c = tokio::net::TcpStream::connect(tcp_a)
        .await
        .map_err(|e| e.to_string())?;
    let _ = c.set_nodelay(true);
    c.write_all(&payload).await.map_err(|e| e.to_string())?;
    c.flush().await.map_err(|e| e.to_string())?;
    let _ = t_rx.await.map_err(|e| e.to_string())??;
    report(
        "4. Raw TCP Plaintext (1-stream, RAM)",
        t.elapsed().as_millis(),
    );

    // 4. Raw TCP + TLS 1.3 (AES-128-GCM, RAM -> RAM)
    let server_id = Arc::new(DeviceIdentity::generate("ProfS").map_err(|e| e.to_string())?);
    let client_id = Arc::new(DeviceIdentity::generate("ProfC").map_err(|e| e.to_string())?);
    let spin = Arc::new(PeerPinPolicy::Exact(client_id.local_device_id()));
    let cpin = Arc::new(PeerPinPolicy::Exact(server_id.local_device_id()));
    let tsrv = TcpTlsNode::bind_server(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        &server_id,
        spin.clone(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let taddr = tsrv.local_addr().map_err(|e| e.to_string())?;
    let tr = tokio::spawn(async move {
        let (mut s, _) = tsrv.accept().await.map_err(|e| e.to_string())?;
        let mut b = vec![0u8; 2 * 1024 * 1024];
        let mut got = 0usize;
        while got < total_bytes {
            let n = s.read(&mut b).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            got = got.saturating_add(n);
        }
        Ok::<usize, String>(got)
    });
    let t = Instant::now();
    let (mut tc, _) = TcpTlsNode::connect(taddr, &client_id, cpin.clone())
        .await
        .map_err(|e| e.to_string())?;
    for chunk in payload.chunks(2 * 1024 * 1024) {
        tc.write_all(chunk).await.map_err(|e| e.to_string())?;
    }
    tc.flush().await.map_err(|e| e.to_string())?;
    let _ = tr.await.map_err(|e| e.to_string())??;
    report(
        "5. TCP+TLS 1.3 AES-128-GCM (1-stream, RAM)",
        t.elapsed().as_millis(),
    );

    // 5. Raw TCP + TLS 1.3 (4 parallel streams, RAM -> RAM)
    let tsrv4 = Arc::new(
        TcpTlsNode::bind_server(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            &server_id,
            spin.clone(),
        )
        .await
        .map_err(|e| e.to_string())?,
    );
    let taddr4 = tsrv4.local_addr().map_err(|e| e.to_string())?;
    let part = total_bytes.checked_div(4).unwrap_or(0);
    let mut rx_tasks = Vec::new();
    for _ in 0..4 {
        let srv = tsrv4.clone();
        rx_tasks.push(tokio::spawn(async move {
            let (mut s, _) = srv.accept().await.map_err(|e| e.to_string())?;
            let mut b = vec![0u8; 1024 * 1024];
            let mut got = 0usize;
            while got < part {
                let n = s.read(&mut b).await.map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                got = got.saturating_add(n);
            }
            Ok::<usize, String>(got)
        }));
    }
    let t = Instant::now();
    let mut tx_tasks = Vec::new();
    for i in 0..4usize {
        let cid = client_id.clone();
        let cp = cpin.clone();
        let p = payload.clone();
        let start = i.saturating_mul(part);
        let end = i.saturating_add(1).saturating_mul(part);
        tx_tasks.push(tokio::spawn(async move {
            let (mut s, _) = TcpTlsNode::connect(taddr4, &cid, cp)
                .await
                .map_err(|e| e.to_string())?;
            let slice = &p[start..end];
            for ch in slice.chunks(2 * 1024 * 1024) {
                s.write_all(ch).await.map_err(|e| e.to_string())?;
            }
            s.flush().await.map_err(|e| e.to_string())?;
            let _ = s.shutdown().await;
            Ok::<(), String>(())
        }));
    }
    for task in rx_tasks {
        let _ = task.await.map_err(|e| e.to_string())??;
    }
    for task in tx_tasks {
        task.await.map_err(|e| e.to_string())??;
    }
    report(
        "6. TCP+TLS 1.3 AES-128-GCM (4-stream, RAM)",
        t.elapsed().as_millis(),
    );

    // 6. Raw QUIC tuned (1 stream, RAM -> RAM)
    let qsrv = QuicNode::bind_server(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        &server_id,
        spin.clone(),
    )
    .map_err(|e| e.to_string())?;
    let qaddr = qsrv.local_addr().map_err(|e| e.to_string())?;
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let qr = tokio::spawn(async move {
        let (conn, _) = qsrv.accept().await.map_err(|e| e.to_string())?;
        let mut r = conn.accept_uni().await.map_err(|e| e.to_string())?;
        let mut b = vec![0u8; 2 * 1024 * 1024];
        let mut got = 0usize;
        while got < total_bytes {
            match r.read(&mut b).await.map_err(|e| e.to_string())? {
                Some(n) => got = got.saturating_add(n),
                None => break,
            }
        }
        let _ = done_rx.await;
        Ok::<usize, String>(got)
    });
    let qcli = QuicNode::bind_client(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .map_err(|e| e.to_string())?;
    let t = Instant::now();
    let (qconn, _) = qcli
        .connect(qaddr, &client_id, cpin.clone())
        .await
        .map_err(|e| e.to_string())?;
    let mut qw = qconn.open_uni().await.map_err(|e| e.to_string())?;
    qw.write_all(&payload).await.map_err(|e| e.to_string())?;
    let _ = qw.finish();
    let _ = done_tx.send(());
    let _ = qr.await.map_err(|e| e.to_string())??;
    report(
        "7. QUIC Cubic tuned (1-stream, RAM)",
        t.elapsed().as_millis(),
    );
    qcli.close();

    // 7. Raw QUIC tuned (4 parallel uni streams, RAM -> RAM)
    let qsrv4 = QuicNode::bind_server(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        &server_id,
        spin,
    )
    .map_err(|e| e.to_string())?;
    let qaddr4 = qsrv4.local_addr().map_err(|e| e.to_string())?;
    let (done4_tx, done4_rx) = tokio::sync::oneshot::channel::<()>();
    let qr4 = tokio::spawn(async move {
        let (conn, _) = qsrv4.accept().await.map_err(|e| e.to_string())?;
        let mut tasks = Vec::new();
        for _ in 0..4 {
            let mut r = conn.accept_uni().await.map_err(|e| e.to_string())?;
            tasks.push(tokio::spawn(async move {
                let mut b = vec![0u8; 1024 * 1024];
                let mut got = 0usize;
                while got < part {
                    match r.read(&mut b).await.map_err(|e| e.to_string())? {
                        Some(n) => got = got.saturating_add(n),
                        None => break,
                    }
                }
                Ok::<usize, String>(got)
            }));
        }
        for tsk in tasks {
            let _ = tsk.await.map_err(|e| e.to_string())??;
        }
        let _ = done4_rx.await;
        Ok::<(), String>(())
    });
    let qcli4 = QuicNode::bind_client(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .map_err(|e| e.to_string())?;
    let t = Instant::now();
    let (qconn4, _) = qcli4
        .connect(qaddr4, &client_id, cpin)
        .await
        .map_err(|e| e.to_string())?;
    let mut tx4 = Vec::new();
    for i in 0..4usize {
        let mut qw = qconn4.open_uni().await.map_err(|e| e.to_string())?;
        let p = payload.clone();
        let start = i.saturating_mul(part);
        let end = i.saturating_add(1).saturating_mul(part);
        tx4.push(tokio::spawn(async move {
            qw.write_all(&p[start..end])
                .await
                .map_err(|e| e.to_string())?;
            let _ = qw.finish();
            Ok::<(), String>(())
        }));
    }
    for tsk in tx4 {
        tsk.await.map_err(|e| e.to_string())??;
    }
    let _ = done4_tx.send(());
    qr4.await.map_err(|e| e.to_string())??;
    report(
        "8. QUIC Cubic tuned (4-stream, RAM)",
        t.elapsed().as_millis(),
    );
    qcli4.close();

    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

fn cmd_discover(timeout_secs: u64) -> Result<(), String> {
    let identity = load_or_create_identity(&default_alias())?;
    println!("Local endpoints:");
    for ep in detect_local_endpoints(DEFAULT_TRANSFER_PORT) {
        println!("  {} ({:?})", ep.addr, ep.kind);
    }
    let mut reg = DiscoveryRegistry::new(30_000);
    let _ = send_udp_beacon(
        identity.local_device_id(),
        identity.alias(),
        DeviceKind::Windows,
        default_caps(),
        DEFAULT_TRANSFER_PORT,
        DEFAULT_DISCOVERY_PORT,
    );
    if let Ok(beacons) = listen_udp_beacons(
        identity.local_device_id(),
        DEFAULT_DISCOVERY_PORT,
        Duration::from_secs(timeout_secs),
    ) {
        for b in beacons {
            reg.upsert(b, now_unix_ms(), false);
        }
    }
    if let Ok(mdns) = MdnsService::advertise(
        identity.local_device_id(),
        identity.alias(),
        DeviceKind::Windows,
        default_caps(),
        DEFAULT_TRANSFER_PORT,
    ) {
        if let Ok(beacons) = mdns.browse_once(identity.local_device_id(), Duration::from_secs(1)) {
            for b in beacons {
                reg.upsert(b, now_unix_ms(), false);
            }
        }
        mdns.shutdown();
    }
    let devices = reg.devices();
    println!("Discovered peers: {}", devices.len());
    for d in devices {
        println!(
            "  {} ({}) {:?}",
            d.alias,
            d.device_id.short_hex(),
            d.endpoints
        );
    }
    Ok(())
}

fn run_self_check() -> Result<(), String> {
    let mut diag = DiagnosticBuffer::new(32);
    SafeRelativePath::parse("Photos/2026/日本語.jpg").map_err(|e| e.to_string())?;
    if SafeRelativePath::parse("../escape.txt").is_ok() {
        return Err("path traversal was not blocked".to_owned());
    }
    diag.record(1, LogLevel::Info, "core.path", None, "path sanitization ok");

    let frame = Frame::new(FrameType::Ping, FrameFlags::default(), 0, b"ping".to_vec())
        .map_err(|e| e.to_string())?;
    let encoded = frame.encode().map_err(|e| e.to_string())?;
    let (decoded, used) = Frame::decode(&encoded).map_err(|e| e.to_string())?;
    if decoded != frame || used != encoded.len() {
        return Err("protocol frame roundtrip mismatch".to_owned());
    }
    diag.record(
        2,
        LogLevel::Info,
        "protocol",
        None,
        "frame codec roundtrip ok",
    );

    let mut rw = ReplayWindow::new();
    if !rw.check_and_record(1) || rw.check_and_record(1) {
        return Err("replay window failed".to_owned());
    }
    let _id = DeviceIdentity::generate("SelfCheck").map_err(|e| e.to_string())?;
    let _h = blake3_hash(b"rustlink");
    diag.record(
        3,
        LogLevel::Info,
        "security",
        None,
        "ring Ed25519 + BLAKE3 + replay ok",
    );

    let links = [
        LinkMetrics {
            endpoint: Endpoint {
                addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)), 53317),
                kind: EndpointKind::WifiLan,
                supports_quic: true,
                supports_tcp_tls: true,
            },
            throughput_kib_s: 90_000,
            rtt_ms: 4,
            loss_bps: 0,
            reliability: 95,
            battery_cost: 20,
            platform_compatible: true,
        },
        LinkMetrics {
            endpoint: Endpoint {
                addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)), 53317),
                kind: EndpointKind::BluetoothLe,
                supports_quic: false,
                supports_tcp_tls: false,
            },
            throughput_kib_s: 120,
            rtt_ms: 45,
            loss_bps: 0,
            reliability: 80,
            battery_cost: 5,
            platform_compatible: true,
        },
    ];
    let ranked = rank_links(&links, true);
    if ranked[0].0.endpoint.kind != EndpointKind::WifiLan {
        return Err("SmartConnect did not prefer Wi-Fi over BLE".to_owned());
    }
    diag.record(
        4,
        LogLevel::Info,
        "transport",
        None,
        "smartconnect ranking ok",
    );

    let chunk = choose_chunk_size(100_000_000, 4, 400_000_000, 0);
    let hundred_gib = 100u64 * 1024 * 1024 * 1024;
    let chunks = chunk_count_for_file(hundred_gib, MAX_CHUNK_BYTES).map_err(|e| e.to_string())?;
    diag.record(
        5,
        LogLevel::Info,
        "transfer",
        None,
        &format!(
            "chunk={} 100GiB_chunks={chunks}",
            format_bytes(chunk as u64)
        ),
    );

    if decide_compression(FileKind::Video, 1024 * 1024, 10, 50).enable {
        return Err("video should skip compression".to_owned());
    }
    if DecompressionLimits::default()
        .validate(100, 1024 * 1024)
        .is_ok()
    {
        return Err("decompression bomb guard did not trigger".to_owned());
    }
    diag.record(
        6,
        LogLevel::Info,
        "compression",
        None,
        "zstd policy & bomb guard ok",
    );

    let mut reg = DiscoveryRegistry::new(10_000);
    let phone_id = DeviceId::from_bytes([2u8; 32]);
    let beacon = DiscoveryBeacon {
        device_id: phone_id,
        alias: "Phone".to_owned(),
        kind: DeviceKind::Android,
        version: PROTOCOL_VERSION_CURRENT,
        capabilities: CapabilityFlags(CapabilityFlags::QUIC),
        endpoint: Endpoint {
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)), 53317),
            kind: EndpointKind::WifiLan,
            supports_quic: true,
            supports_tcp_tls: true,
        },
        source: DiscoverySource::Mdns,
    };
    reg.upsert(beacon.clone(), 1000, false);
    let mut b2 = beacon;
    b2.source = DiscoverySource::UdpBroadcast;
    reg.upsert(b2, 1200, true);
    if reg.devices().len() != 1 {
        return Err("discovery deduplication failed".to_owned());
    }
    diag.record(7, LogLevel::Info, "discovery", None, "identity dedup ok");

    let local_id = DeviceId::from_bytes([1u8; 32]);
    let mut trust = TrustStore::new();
    trust.trust(TrustedPeer {
        device_id: phone_id,
        display_name: "Phone".to_owned(),
        allow_quick_send: false,
        allow_clipboard: true,
        paired_at_unix_secs: 1,
        revoked: false,
    });
    let mut clip = ClipboardSyncEngine::new(local_id, ClipboardConfig::default());
    let ev = ClipboardEvent {
        event_id: EventId::from_bytes([9u8; 16]),
        origin_device: phone_id,
        timestamp_ms: 100,
        content_hash_hex: "hash-check".to_owned(),
        marked_sensitive: false,
        payload: ClipboardPayload::Text("rustlink".to_owned()),
    };
    if clip
        .accept_remote(ev.clone(), &trust)
        .map_err(|e| e.to_string())?
        .is_none()
    {
        return Err("trusted clipboard event rejected".to_owned());
    }
    if clip.should_send_local(&ev).map_err(|e| e.to_string())? {
        return Err("clipboard loop was not suppressed".to_owned());
    }
    diag.record(
        8,
        LogLevel::Info,
        "clipboard",
        None,
        "trust & loop suppression ok",
    );

    if clipboard_strategy(34, false) != AndroidClipboardStrategy::ManualOrShareSheet {
        return Err("android 10+ background clipboard policy mismatch".to_owned());
    }
    diag.record(
        9,
        LogLevel::Info,
        "platform.android",
        None,
        "api29+ clipboard policy ok",
    );

    print!(
        "{}",
        diag.export_report(env!("CARGO_PKG_VERSION"), std::env::consts::OS)
    );
    Ok(())
}

fn print_usage() {
    println!("RustLink CLI {}", env!("CARGO_PKG_VERSION"));
    println!("Commands:");
    println!(
        "  serve [--port P] [--dir PATH] [--auto-accept]   Run live QUIC + TCP/TLS 1.3 receiver"
    );
    println!("  send <ip:port> <path1> [path2 ...] [--tcp]      Send files/folders via QUIC (TLS 1.3 fallback)");
    println!(
        "  discover [--timeout SECS]                       Discover nearby peers via UDP + mDNS"
    );
    println!(
        "  qr [--port P]                                   Generate ephemeral pairing QR code"
    );
    println!(
        "  bench-loopback [--mb N]                         Benchmark real QUIC vs TCP+TLS 1.3"
    );
    println!("  self-check                                      Verify all core subsystems");
    println!("  check-path <relative>                           Validate relative path safety");
    println!(
        "  check-qr <uri>                                  Validate a rustlink://pair?... URI"
    );
    println!("  firewall-rules [port]                           Print minimal private-LAN rules");
}

fn parse_send_args(rest: &[String]) -> Result<(String, Vec<PathBuf>, bool), String> {
    let Some(addr) = rest.first() else {
        return Err("usage: rustlink-cli send <ip:port> <path1> [path2 ...] [--tcp]".to_owned());
    };
    let mut paths = Vec::new();
    let mut force_tcp = false;
    for arg in rest.iter().skip(1) {
        if arg == "--tcp" {
            force_tcp = true;
        } else {
            paths.push(PathBuf::from(arg));
        }
    }
    if paths.is_empty() {
        return Err("usage: rustlink-cli send <ip:port> <path1> [path2 ...] [--tcp]".to_owned());
    }
    Ok((addr.clone(), paths, force_tcp))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str);

    let outcome: Result<(), String> = match cmd {
        Some("serve") => {
            let mut port = DEFAULT_TRANSFER_PORT;
            let mut dir = {
                #[cfg(windows)]
                {
                    rustlink_platform_windows::default_download_dir()
                }
                #[cfg(not(windows))]
                {
                    PathBuf::from("RustLinkDownloads")
                }
            };
            let mut auto_accept = false;
            let mut i = 2usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--port" => {
                        if let Some(p) = args.get(i.saturating_add(1)).and_then(|s| s.parse().ok())
                        {
                            port = p;
                        }
                        i = i.saturating_add(2);
                    }
                    "--dir" => {
                        if let Some(d) = args.get(i.saturating_add(1)) {
                            dir = PathBuf::from(d);
                        }
                        i = i.saturating_add(2);
                    }
                    "--auto-accept" => {
                        auto_accept = true;
                        i = i.saturating_add(1);
                    }
                    _ => i = i.saturating_add(1),
                }
            }
            cmd_serve(port, dir, auto_accept).await
        }
        Some("send") => match parse_send_args(args.get(2..).unwrap_or(&[])) {
            Ok((addr, paths, force_tcp)) => cmd_send(&addr, &paths, force_tcp).await,
            Err(usage) => {
                eprintln!("ERROR: {usage}");
                std::process::exit(1);
            }
        },
        Some("discover") => {
            let timeout = args
                .windows(2)
                .find(|w| w[0] == "--timeout")
                .and_then(|w| w[1].parse::<u64>().ok())
                .unwrap_or(3);
            cmd_discover(timeout)
        }
        Some("qr") => {
            let port = args
                .windows(2)
                .find(|w| w[0] == "--port")
                .and_then(|w| w[1].parse::<u16>().ok())
                .unwrap_or(DEFAULT_TRANSFER_PORT);
            load_or_create_identity(&default_alias()).and_then(|id| {
                let (_, uri) = build_qr(&id, port)?;
                println!("{uri}");
                let mat = QrMatrix::from_payload(&uri).map_err(|e| e.to_string())?;
                print!("{}", mat.to_terminal_string());
                Ok(())
            })
        }
        Some("bench-loopback") => {
            let mb = args
                .windows(2)
                .find(|w| w[0] == "--mb")
                .and_then(|w| w[1].parse::<u64>().ok())
                .unwrap_or(32);
            cmd_bench_loopback(mb).await
        }
        Some("bench-profile") => {
            let mb = args
                .windows(2)
                .find(|w| w[0] == "--mb")
                .and_then(|w| w[1].parse::<u64>().ok())
                .unwrap_or(64);
            cmd_bench_profile(mb).await
        }
        Some("self-check") => run_self_check(),
        Some("check-path") => match args.get(2) {
            Some(raw) => SafeRelativePath::parse(raw)
                .map(|safe| println!("OK: {safe}"))
                .map_err(|e| e.to_string()),
            None => Err("usage: rustlink-cli check-path <relative>".to_owned()),
        },
        Some("check-qr") => match args.get(2) {
            Some(uri) => QrPairingPayload::decode_uri(uri, now_unix_secs())
                .map(|p| {
                    println!(
                        "OK: version={}.{} device={} session={} exp={} endpoints={}",
                        p.version.major,
                        p.version.minor,
                        p.device_id.short_hex(),
                        p.session_id.short_hex(),
                        p.expires_at_unix_secs,
                        p.endpoints.len()
                    );
                })
                .map_err(|e| e.to_string()),
            None => Err("usage: rustlink-cli check-qr <uri>".to_owned()),
        },
        Some("firewall-rules") => {
            let port = args
                .get(2)
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(DEFAULT_TRANSFER_PORT);
            for rule in recommended_firewall_rules(port) {
                println!(
                    "Rule: {} | Proto: {} | Port: {} | Profile: {}",
                    rule.rule_name, rule.protocol, rule.port, rule.profile
                );
            }
            Ok(())
        }
        _ => {
            print_usage();
            Ok(())
        }
    };

    if let Err(err) = outcome {
        eprintln!("ERROR: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_caps_advertises_batch() {
        assert!(default_caps().contains(CapabilityFlags::BATCH));
    }

    #[test]
    fn parse_send_args_supports_multi_paths_and_tcp_flag() {
        let args = vec![
            "127.0.0.1:45317".to_owned(),
            "a.txt".to_owned(),
            "--tcp".to_owned(),
            "folder".to_owned(),
        ];
        let parsed = parse_send_args(&args);
        assert!(parsed.is_ok());
        if let Ok((addr, paths, tcp)) = parsed {
            assert_eq!(addr, "127.0.0.1:45317");
            assert_eq!(paths, vec![PathBuf::from("a.txt"), PathBuf::from("folder")]);
            assert!(tcp);
        }
        assert!(parse_send_args(&["127.0.0.1:45317".to_owned(), "--tcp".to_owned()]).is_err());
    }

    #[tokio::test]
    async fn handle_incoming_stream_receives_batch_over_hello() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("rustlink-cli-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("src").join("Docs");
        let dst_dir = root.join("dst");
        std::fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
        std::fs::write(src_dir.join("one.txt"), b"hello-1").map_err(|e| e.to_string())?;
        std::fs::write(src_dir.join("two.txt"), b"hello-2").map_err(|e| e.to_string())?;

        let items = collect_batch_items(&[src_dir]).map_err(|e| e.to_string())?;
        let srv_id = Arc::new(DeviceIdentity::generate("Srv").map_err(|e| e.to_string())?);
        let cli_id = Arc::new(DeviceIdentity::generate("Cli").map_err(|e| e.to_string())?);
        let storage = Arc::new(LocalDiskStorage::open(&dst_dir).map_err(|e| e.to_string())?);
        let stripes = Arc::new(StripeCoordinator::new());
        let approved = Arc::new(ApprovedBatches::new());
        let (cli_stream, srv_stream) = tokio::io::duplex(256 * 1024);

        let cli_peer_id = cli_id.local_device_id();
        let srv_task = tokio::spawn(async move {
            handle_incoming_stream(
                srv_stream,
                cli_peer_id,
                storage,
                stripes,
                approved,
                srv_id,
                true,
                "TEST",
            )
            .await;
        });

        send_batch_over_stream(cli_stream, &cli_id, &items, None, "TEST").await?;
        srv_task.await.map_err(|e| e.to_string())?;

        assert_eq!(
            std::fs::read(dst_dir.join("Docs").join("one.txt")).map_err(|e| e.to_string())?,
            b"hello-1"
        );
        assert_eq!(
            std::fs::read(dst_dir.join("Docs").join("two.txt")).map_err(|e| e.to_string())?,
            b"hello-2"
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
