//! Real async framed wire I/O, high-BDP QUIC (`quinn` + BBR + PMTUD), and tuned TCP+TLS 1.3
//! (`tokio-rustls` + `socket2` large buffers) fallback.

use core::net::SocketAddr;
use quinn::congestion::CubicConfig;
use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use quinn::{
    ClientConfig, Endpoint as QuinnEndpoint, EndpointConfig, ServerConfig, TransportConfig, VarInt,
};
use rustlink_core::{DeviceId, ErrorCode, RustLinkError, RustLinkResult};
use rustlink_protocol::{Frame, FrameHeader, FRAME_HEADER_LEN};
use rustlink_security::{device_id_from_cert_der, DeviceIdentity, PeerPinPolicy};
use rustls_pki_types::ServerName;
use socket2::{SockRef, Socket};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

/// Target OS socket buffer size for high-throughput LAN/Wi-Fi 6/7 transfers (8 MiB, OS-clamped).
pub const HIGH_SPEED_SOCK_BUF_BYTES: usize = 8 * 1024 * 1024;

/// Builds a high-throughput QUIC `TransportConfig` with tuned `CubicConfig`, 16 MiB/32 MiB
/// flow-control windows, 4 MiB datagram buffers, and automatic Path MTU discovery.
fn high_speed_quic_transport() -> Arc<TransportConfig> {
    let mut cfg = TransportConfig::default();
    let _ = cfg.max_concurrent_bidi_streams(VarInt::from_u32(64));
    let _ = cfg.max_concurrent_uni_streams(VarInt::from_u32(32));
    if let Ok(win) = VarInt::from_u64(16 * 1024 * 1024) {
        cfg.stream_receive_window(win);
    }
    if let Ok(win) = VarInt::from_u64(32 * 1024 * 1024) {
        cfg.receive_window(win);
    }
    cfg.send_window(32 * 1024 * 1024);
    cfg.datagram_receive_buffer_size(Some(4 * 1024 * 1024));
    cfg.datagram_send_buffer_size(4 * 1024 * 1024);
    cfg.keep_alive_interval(Some(std::time::Duration::from_secs(5)));
    // Keep QUIC default Cubic + safe initial MTU (1200) with built-in MTUD so loopback and lossy
    // Wi-Fi paths never hit fragmentation stalls; larger initial window ramps throughput quickly.
    let mut cubic = CubicConfig::default();
    cubic.initial_window(64 * 1200);
    cfg.congestion_controller_factory(Arc::new(cubic));
    Arc::new(cfg)
}

/// Tunes a standard library TCP socket (`TCP_NODELAY` + 8 MiB send/recv buffers, best-effort).
pub fn tune_std_tcp_stream(stream: &std::net::TcpStream) {
    let _ = stream.set_nodelay(true);
    let sock = SockRef::from(stream);
    let _ = sock.set_recv_buffer_size(HIGH_SPEED_SOCK_BUF_BYTES);
    let _ = sock.set_send_buffer_size(HIGH_SPEED_SOCK_BUF_BYTES);
}

fn tune_tokio_tcp_stream(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    let sock = SockRef::from(stream);
    let _ = sock.set_recv_buffer_size(HIGH_SPEED_SOCK_BUF_BYTES);
    let _ = sock.set_send_buffer_size(HIGH_SPEED_SOCK_BUF_BYTES);
}

fn bind_tuned_udp(bind_addr: SocketAddr) -> RustLinkResult<std::net::UdpSocket> {
    let domain = if bind_addr.is_ipv4() {
        socket2::Domain::IPV4
    } else {
        socket2::Domain::IPV6
    };
    let sock = Socket::new(domain, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
    let _ = sock.set_recv_buffer_size(HIGH_SPEED_SOCK_BUF_BYTES);
    let _ = sock.set_send_buffer_size(HIGH_SPEED_SOCK_BUF_BYTES);
    sock.bind(&bind_addr.into())?;
    sock.set_nonblocking(true)?;
    Ok(sock.into())
}

/// Writes one RustLink frame asynchronously in a single buffer copy and flushes.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &Frame,
) -> RustLinkResult<()> {
    let header = frame.header.encode();
    let mut combined = Vec::with_capacity(FRAME_HEADER_LEN.saturating_add(frame.payload.len()));
    combined.extend_from_slice(&header);
    combined.extend_from_slice(&frame.payload);
    writer.write_all(&combined).await?;
    writer.flush().await?;
    Ok(())
}

/// Writes a pre-assembled raw wire buffer (header + payload already contiguous) without forcing
/// an extra allocation or premature flush when pipelining chunks.
pub async fn write_raw_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    wire_bytes: &[u8],
    flush: bool,
) -> RustLinkResult<()> {
    writer.write_all(wire_bytes).await?;
    if flush {
        writer.flush().await?;
    }
    Ok(())
}

/// Reads and strictly validates one RustLink frame asynchronously into a newly allocated `Frame`.
pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> RustLinkResult<Frame> {
    let mut payload = Vec::new();
    let header = read_frame_into(reader, &mut payload).await?;
    Ok(Frame { header, payload })
}

/// Reads and strictly validates one RustLink frame reusing `payload_buf`'s heap allocation
/// across chunks (eliminates repeated multi-megabyte `malloc`/zero-fill overhead).
pub async fn read_frame_into<R: AsyncRead + Unpin>(
    reader: &mut R,
    payload_buf: &mut Vec<u8>,
) -> RustLinkResult<FrameHeader> {
    let mut header_buf = [0u8; FRAME_HEADER_LEN];
    reader.read_exact(&mut header_buf).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            RustLinkError::new(ErrorCode::TransferInterrupted, "peer closed stream")
        } else {
            RustLinkError::from(e)
        }
    })?;
    let header = FrameHeader::decode(&header_buf)?;
    let len = usize::try_from(header.payload_len).map_err(|_| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "frame length exceeds usize")
    })?;
    payload_buf.clear();
    if payload_buf.capacity() < len {
        payload_buf.reserve(len.saturating_sub(payload_buf.capacity()));
    }
    payload_buf.resize(len, 0);
    if len > 0 {
        reader.read_exact(&mut payload_buf[..len]).await?;
    }
    Ok(header)
}

/// Authenticated QUIC server + client wrapper backed by `quinn`, BBR, and mutual TLS 1.3.
pub struct QuicNode {
    endpoint: QuinnEndpoint,
}

impl QuicNode {
    /// Binds a high-BDP QUIC server endpoint on `bind_addr`.
    pub fn bind_server(
        bind_addr: SocketAddr,
        identity: &DeviceIdentity,
        pin_policy: Arc<PeerPinPolicy>,
    ) -> RustLinkResult<Self> {
        let rustls_cfg = identity.build_tls_server_config(pin_policy)?;
        let quic_crypto = QuicServerConfig::try_from(rustls_cfg).map_err(|e| {
            RustLinkError::new(ErrorCode::InvalidConfig, format!("QUIC server config: {e}"))
        })?;
        let mut server_cfg = ServerConfig::with_crypto(Arc::new(quic_crypto));
        server_cfg.transport_config(high_speed_quic_transport());
        let udp = bind_tuned_udp(bind_addr)?;
        let runtime = quinn::default_runtime()
            .ok_or_else(|| RustLinkError::new(ErrorCode::IoError, "no async runtime found"))?;
        let endpoint =
            QuinnEndpoint::new(EndpointConfig::default(), Some(server_cfg), udp, runtime)?;
        Ok(Self { endpoint })
    }

    /// Creates a high-BDP client-only QUIC endpoint bound to an ephemeral UDP port.
    pub fn bind_client(bind_addr: SocketAddr) -> RustLinkResult<Self> {
        let udp = bind_tuned_udp(bind_addr)?;
        let runtime = quinn::default_runtime()
            .ok_or_else(|| RustLinkError::new(ErrorCode::IoError, "no async runtime found"))?;
        let endpoint = QuinnEndpoint::new(EndpointConfig::default(), None, udp, runtime)?;
        Ok(Self { endpoint })
    }

    /// Returns the actual bound local socket address.
    pub fn local_addr(&self) -> RustLinkResult<SocketAddr> {
        Ok(self.endpoint.local_addr()?)
    }

    /// Accepts one incoming mutually-authenticated QUIC connection and extracts peer [`DeviceId`].
    pub async fn accept(&self) -> RustLinkResult<(quinn::Connection, DeviceId)> {
        let incoming = self.endpoint.accept().await.ok_or_else(|| {
            RustLinkError::new(ErrorCode::ConnectionTimeout, "QUIC endpoint closed")
        })?;
        let conn = incoming.await.map_err(|e| {
            RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                format!("QUIC handshake failed: {e}"),
            )
        })?;
        let peer_id = extract_quic_peer_id(&conn)?;
        Ok((conn, peer_id))
    }

    /// Connects to a remote QUIC peer enforcing TLS 1.3 mutual authentication and `pin_policy`.
    pub async fn connect(
        &self,
        addr: SocketAddr,
        identity: &DeviceIdentity,
        pin_policy: Arc<PeerPinPolicy>,
    ) -> RustLinkResult<(quinn::Connection, DeviceId)> {
        let rustls_cfg = identity.build_tls_client_config(pin_policy)?;
        let quic_crypto = QuicClientConfig::try_from(rustls_cfg).map_err(|e| {
            RustLinkError::new(ErrorCode::InvalidConfig, format!("QUIC client config: {e}"))
        })?;
        let mut client_cfg = ClientConfig::new(Arc::new(quic_crypto));
        client_cfg.transport_config(high_speed_quic_transport());
        let connecting = self
            .endpoint
            .connect_with(client_cfg, addr, "rustlink.local")
            .map_err(|e| {
                RustLinkError::new(
                    ErrorCode::ConnectionTimeout,
                    format!("QUIC connect error: {e}"),
                )
            })?;
        let conn = connecting.await.map_err(|e| {
            RustLinkError::new(
                ErrorCode::UdpBlocked,
                format!("QUIC connection failed: {e}"),
            )
        })?;
        let peer_id = extract_quic_peer_id(&conn)?;
        Ok((conn, peer_id))
    }

    /// Closes the QUIC endpoint cleanly.
    pub fn close(&self) {
        self.endpoint.close(0u32.into(), b"shutdown");
    }
}

fn extract_quic_peer_id(conn: &quinn::Connection) -> RustLinkResult<DeviceId> {
    let any = conn.peer_identity().ok_or_else(|| {
        RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "peer did not present certificate",
        )
    })?;
    let certs = any
        .downcast::<Vec<rustls_pki_types::CertificateDer<'static>>>()
        .map_err(|_| RustLinkError::new(ErrorCode::UnauthorizedPeer, "unexpected cert format"))?;
    let first = certs.first().ok_or_else(|| {
        RustLinkError::new(ErrorCode::UnauthorizedPeer, "empty peer certificate chain")
    })?;
    device_id_from_cert_der(first.as_ref())
}

/// High-throughput TCP + TLS 1.3 fallback server/client backed by `tokio-rustls` and `socket2`.
pub struct TcpTlsNode {
    listener: TcpListener,
    acceptor: TlsAcceptor,
}

impl TcpTlsNode {
    /// Binds a TCP + mutual TLS 1.3 server on `bind_addr`.
    pub async fn bind_server(
        bind_addr: SocketAddr,
        identity: &DeviceIdentity,
        pin_policy: Arc<PeerPinPolicy>,
    ) -> RustLinkResult<Self> {
        let listener = TcpListener::bind(bind_addr).await?;
        let cfg = Arc::new(identity.build_tls_server_config(pin_policy)?);
        Ok(Self {
            listener,
            acceptor: TlsAcceptor::from(cfg),
        })
    }

    /// Returns the actual bound local socket address.
    pub fn local_addr(&self) -> RustLinkResult<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Accepts one incoming mutually-authenticated TCP + TLS 1.3 stream.
    pub async fn accept(
        &self,
    ) -> RustLinkResult<(tokio_rustls::server::TlsStream<TcpStream>, DeviceId)> {
        let (tcp, _) = self.listener.accept().await?;
        tune_tokio_tcp_stream(&tcp);
        let tls = self.acceptor.accept(tcp).await.map_err(|e| {
            RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                format!("TLS accept failed: {e}"),
            )
        })?;
        let peer_id = extract_tls_peer_id(tls.get_ref().1)?;
        Ok((tls, peer_id))
    }

    /// Connects to a remote TCP + TLS 1.3 peer enforcing mutual authentication and `pin_policy`.
    pub async fn connect(
        addr: SocketAddr,
        identity: &DeviceIdentity,
        pin_policy: Arc<PeerPinPolicy>,
    ) -> RustLinkResult<(tokio_rustls::client::TlsStream<TcpStream>, DeviceId)> {
        let cfg = Arc::new(identity.build_tls_client_config(pin_policy)?);
        let connector = TlsConnector::from(cfg);
        let tcp = TcpStream::connect(addr).await?;
        tune_tokio_tcp_stream(&tcp);
        let server_name = ServerName::try_from("rustlink.local".to_owned())
            .map_err(|_| RustLinkError::new(ErrorCode::InvalidConfig, "invalid SNI server name"))?;
        let tls = connector.connect(server_name, tcp).await.map_err(|e| {
            RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                format!("TLS connect failed: {e}"),
            )
        })?;
        let peer_id = extract_tls_peer_id(tls.get_ref().1)?;
        Ok((tls, peer_id))
    }
}

fn extract_tls_peer_id(conn: &rustls::CommonState) -> RustLinkResult<DeviceId> {
    let certs = conn.peer_certificates().ok_or_else(|| {
        RustLinkError::new(ErrorCode::UnauthorizedPeer, "TLS peer sent no certificate")
    })?;
    let first = certs.first().ok_or_else(|| {
        RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "TLS peer certificate chain empty",
        )
    })?;
    device_id_from_cert_der(first.as_ref())
}
