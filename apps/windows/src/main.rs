//! RustLink Windows — Quick Share-inspired, ultra-simple, double-buffered native Rust desktop app.
//!
//! Zero webviews, zero Electron/Chromium, zero remote fonts, zero telemetry, ~5 MB binary.
//! - Hero Dropzone: drag & drop one or many files, or click anywhere to pick multiple files.
//! - Live Nearby Radar: automatically discovers RustLink PCs on Wi-Fi every 5s; click a device
//!   card to send all selected files instantly over QUIC (with automatic TLS 1.3 TCP fallback).
//! - Share with Any Phone: crisp QR card toggles between RustLink Android App QR (TLS 1.3) and
//!   optional Browser Share QR (off by default, 128-bit token, works in Chrome/Safari with no app).
//! - Settings sheet: Manual Code, Reset Pairing, Change Folder, Duplicate Rule, Auto-Accept,
//!   Clipboard, Theme, Firewall Help, Privacy-Safe Report Export.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(unsafe_code)]

mod phone;
mod webshare;

use core::net::{IpAddr, Ipv4Addr, SocketAddr};
use core::ptr;
use rustlink_clipboard::{
    ClipboardConfig, ClipboardEvent, ClipboardPayload, ClipboardProvider, ClipboardSyncEngine,
};
use rustlink_core::{
    CapabilityFlags, ConflictPolicy, DeviceId, DeviceKind, EventId, SafeRelativePath, TransferId,
};
use rustlink_diagnostics::{DiagnosticBuffer, LogLevel};
use rustlink_discovery::{
    detect_local_endpoints, send_udp_beacon, DiscoveryRegistry, MdnsService,
    DEFAULT_DISCOVERY_PORT, DEFAULT_TRANSFER_PORT,
};
use rustlink_pairing::QrMatrix;
use rustlink_platform_windows::{
    default_app_data_dir, default_download_dir, pick_files_dialog, pick_folder_dialog,
    recommended_firewall_rules, DpapiKeyStore, WindowsClipboard,
};
use rustlink_protocol::{
    BatchOfferMsg, ClipboardWireKind, ClipboardWireMsg, Frame, FrameFlags, FrameType, HelloMsg,
    TransferOfferMsg,
};
use rustlink_security::{
    blake3_hash, CryptoProvider, DeviceIdentity, KeyStore, PeerPinPolicy, TrustStore,
};
use rustlink_storage::{collect_batch_items, BatchSourceItem, LocalDiskStorage};
use rustlink_transfer::{
    receive_batch_stream, receive_file_offer_frame, receive_stripe_lane_with_batch,
    send_batch_stream, ApprovedBatches, StripeCoordinator, StripedTarget, DEFAULT_STRIPE_LANES,
};
use rustlink_transport::{read_frame, write_frame, QuicNode, TcpTlsNode};
use rustlink_ui::{format_batch_summary, format_bytes, format_speed, BatchProgressModel};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect,
    InvalidateRect, Polygon, RoundRect, SelectObject, SetBkMode, SetTextColor, StretchDIBits,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, HDC, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW, KillTimer,
    LoadCursorW, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, SetTimer,
    ShowWindow, TranslateMessage, CW_USEDEFAULT, IDC_ARROW, IDC_HAND, IDYES, MB_ICONINFORMATION,
    MB_ICONQUESTION, MB_OK, MB_YESNO, MSG, SW_SHOW, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_PAINT, WM_TIMER, WM_USER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

const WM_APP_REFRESH: u32 = WM_USER + 77;
const TIMER_RADAR: usize = 1;
const TIMER_DISCOVER: usize = 2;
const WM_DROPFILES_MSG: u32 = 0x0233;
const WIN_W: i32 = 1040;
const WIN_H: i32 = 680;
const SIDEBAR_W: i32 = 176;
const CLEARTYPE_Q: u32 = 5;
const GITHUB_URL: &str = "https://github.com/Jack026/rustlink";
const APP_VERSION_LABEL: &str = "v0.6.0";

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[derive(Clone, Copy)]
struct Palette {
    bg: COLORREF,
    sidebar: COLORREF,
    surface: COLORREF,
    surface_alt: COLORREF,
    border: COLORREF,
    accent: COLORREF,
    accent_bright: COLORREF,
    accent_soft: COLORREF,
    accent_text: COLORREF,
    mint: COLORREF,
    text: COLORREF,
    muted: COLORREF,
    drop_bg: COLORREF,
}

// Obsidian-violet studio palette matching the RustLink reference brand system.
const DARK: Palette = Palette {
    bg: rgb(9, 8, 15),
    sidebar: rgb(14, 12, 24),
    surface: rgb(20, 17, 34),
    surface_alt: rgb(29, 24, 49),
    border: rgb(44, 37, 68),
    accent: rgb(109, 74, 255),
    accent_bright: rgb(167, 139, 250),
    accent_soft: rgb(38, 28, 72),
    accent_text: rgb(255, 255, 255),
    mint: rgb(34, 197, 94),
    text: rgb(246, 244, 255),
    muted: rgb(160, 152, 192),
    drop_bg: rgb(17, 14, 29),
};

const LIGHT: Palette = Palette {
    bg: rgb(245, 243, 255),
    surface: rgb(255, 255, 255),
    sidebar: rgb(237, 233, 254),
    surface_alt: rgb(241, 238, 253),
    border: rgb(216, 208, 240),
    accent: rgb(109, 74, 255),
    accent_bright: rgb(124, 92, 255),
    accent_soft: rgb(228, 221, 255),
    accent_text: rgb(255, 255, 255),
    mint: rgb(22, 163, 74),
    text: rgb(19, 15, 38),
    muted: rgb(99, 90, 134),
    drop_bg: rgb(249, 247, 255),
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Home,
    Transfers,
    Settings,
    About,
}

#[derive(Clone)]
struct HitZone {
    rect: RECT,
    action: Action,
}

#[derive(Clone, PartialEq, Eq)]
enum Action {
    SelectTab(NavTab),
    OpenGitHub,
    ToggleTheme,
    PickFiles,
    PickFolder,
    ClearFiles,
    RemoveQueueItem(usize),
    QueuePrev,
    QueueNext,
    CancelTransfer,
    RetryBatch,
    ToggleWebShare,
    CopyLink,
    ShowManual,
    ResetPairing,
    OpenFolder,
    ToggleAutoAccept,
    SendClipboard,
    CycleConflict,
    ChangeFolder,
    ScanNow,
    ShowFirewall,
    ExportReport,
    SendToPeer(usize),
}

#[derive(Clone)]
struct FailedBatch {
    target: DiscoveredPeer,
    remaining: Vec<BatchSourceItem>,
    error_message: String,
}

#[derive(Clone)]
struct DiscoveredPeer {
    alias: String,
    addr: SocketAddr,
    kind: DeviceKind,
    last_seen_ms: u64,
}

const PEER_TTL_MS: u64 = 30_000;

fn upsert_peers(app: &Arc<Mutex<SharedApp>>, incoming: Vec<DiscoveredPeer>) {
    let now = now_unix_ms();
    let (changed, hwnd) = {
        let Ok(mut st) = app.lock() else { return };
        let before = st.peers.len();
        let mut updated = false;
        st.peers
            .retain(|p| now.saturating_sub(p.last_seen_ms) <= PEER_TTL_MS);
        for peer in incoming {
            if let Some(existing) = st.peers.iter_mut().find(|p| p.addr == peer.addr) {
                if existing.alias != peer.alias || existing.kind != peer.kind {
                    updated = true;
                }
                existing.alias = peer.alias;
                existing.kind = peer.kind;
                existing.last_seen_ms = now;
            } else {
                st.peers.push(peer);
                updated = true;
            }
        }
        (updated || st.peers.len() != before, st.hwnd)
    };
    if changed {
        notify_ui(hwnd);
    }
}

struct SharedApp {
    rt: tokio::runtime::Runtime,
    identity: Arc<DeviceIdentity>,
    download_dir: PathBuf,
    selected_queue: Vec<BatchSourceItem>,
    selected_files: Vec<PathBuf>,
    approved_batches: Arc<ApprovedBatches>,
    active_cancel: Option<Arc<AtomicBool>>,
    batch_active: bool,
    queue_scroll: usize,
    last_failed_batch: Option<FailedBatch>,
    last_completed_folder: Option<PathBuf>,
    conflict_policy: ConflictPolicy,
    auto_accept_paired: bool,
    dark_mode: bool,
    show_settings: bool,
    active_tab: NavTab,
    status_line: String,
    pin: String,
    phone_port: u16,
    pc_port: u16,
    qr_uri_app: String,
    qr_w: u32,
    qr_h: u32,
    qr_bgra: Vec<u8>,
    web_share: Option<webshare::WebShareHandle>,
    progress_done: u64,
    progress_total: u64,
    progress_label: String,
    peers: Vec<DiscoveredPeer>,
    diagnostics: DiagnosticBuffer,
    clipboard_engine: ClipboardSyncEngine,
    trust: TrustStore,
    stripes: Arc<StripeCoordinator>,
    hwnd: usize,
    radar_phase: u32,
    hover_idx: Option<usize>,
    zones: Vec<HitZone>,
    scanning: bool,
}

static APP: OnceLock<Arc<Mutex<SharedApp>>> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn default_alias() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".to_owned())
}

fn default_caps() -> CapabilityFlags {
    CapabilityFlags::default_caps()
}

fn conflict_label(policy: ConflictPolicy) -> &'static str {
    match policy {
        ConflictPolicy::KeepBoth => "Keep Both",
        ConflictPolicy::Skip => "Skip Existing",
        ConflictPolicy::Overwrite => "Overwrite",
        _ => "Keep Both",
    }
}

fn next_conflict(policy: ConflictPolicy) -> ConflictPolicy {
    match policy {
        ConflictPolicy::KeepBoth => ConflictPolicy::Skip,
        ConflictPolicy::Skip => ConflictPolicy::Overwrite,
        ConflictPolicy::Overwrite => ConflictPolicy::KeepBoth,
        _ => ConflictPolicy::KeepBoth,
    }
}

fn load_or_create_identity(alias: &str) -> Result<DeviceIdentity, String> {
    let dir = default_app_data_dir().join("keys");
    if let Ok(ks) = DpapiKeyStore::open(&dir) {
        if let Ok(Some(bytes)) = ks.load_secret("identity_ed25519") {
            if let Ok(id) = DeviceIdentity::from_pkcs8_der(bytes, alias) {
                return Ok(id);
            }
        }
        let id = DeviceIdentity::generate(alias).map_err(|e| e.to_string())?;
        let _ = ks.store_secret("identity_ed25519", id.pkcs8_der());
        return Ok(id);
    }
    DeviceIdentity::generate(alias).map_err(|e| e.to_string())
}

fn make_qr_dib(uri: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let mat = QrMatrix::from_payload(uri).map_err(|e| e.to_string())?;
    let (w, h, rgba) = mat.to_rgba8(6);
    let mut bgra = vec![255u8; rgba.len()];
    for (src, dst) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bgra.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }
    Ok((w, h, bgra))
}

fn build_app_qr(
    identity: &DeviceIdentity,
    pin: &str,
    phone_port: u16,
) -> Result<(String, u32, u32, Vec<u8>), String> {
    let uri = phone::link(identity, pin, phone_port)?;
    let (w, h, bgra) = make_qr_dib(&uri)?;
    Ok((uri, w, h, bgra))
}

fn notify_ui(hwnd_raw: usize) {
    if hwnd_raw != 0 {
        // SAFETY: Posts an async repaint trigger to the live main UI window.
        unsafe {
            let _ = PostMessageW(hwnd_raw as HWND, WM_APP_REFRESH, 0, 0);
        }
    }
}

fn set_progress(app: &Arc<Mutex<SharedApp>>, done: u64, total: u64, label: &str) {
    let hwnd = {
        let Ok(mut st) = app.lock() else {
            return;
        };
        st.progress_done = done;
        st.progress_total = total;
        st.progress_label = label.to_owned();
        st.hwnd
    };
    notify_ui(hwnd);
}

fn append_log(app: &Arc<Mutex<SharedApp>>, level: LogLevel, sub: &str, msg: &str) {
    let hwnd = {
        let Ok(mut st) = app.lock() else {
            return;
        };
        st.diagnostics.record(now_unix_ms(), level, sub, None, msg);
        st.status_line = msg.to_owned();
        st.hwnd
    };
    notify_ui(hwnd);
}

fn show_info(owner: HWND, title: &str, body: &str) {
    let wt = wide(title);
    let wb = wide(body);
    // SAFETY: Standard modal dialog owned by main window.
    unsafe {
        MessageBoxW(owner, wb.as_ptr(), wt.as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

fn active_share_uri(st: &SharedApp) -> &str {
    st.web_share
        .as_ref()
        .map(webshare::WebShareHandle::url)
        .unwrap_or(st.qr_uri_app.as_str())
}

fn sync_selected_files_from_queue(st: &mut SharedApp) {
    st.selected_files = st
        .selected_queue
        .iter()
        .map(|item| item.disk_path.clone())
        .collect();
    let max_scroll = st.selected_queue.len().saturating_sub(3);
    if st.queue_scroll > max_scroll {
        st.queue_scroll = max_scroll;
    }
}

fn refresh_qr_if_needed(app: &Arc<Mutex<SharedApp>>) {
    let candidate = app.lock().ok().and_then(|st| {
        if st.web_share.is_none() && (st.qr_bgra.is_empty() || st.qr_uri_app.contains("127.0.0.1"))
        {
            Some((st.identity.clone(), st.pin.clone(), st.phone_port))
        } else {
            None
        }
    });
    if let Some((id, pin, pport)) = candidate {
        if let Ok((uri, w, h, bgra)) = build_app_qr(&id, &pin, pport) {
            let hwnd = {
                let Ok(mut st) = app.lock() else { return };
                if st.web_share.is_none() {
                    st.qr_uri_app = uri;
                    st.qr_w = w;
                    st.qr_h = h;
                    st.qr_bgra = bgra;
                }
                st.hwnd
            };
            notify_ui(hwnd);
        }
    }
}

fn add_selected_paths(app: &Arc<Mutex<SharedApp>>, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let collected = match collect_batch_items(&paths) {
        Ok(items) => items,
        Err(e) => {
            append_log(
                app,
                LogLevel::Warn,
                "files",
                &format!("Could not read selection: {}", e.message),
            );
            return;
        }
    };
    if collected.is_empty() {
        append_log(
            app,
            LogLevel::Warn,
            "files",
            "No files found inside the selected folder(s).",
        );
        return;
    }
    let mut added = 0usize;
    let (count, total_bytes) = {
        let Ok(mut st) = app.lock() else { return };
        for item in collected {
            let dup = st.selected_queue.iter().any(|existing| {
                existing.disk_path == item.disk_path && existing.relative_path == item.relative_path
            });
            if !dup {
                st.selected_queue.push(item);
                added = added.saturating_add(1);
            }
        }
        sync_selected_files_from_queue(&mut st);
        let total: u64 = st.selected_queue.iter().map(|i| i.size_bytes).sum();
        (st.selected_queue.len(), total)
    };
    if added > 0 {
        let noun = if count == 1 { "item" } else { "items" };
        append_log(
            app,
            LogLevel::Info,
            "files",
            &format!(
                "{count} {noun} ready ({}) — click a nearby device or scan QR to share",
                format_bytes(total_bytes)
            ),
        );
    }
}

async fn handle_incoming<S>(
    mut stream: S,
    peer_id: DeviceId,
    label: &'static str,
    app: Arc<Mutex<SharedApp>>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let Ok(first) = read_frame(&mut stream).await else {
        return;
    };
    match first.header.frame_type {
        FrameType::Hello => {
            let peer_label = HelloMsg::decode(&first.payload)
                .map(|h| {
                    if h.alias.trim().is_empty() {
                        peer_id.short_hex()
                    } else {
                        format!("{} ({})", h.alias, peer_id.short_hex())
                    }
                })
                .unwrap_or_else(|_| peer_id.short_hex());
            let (
                identity,
                dl_dir,
                policy,
                is_trusted,
                auto_accept,
                owner,
                pc_port,
                approved_batches,
            ) = match app.lock() {
                Ok(st) => (
                    st.identity.clone(),
                    st.download_dir.clone(),
                    st.conflict_policy,
                    st.trust.is_trusted(&peer_id),
                    st.auto_accept_paired,
                    st.hwnd,
                    st.pc_port,
                    st.approved_batches.clone(),
                ),
                Err(_) => return,
            };
            let reply = HelloMsg {
                device_id: identity.local_device_id(),
                alias: identity.alias().to_owned(),
                kind: DeviceKind::Windows,
                capabilities: default_caps(),
                listen_port: pc_port,
            };
            if let Ok(bytes) = reply.encode() {
                if let Ok(f) = Frame::new(FrameType::Hello, FrameFlags::default(), 0, bytes) {
                    let _ = write_frame(&mut stream, &f).await;
                }
            }
            let Ok(next) = read_frame(&mut stream).await else {
                return;
            };
            match next.header.frame_type {
                FrameType::BatchOffer => {
                    let Ok(offer) = BatchOfferMsg::decode(&next.payload) else {
                        append_log(
                            &app,
                            LogLevel::Warn,
                            "transfer",
                            "Invalid batch offer received",
                        );
                        return;
                    };
                    let Ok(storage) = LocalDiskStorage::open(&dl_dir) else {
                        append_log(
                            &app,
                            LogLevel::Error,
                            "storage",
                            "Cannot open downloads folder",
                        );
                        return;
                    };
                    let app_prog = app.clone();
                    let res = receive_batch_stream(
                        &mut stream,
                        next.header.stream_id,
                        offer,
                        peer_id,
                        &storage,
                        &approved_batches,
                        policy,
                        |batch_offer| {
                            if is_trusted || auto_accept {
                                true
                            } else {
                                let first_name = batch_offer
                                    .items
                                    .first()
                                    .map(|i| i.relative_path.as_unix_string())
                                    .unwrap_or_else(|| "files".to_owned());
                                phone::confirm_owned(
                                    owner,
                                    &format!(
                                        "Incoming batch from {peer_label}\n\n{} item(s) ({})\nFirst: {first_name}\n\nSave to {}?",
                                        batch_offer.items.len(),
                                        format_bytes(batch_offer.total_bytes),
                                        dl_dir.display()
                                    ),
                                )
                            }
                        },
                        |bp| {
                            let model = BatchProgressModel {
                                total_items: bp.total_items,
                                current_index: bp.current_index,
                                current_relative_path: bp.current_relative_path.clone(),
                                total_bytes: bp.total_bytes,
                                transferred_bytes: bp.transferred_bytes,
                                avg_speed_bps: bp.avg_speed_bps,
                                state: bp.state,
                            };
                            set_progress(
                                &app_prog,
                                bp.transferred_bytes,
                                bp.total_bytes,
                                &model.format_status_label("Receiving"),
                            );
                        },
                    )
                    .await;
                    match res {
                        Ok(out) => {
                            if let Ok(mut st) = app.lock() {
                                st.progress_done = 0;
                                st.progress_total = 0;
                                st.progress_label.clear();
                                st.last_completed_folder = Some(dl_dir.clone());
                            }
                            append_log(
                                &app,
                                LogLevel::Info,
                                "transfer",
                                &format!(
                                    "Received {} item(s) ({}) via {label} ✓",
                                    out.completed_items,
                                    format_bytes(out.total_bytes_transferred)
                                ),
                            );
                        }
                        Err(e) => {
                            set_progress(&app, 0, 0, "");
                            append_log(
                                &app,
                                LogLevel::Warn,
                                "transfer",
                                &format!("{} — {}", e.message, e.recovery.hint()),
                            );
                        }
                    }
                }
                FrameType::TransferOffer => {
                    let Ok(offer) = TransferOfferMsg::decode(&next.payload) else {
                        append_log(
                            &app,
                            LogLevel::Warn,
                            "transfer",
                            "Invalid file offer received",
                        );
                        return;
                    };
                    let Ok(storage) = LocalDiskStorage::open(&dl_dir) else {
                        append_log(
                            &app,
                            LogLevel::Error,
                            "storage",
                            "Cannot open downloads folder",
                        );
                        return;
                    };
                    let app_prog = app.clone();
                    let res = receive_file_offer_frame(
                        &mut stream,
                        next.header.stream_id,
                        offer,
                        &storage,
                        policy,
                        |offer| {
                            if is_trusted || auto_accept {
                                true
                            } else {
                                phone::confirm_owned(
                                    owner,
                                    &format!(
                                        "Incoming file from {peer_label}\n\n{} ({})\n\nSave to {}?",
                                        offer.relative_path.as_unix_string(),
                                        format_bytes(offer.size_bytes),
                                        dl_dir.display()
                                    ),
                                )
                            }
                        },
                        |p| {
                            set_progress(
                                &app_prog,
                                p.transferred_bytes,
                                p.total_bytes,
                                &format!(
                                    "Receiving {} • {}",
                                    p.relative_path,
                                    format_speed(p.avg_speed_bps)
                                ),
                            );
                        },
                    )
                    .await;
                    match res {
                        Ok(out) => {
                            let saved = out
                                .saved_path
                                .as_ref()
                                .and_then(|p| p.file_name())
                                .and_then(|s| s.to_str())
                                .unwrap_or("skipped");
                            if let Ok(mut st) = app.lock() {
                                st.progress_done = 0;
                                st.progress_total = 0;
                                st.progress_label.clear();
                                st.last_completed_folder = Some(dl_dir.clone());
                            }
                            append_log(
                                &app,
                                LogLevel::Info,
                                "transfer",
                                &format!(
                                    "Received '{saved}' ({}) via {label} ✓",
                                    format_bytes(out.total_bytes)
                                ),
                            );
                        }
                        Err(e) => {
                            set_progress(&app, 0, 0, "");
                            append_log(
                                &app,
                                LogLevel::Warn,
                                "transfer",
                                &format!("{} — {}", e.message, e.recovery.hint()),
                            );
                        }
                    }
                }
                FrameType::ClipboardEvent => {
                    if let Ok(msg) = ClipboardWireMsg::decode(&next.payload) {
                        if !msg.marked_sensitive && msg.kind == ClipboardWireKind::PlainText {
                            let text = String::from_utf8_lossy(&msg.payload).into_owned();
                            if !auto_accept
                                && !phone::confirm_owned(
                                    owner,
                                    &format!("Replace clipboard with text from {peer_label}?"),
                                )
                            {
                                return;
                            }
                            if WindowsClipboard
                                .write_current(&ClipboardPayload::Text(text.clone()))
                                .is_ok()
                            {
                                append_log(
                                    &app,
                                    LogLevel::Info,
                                    "clipboard",
                                    &format!("Received clipboard ({} bytes) ✓", text.len()),
                                );
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        FrameType::StripeLane => {
            let (dl_dir, policy, is_trusted, auto_accept, owner, stripes, approved_batches) =
                match app.lock() {
                    Ok(st) => (
                        st.download_dir.clone(),
                        st.conflict_policy,
                        st.trust.is_trusted(&peer_id),
                        st.auto_accept_paired,
                        st.hwnd,
                        st.stripes.clone(),
                        st.approved_batches.clone(),
                    ),
                    Err(_) => return,
                };
            let Ok(storage) = LocalDiskStorage::open(&dl_dir) else {
                append_log(
                    &app,
                    LogLevel::Error,
                    "storage",
                    "Cannot open downloads folder",
                );
                return;
            };
            let peer_short = peer_id.short_hex();
            match receive_stripe_lane_with_batch(
                &mut stream,
                &first.payload,
                &storage,
                &stripes,
                policy,
                peer_id,
                &approved_batches,
                |rel, sz| {
                    if is_trusted || auto_accept {
                        true
                    } else {
                        phone::confirm_owned(
                            owner,
                            &format!(
                                "Incoming file from {peer_short}\n\n{} ({})\n\nSave to {}?",
                                rel.as_unix_string(),
                                format_bytes(sz),
                                dl_dir.display()
                            ),
                        )
                    }
                },
            )
            .await
            {
                Ok(Some(out)) => {
                    let saved = out
                        .saved_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("skipped");
                    let bps = out
                        .total_bytes
                        .saturating_mul(1000)
                        .checked_div(out.elapsed_ms.max(1))
                        .unwrap_or(0);
                    if let Ok(mut st) = app.lock() {
                        st.progress_done = 0;
                        st.progress_total = 0;
                        st.progress_label.clear();
                        st.last_completed_folder = Some(dl_dir.clone());
                    }
                    append_log(
                        &app,
                        LogLevel::Info,
                        "transfer",
                        &format!(
                            "Received '{saved}' ({}) at {} via 4-stream TLS 1.3 ✓",
                            format_bytes(out.total_bytes),
                            format_speed(bps)
                        ),
                    );
                }
                Ok(None) => {}
                Err(e) => append_log(
                    &app,
                    LogLevel::Warn,
                    "transfer",
                    &format!("{} — {}", e.message, e.recovery.hint()),
                ),
            }
        }
        FrameType::ClipboardEvent => {
            if let Ok(msg) = ClipboardWireMsg::decode(&first.payload) {
                if !msg.marked_sensitive && msg.kind == ClipboardWireKind::PlainText {
                    let text = String::from_utf8_lossy(&msg.payload).into_owned();
                    let (auto_accept, owner) = app
                        .lock()
                        .ok()
                        .map(|s| (s.auto_accept_paired, s.hwnd))
                        .unwrap_or((false, 0));
                    if !auto_accept
                        && !phone::confirm_owned(
                            owner,
                            &format!("Replace clipboard with text from {}?", peer_id.short_hex()),
                        )
                    {
                        return;
                    }
                    if WindowsClipboard
                        .write_current(&ClipboardPayload::Text(text.clone()))
                        .is_ok()
                    {
                        append_log(
                            &app,
                            LogLevel::Info,
                            "clipboard",
                            &format!("Received clipboard ({} bytes) ✓", text.len()),
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

fn spawn_server(app: Arc<Mutex<SharedApp>>) {
    let (handle, identity) = match app.lock() {
        Ok(st) => (st.rt.handle().clone(), st.identity.clone()),
        Err(_) => return,
    };
    handle.spawn(async move {
        let pin = Arc::new(PeerPinPolicy::InteractivePairing);
        let mut q = Err(rustlink_core::RustLinkError::new(
            rustlink_core::ErrorCode::IoError,
            "unbound",
        ));
        let mut t = Err(rustlink_core::RustLinkError::new(
            rustlink_core::ErrorCode::IoError,
            "unbound",
        ));
        let mut chosen_port = DEFAULT_TRANSFER_PORT;
        for port in [DEFAULT_TRANSFER_PORT, 45327, 45337, 0] {
            let bind = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
            let q_try = QuicNode::bind_server(bind, &identity, pin.clone());
            let t_try = TcpTlsNode::bind_server(bind, &identity, pin.clone()).await;
            if q_try.is_ok() && t_try.is_ok() {
                chosen_port = t_try
                    .as_ref()
                    .ok()
                    .and_then(|n| n.local_addr().ok())
                    .map(|a| a.port())
                    .unwrap_or(port);
                q = q_try;
                t = t_try;
                break;
            }
            if q.is_err() && q_try.is_ok() {
                chosen_port = q_try
                    .as_ref()
                    .ok()
                    .and_then(|n| n.local_addr().ok())
                    .map(|a| a.port())
                    .unwrap_or(port);
                q = q_try;
            }
            if t.is_err() && t_try.is_ok() {
                chosen_port = t_try
                    .as_ref()
                    .ok()
                    .and_then(|n| n.local_addr().ok())
                    .map(|a| a.port())
                    .unwrap_or(port);
                t = t_try;
            }
        }
        if let Ok(mut st) = app.lock() {
            st.pc_port = chosen_port;
        }
        let _mdns = MdnsService::advertise(
            identity.local_device_id(),
            identity.alias(),
            DeviceKind::Windows,
            default_caps(),
            chosen_port,
        )
        .ok();
        let _ = send_udp_beacon(
            identity.local_device_id(),
            identity.alias(),
            DeviceKind::Windows,
            default_caps(),
            chosen_port,
            DEFAULT_DISCOVERY_PORT,
        );
        if let Ok(quic) = q {
            let quic = Arc::new(quic);
            let app_q = app.clone();
            tokio::spawn(async move {
                loop {
                    match quic.accept().await {
                        Ok((conn, peer_id)) => {
                            let a = app_q.clone();
                            tokio::spawn(async move {
                                if let Ok((send, recv)) = conn.accept_bi().await {
                                    let s = tokio::io::join(recv, send);
                                    handle_incoming(s, peer_id, "QUIC", a).await;
                                    let _ =
                                        tokio::time::timeout(Duration::from_secs(2), conn.closed())
                                            .await;
                                }
                            });
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                    }
                }
            });
        }
        if let Ok(tcp) = t {
            loop {
                match tcp.accept().await {
                    Ok((tls, peer_id)) => {
                        let a = app.clone();
                        tokio::spawn(async move {
                            handle_incoming(tls, peer_id, "TCP-TLS", a).await;
                        });
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                }
            }
        }
    });
}

fn spawn_send_batch(app: Arc<Mutex<SharedApp>>, target: DiscoveredPeer) {
    let items = match app.lock() {
        Ok(st) => {
            if st.batch_active {
                append_log(
                    &app,
                    LogLevel::Warn,
                    "send",
                    "A batch transfer is already running — cancel it or wait for it to finish.",
                );
                return;
            }
            st.selected_queue.clone()
        }
        Err(_) => return,
    };
    if items.is_empty() {
        append_log(
            &app,
            LogLevel::Warn,
            "send",
            "Drop or choose files or folders first, then click a device.",
        );
        return;
    }
    spawn_send_items(app, target, items);
}

fn spawn_send_items(
    app: Arc<Mutex<SharedApp>>,
    target: DiscoveredPeer,
    items: Vec<BatchSourceItem>,
) {
    if items.is_empty() {
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let (handle, identity, pc_port, dl_dir) = match app.lock() {
        Ok(mut st) => {
            if st.batch_active {
                return;
            }
            st.batch_active = true;
            st.active_cancel = Some(cancel.clone());
            st.last_failed_batch = None;
            st.last_completed_folder = None;
            (
                st.rt.handle().clone(),
                st.identity.clone(),
                st.pc_port,
                st.download_dir.clone(),
            )
        }
        Err(_) => return,
    };
    let total_bytes_all: u64 = items.iter().map(|i| i.size_bytes).sum();
    set_progress(
        &app,
        0,
        total_bytes_all.max(1),
        &format!("Connecting to {}…", target.alias),
    );
    append_log(
        &app,
        LogLevel::Info,
        "send",
        &format!("Connecting to {}…", target.alias),
    );
    handle.spawn(async move {
        let hello = HelloMsg {
            device_id: identity.local_device_id(),
            alias: identity.alias().to_owned(),
            kind: DeviceKind::Windows,
            capabilities: default_caps(),
            listen_port: pc_port,
        };
        let Ok(hb) = hello.encode() else {
            if let Ok(mut st) = app.lock() {
                st.batch_active = false;
                st.active_cancel = None;
                st.progress_done = 0;
                st.progress_total = 0;
                st.progress_label.clear();
            }
            return;
        };
        let Ok(hf) = Frame::new(FrameType::Hello, FrameFlags::default(), 0, hb) else {
            if let Ok(mut st) = app.lock() {
                st.batch_active = false;
                st.active_cancel = None;
                st.progress_done = 0;
                st.progress_total = 0;
                st.progress_label.clear();
            }
            return;
        };
        let batch_id = TransferId::from_bytes(identity.random_bytes().unwrap_or([1u8; 16]));
        let pin = Arc::new(PeerPinPolicy::InteractivePairing);
        let striped = Some(StripedTarget {
            addr: target.addr,
            identity: identity.clone(),
            pin_policy: pin.clone(),
            lane_count: DEFAULT_STRIPE_LANES,
        });

        async fn run_batch_on_stream<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
            stream: &mut S,
            hf: &Frame,
            batch_id: TransferId,
            items: &[BatchSourceItem],
            striped: Option<StripedTarget>,
            cancel: &AtomicBool,
            app_p: &Arc<Mutex<SharedApp>>,
        ) -> rustlink_core::RustLinkResult<rustlink_transfer::BatchOutcome> {
            write_frame(stream, hf).await?;
            let peer_hello = read_frame(stream).await?;
            let peer_caps = if peer_hello.header.frame_type == FrameType::Hello {
                HelloMsg::decode(&peer_hello.payload)
                    .map(|h| h.capabilities)
                    .unwrap_or_else(|_| CapabilityFlags::default())
            } else {
                CapabilityFlags::default()
            };
            send_batch_stream(
                stream,
                batch_id,
                items,
                peer_caps,
                striped,
                true,
                Some(cancel),
                |bp| {
                    let model = BatchProgressModel {
                        total_items: bp.total_items,
                        current_index: bp.current_index,
                        current_relative_path: bp.current_relative_path.clone(),
                        total_bytes: bp.total_bytes,
                        transferred_bytes: bp.transferred_bytes,
                        avg_speed_bps: bp.avg_speed_bps,
                        state: bp.state,
                    };
                    set_progress(
                        app_p,
                        bp.transferred_bytes,
                        bp.total_bytes,
                        &model.format_status_label("Sending"),
                    );
                },
            )
            .await
        }

        let batch_res = match TcpTlsNode::connect(target.addr, &identity, pin.clone()).await {
            Ok((mut tls, _)) => {
                run_batch_on_stream(&mut tls, &hf, batch_id, &items, striped, &cancel, &app).await
            }
            Err(tcp_err) => {
                match QuicNode::bind_client(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)) {
                    Ok(client) => match client.connect(target.addr, &identity, pin).await {
                        Ok((conn, _)) => match conn.open_bi().await {
                            Ok((send, recv)) => {
                                let mut stream = tokio::io::join(recv, send);
                                let res = run_batch_on_stream(
                                    &mut stream,
                                    &hf,
                                    batch_id,
                                    &items,
                                    striped,
                                    &cancel,
                                    &app,
                                )
                                .await;
                                tokio::time::sleep(Duration::from_millis(50)).await;
                                conn.close(0u32.into(), b"done");
                                client.close();
                                res
                            }
                            Err(e) => Err(rustlink_core::RustLinkError::new(
                                rustlink_core::ErrorCode::ConnectionTimeout,
                                e.to_string(),
                            )),
                        },
                        Err(_) => Err(tcp_err),
                    },
                    Err(_) => Err(tcp_err),
                }
            }
        };

        match batch_res {
            Ok(out) if out.error.is_none() => {
                let open_dir = items
                    .first()
                    .and_then(|i| i.disk_path.parent().map(PathBuf::from))
                    .unwrap_or(dl_dir);
                if let Ok(mut st) = app.lock() {
                    st.batch_active = false;
                    st.active_cancel = None;
                    st.progress_done = 0;
                    st.progress_total = 0;
                    st.progress_label.clear();
                    st.last_failed_batch = None;
                    st.last_completed_folder = Some(open_dir);
                }
                append_log(
                    &app,
                    LogLevel::Info,
                    "send",
                    &format!(
                        "Sent {} item(s) ({}) to {} ✓",
                        out.completed_items,
                        format_bytes(out.total_bytes_transferred),
                        target.alias
                    ),
                );
            }
            Ok(out) => {
                let err = out.error.unwrap_or_else(|| {
                    rustlink_core::RustLinkError::new(
                        rustlink_core::ErrorCode::TransferInterrupted,
                        "batch interrupted",
                    )
                });
                let start_idx = out
                    .failed_index
                    .unwrap_or(out.completed_items)
                    .min(items.len());
                let remaining = items[start_idx..].to_vec();
                let rem_count = remaining.len();
                let hint_msg = format!(
                    "{} ({rem_count} remaining) — {}",
                    err.message,
                    err.recovery.hint()
                );
                if let Ok(mut st) = app.lock() {
                    st.batch_active = false;
                    st.active_cancel = None;
                    st.progress_done = 0;
                    st.progress_total = 0;
                    st.progress_label.clear();
                    if !remaining.is_empty() {
                        st.last_failed_batch = Some(FailedBatch {
                            target: target.clone(),
                            remaining,
                            error_message: hint_msg.clone(),
                        });
                    }
                }
                append_log(&app, LogLevel::Warn, "send", &hint_msg);
            }
            Err(err) => {
                let hint_msg = format!(
                    "Couldn't send to {}: {} — {}",
                    target.alias,
                    err.message,
                    err.recovery.hint()
                );
                if let Ok(mut st) = app.lock() {
                    st.batch_active = false;
                    st.active_cancel = None;
                    st.progress_done = 0;
                    st.progress_total = 0;
                    st.progress_label.clear();
                    st.last_failed_batch = Some(FailedBatch {
                        target: target.clone(),
                        remaining: items,
                        error_message: hint_msg.clone(),
                    });
                }
                append_log(&app, LogLevel::Error, "send", &hint_msg);
            }
        }
    });
}

fn spawn_scan(app: Arc<Mutex<SharedApp>>) {
    refresh_qr_if_needed(&app);
    let (handle, identity, pc_port) = match app.lock() {
        Ok(mut st) => {
            if st.scanning {
                return;
            }
            st.scanning = true;
            (st.rt.handle().clone(), st.identity.clone(), st.pc_port)
        }
        Err(_) => return,
    };
    handle.spawn_blocking(move || {
        let mut reg = DiscoveryRegistry::new(PEER_TTL_MS);
        let _ = send_udp_beacon(
            identity.local_device_id(),
            identity.alias(),
            DeviceKind::Windows,
            default_caps(),
            pc_port,
            DEFAULT_DISCOVERY_PORT,
        );
        // Note: UDP beacons on DEFAULT_DISCOVERY_PORT (45318) are collected continuously by the
        // unified socket inside phone::start(), avoiding port double-bind conflicts.
        if let Ok(mdns) = MdnsService::advertise(
            identity.local_device_id(),
            identity.alias(),
            DeviceKind::Windows,
            default_caps(),
            pc_port,
        ) {
            if let Ok(beacons) =
                mdns.browse_once(identity.local_device_id(), Duration::from_millis(800))
            {
                for b in beacons {
                    reg.upsert(b, now_unix_ms(), false);
                }
            }
            mdns.shutdown();
        }
        let now = now_unix_ms();
        let peers: Vec<DiscoveredPeer> = reg
            .devices()
            .into_iter()
            .filter_map(|d| {
                d.endpoints.first().map(|e| DiscoveredPeer {
                    alias: d.alias.clone(),
                    addr: e.addr,
                    kind: d.kind,
                    last_seen_ms: now,
                })
            })
            .collect();
        upsert_peers(&app, peers);
        if let Ok(mut st) = app.lock() {
            st.scanning = false;
        }
    });
}

fn spawn_send_clipboard_to_peer(app: Arc<Mutex<SharedApp>>, target: DiscoveredPeer) {
    let (handle, identity) = match app.lock() {
        Ok(st) => (st.rt.handle().clone(), st.identity.clone()),
        Err(_) => return,
    };
    let Ok(Some(ClipboardPayload::Text(text))) = WindowsClipboard.read_current() else {
        append_log(
            &app,
            LogLevel::Warn,
            "clipboard",
            "Copy some text first, then click Send Clipboard.",
        );
        return;
    };
    let hash = blake3_hash(text.as_bytes());
    let mut hash_hex = String::with_capacity(64);
    for b in &hash {
        use core::fmt::Write;
        let _ = write!(&mut hash_hex, "{b:02x}");
    }
    let ev_id = EventId::from_bytes(identity.random_bytes().unwrap_or([1u8; 16]));
    let ev = ClipboardEvent {
        event_id: ev_id,
        origin_device: identity.local_device_id(),
        timestamp_ms: now_unix_ms(),
        content_hash_hex: hash_hex,
        marked_sensitive: false,
        payload: ClipboardPayload::Text(text.clone()),
    };
    let ok = app
        .lock()
        .ok()
        .and_then(|mut st| st.clipboard_engine.should_send_local(&ev).ok())
        .unwrap_or(false);
    if !ok {
        append_log(
            &app,
            LogLevel::Warn,
            "clipboard",
            "Skipped (duplicate, empty, or likely secret/OTP).",
        );
        return;
    }
    handle.spawn(async move {
        let wire = ClipboardWireMsg {
            event_id: ev_id,
            origin_device: identity.local_device_id(),
            timestamp_ms: now_unix_ms(),
            content_hash: hash,
            marked_sensitive: false,
            kind: ClipboardWireKind::PlainText,
            mime: String::new(),
            payload: text.into_bytes(),
        };
        let Ok(payload) = wire.encode() else { return };
        let Ok(frame) = Frame::new(
            FrameType::ClipboardEvent,
            FrameFlags(FrameFlags::PRIORITY_HIGH),
            0,
            payload,
        ) else {
            return;
        };
        match TcpTlsNode::connect(
            target.addr,
            &identity,
            Arc::new(PeerPinPolicy::InteractivePairing),
        )
        .await
        {
            Ok((mut tls, _)) => match write_frame(&mut tls, &frame).await {
                Ok(()) => append_log(
                    &app,
                    LogLevel::Info,
                    "clipboard",
                    &format!("Clipboard sent to {} ✓", target.alias),
                ),
                Err(e) => append_log(&app, LogLevel::Error, "clipboard", &e.to_string()),
            },
            Err(e) => append_log(&app, LogLevel::Error, "clipboard", &e.to_string()),
        }
    });
}

// Drawing helpers (called only inside double-buffered WM_PAINT).
unsafe fn round_card(hdc: HDC, r: RECT, radius: i32, fill: COLORREF, stroke: COLORREF, thick: i32) {
    let br = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, thick, stroke);
    let old_b = SelectObject(hdc, br);
    let old_p = SelectObject(hdc, pen);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    DeleteObject(br);
    DeleteObject(pen);
}

#[allow(clippy::arithmetic_side_effects)]
unsafe fn draw_circle(
    hdc: HDC,
    cx: i32,
    cy: i32,
    radius: i32,
    fill: COLORREF,
    stroke: COLORREF,
    thick: i32,
) {
    let br = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, thick, stroke);
    let old_b = SelectObject(hdc, br);
    let old_p = SelectObject(hdc, pen);
    Ellipse(hdc, cx - radius, cy - radius, cx + radius, cy + radius);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    DeleteObject(br);
    DeleteObject(pen);
}

unsafe fn draw_txt(
    hdc: HDC,
    text: &str,
    mut r: RECT,
    font: windows_sys::Win32::Graphics::Gdi::HGDIOBJ,
    color: COLORREF,
    flags: u32,
) {
    let old_f = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let w = wide(text);
    DrawTextW(hdc, w.as_ptr(), -1, &mut r, flags);
    SelectObject(hdc, old_f);
}

unsafe fn make_font(size: i32, weight: i32) -> windows_sys::Win32::Graphics::Gdi::HGDIOBJ {
    let name = wide("Segoe UI");
    CreateFontW(
        size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        0,
        0,
        0,
        CLEARTYPE_Q as u8 as u32,
        0,
        name.as_ptr(),
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_pill(
    hdc: HDC,
    zones: &mut Vec<HitZone>,
    hover_idx: Option<usize>,
    rect: RECT,
    label: &str,
    action: Action,
    fill: COLORREF,
    hover_fill: COLORREF,
    stroke: COLORREF,
    fg: COLORREF,
    font: windows_sys::Win32::Graphics::Gdi::HGDIOBJ,
) {
    let idx = zones.len();
    let is_hover = hover_idx == Some(idx);
    round_card(
        hdc,
        rect,
        18,
        if is_hover { hover_fill } else { fill },
        stroke,
        1,
    );
    draw_txt(
        hdc,
        label,
        rect,
        font,
        fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    zones.push(HitZone { rect, action });
}

fn pt_in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

/// Draws the sharp geometric RustLink purple lightning-arrow "R" brand logo via GDI polygons.
#[allow(clippy::arithmetic_side_effects)]
unsafe fn draw_brand_logo(
    hdc: HDC,
    x: i32,
    y: i32,
    size: i32,
    primary: COLORREF,
    highlight: COLORREF,
) {
    let sc = |v: i32| -> i32 { (v * size) / 108 };
    let pts_r: [POINT; 14] = [
        POINT {
            x: x + sc(29),
            y: y + sc(22),
        },
        POINT {
            x: x + sc(70),
            y: y + sc(22),
        },
        POINT {
            x: x + sc(84),
            y: y + sc(32),
        },
        POINT {
            x: x + sc(81),
            y: y + sc(48),
        },
        POINT {
            x: x + sc(64),
            y: y + sc(59),
        },
        POINT {
            x: x + sc(81),
            y: y + sc(86),
        },
        POINT {
            x: x + sc(61),
            y: y + sc(86),
        },
        POINT {
            x: x + sc(48),
            y: y + sc(61),
        },
        POINT {
            x: x + sc(40),
            y: y + sc(61),
        },
        POINT {
            x: x + sc(34),
            y: y + sc(86),
        },
        POINT {
            x: x + sc(18),
            y: y + sc(86),
        },
        POINT {
            x: x + sc(25),
            y: y + sc(58),
        },
        POINT {
            x: x + sc(40),
            y: y + sc(58),
        },
        POINT {
            x: x + sc(43),
            y: y + sc(22),
        },
    ];
    let br = CreateSolidBrush(primary);
    let pen = CreatePen(PS_SOLID, 1, primary);
    let ob = SelectObject(hdc, br);
    let op = SelectObject(hdc, pen);
    let _ = Polygon(hdc, pts_r.as_ptr(), pts_r.len() as i32);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    DeleteObject(br);
    DeleteObject(pen);

    // Cutout counter inside the R bowl (subtle highlight bar matching SVG).
    let slash: [POINT; 4] = [
        POINT {
            x: x + sc(21),
            y: y + sc(45),
        },
        POINT {
            x: x + sc(64),
            y: y + sc(45),
        },
        POINT {
            x: x + sc(60),
            y: y + sc(53),
        },
        POINT {
            x: x + sc(19),
            y: y + sc(53),
        },
    ];
    let hb = CreateSolidBrush(highlight);
    let hp = CreatePen(PS_SOLID, 1, highlight);
    let ob2 = SelectObject(hdc, hb);
    let op2 = SelectObject(hdc, hp);
    let _ = Polygon(hdc, slash.as_ptr(), slash.len() as i32);
    SelectObject(hdc, ob2);
    SelectObject(hdc, op2);
    DeleteObject(hb);
    DeleteObject(hp);
}

/// Returns a crisp `(tag, bg_color)` file-type badge matching the reference visual design.
fn file_badge_style(name: &str) -> (&'static str, COLORREF) {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
        || lower.ends_with(".bmp")
    {
        ("IMG", rgb(37, 99, 235))
    } else if lower.ends_with(".zip")
        || lower.ends_with(".7z")
        || lower.ends_with(".rar")
        || lower.ends_with(".tar")
        || lower.ends_with(".gz")
    {
        ("ZIP", rgb(217, 119, 6))
    } else if lower.ends_with(".mp3")
        || lower.ends_with(".wav")
        || lower.ends_with(".flac")
        || lower.ends_with(".m4a")
        || lower.ends_with(".ogg")
    {
        ("AUD", rgb(124, 58, 237))
    } else if lower.ends_with(".mp4")
        || lower.ends_with(".mkv")
        || lower.ends_with(".mov")
        || lower.ends_with(".webm")
        || lower.ends_with(".avi")
    {
        ("VID", rgb(225, 29, 72))
    } else if lower.ends_with(".pdf") {
        ("PDF", rgb(220, 38, 38))
    } else {
        ("DOC", rgb(79, 70, 229))
    }
}

#[allow(clippy::arithmetic_side_effects)]
unsafe fn paint_ui(hwnd: HWND, app: &Arc<Mutex<SharedApp>>) {
    let mut ps: PAINTSTRUCT = core::mem::zeroed();
    let hdc_win = BeginPaint(hwnd, &mut ps);
    let mut client: RECT = core::mem::zeroed();
    GetClientRect(hwnd, &mut client);
    let cw = (client.right - client.left).max(1);
    let ch = (client.bottom - client.top).max(1);

    let hdc = CreateCompatibleDC(hdc_win);
    let bmp = CreateCompatibleBitmap(hdc_win, cw, ch);
    let old_bmp = SelectObject(hdc, bmp);

    let (
        dark,
        active_tab,
        alias,
        ip_str,
        status,
        queue_items,
        queue_total,
        queue_scroll,
        peers,
        web_url,
        qr_w,
        qr_h,
        qr_bgra,
        auto_accept,
        conflict,
        dl_dir,
        prog_done,
        prog_total,
        prog_label,
        batch_active,
        can_cancel,
        failed_error,
        has_completed_folder,
        phase,
        hover_idx,
    ) = match app.lock() {
        Ok(st) => {
            let items: Vec<(String, u64)> = st
                .selected_queue
                .iter()
                .map(|i| (i.relative_path.as_unix_string(), i.size_bytes))
                .collect();
            let total_sz: u64 = st.selected_queue.iter().map(|i| i.size_bytes).sum();
            let ip = phone::lan_ipv4_list(st.pc_port)
                .into_iter()
                .next()
                .unwrap_or_else(|| "No Wi-Fi".to_owned());
            (
                st.dark_mode,
                if st.show_settings {
                    NavTab::Settings
                } else {
                    st.active_tab
                },
                st.identity.alias().to_owned(),
                ip,
                st.status_line.clone(),
                items,
                total_sz,
                st.queue_scroll,
                st.peers.clone(),
                st.web_share.as_ref().map(|w| w.url().to_owned()),
                st.qr_w,
                st.qr_h,
                st.qr_bgra.clone(),
                st.auto_accept_paired,
                st.conflict_policy,
                st.download_dir.display().to_string(),
                st.progress_done,
                st.progress_total,
                st.progress_label.clone(),
                st.batch_active,
                st.batch_active && st.active_cancel.is_some(),
                st.last_failed_batch
                    .as_ref()
                    .map(|f| f.error_message.clone()),
                st.last_completed_folder.is_some(),
                st.radar_phase,
                st.hover_idx,
            )
        }
        Err(_) => {
            BitBlt(hdc_win, 0, 0, cw, ch, hdc, 0, 0, SRCCOPY);
            SelectObject(hdc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(hdc);
            EndPaint(hwnd, &ps);
            return;
        }
    };

    let pal = if dark { DARK } else { LIGHT };
    let bg_br = CreateSolidBrush(pal.bg);
    FillRect(hdc, &client, bg_br);
    DeleteObject(bg_br);

    // Left Obsidian-Violet Sidebar matching the reference mockup
    let sb_rc = RECT {
        left: 0,
        top: 0,
        right: SIDEBAR_W,
        bottom: ch,
    };
    let sb_br = CreateSolidBrush(pal.sidebar);
    FillRect(hdc, &sb_rc, sb_br);
    DeleteObject(sb_br);
    let div_rc = RECT {
        left: SIDEBAR_W,
        top: 0,
        right: SIDEBAR_W + 1,
        bottom: ch,
    };
    let div_br = CreateSolidBrush(pal.border);
    FillRect(hdc, &div_rc, div_br);
    DeleteObject(div_br);

    let f_brand = make_font(21, 700);
    let f_title = make_font(17, 700);
    let f_body = make_font(14, 400);
    let f_bold = make_font(14, 600);
    let f_small = make_font(12, 400);
    let f_badge = make_font(11, 700);
    let f_avatar = make_font(20, 700);

    let mut zones: Vec<HitZone> = Vec::with_capacity(28);

    // Sidebar Brand Logo + Wordmark
    draw_brand_logo(hdc, 18, 22, 34, pal.accent, pal.accent_bright);
    draw_txt(
        hdc,
        "RustLink",
        RECT {
            left: 58,
            top: 20,
            right: SIDEBAR_W - 10,
            bottom: 56,
        },
        f_brand,
        pal.text,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // Sidebar Nav Items
    let nav_items: [(NavTab, &str); 4] = [
        (NavTab::Home, "Home"),
        (NavTab::Transfers, "Transfers"),
        (NavTab::Settings, "Settings"),
        (NavTab::About, "About"),
    ];
    for (i, (tab, lbl)) in nav_items.iter().enumerate() {
        let ny = 86 + (i as i32) * 46;
        let is_active = active_tab == *tab;
        let r = RECT {
            left: 14,
            top: ny,
            right: SIDEBAR_W - 14,
            bottom: ny + 38,
        };
        let idx = zones.len();
        let is_hover = hover_idx == Some(idx);
        let fill = if is_active {
            pal.accent
        } else if is_hover {
            pal.surface_alt
        } else {
            pal.sidebar
        };
        round_card(
            hdc,
            r,
            12,
            fill,
            if is_active { pal.accent } else { fill },
            1,
        );
        draw_txt(
            hdc,
            lbl,
            RECT {
                left: 32,
                top: ny,
                right: SIDEBAR_W - 20,
                bottom: ny + 38,
            },
            f_bold,
            if is_active {
                pal.accent_text
            } else {
                pal.muted
            },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        zones.push(HitZone {
            rect: r,
            action: Action::SelectTab(*tab),
        });
    }

    // Sidebar footer version badge
    draw_brand_logo(hdc, 22, ch - 46, 22, pal.accent, pal.accent_bright);
    draw_txt(
        hdc,
        APP_VERSION_LABEL,
        RECT {
            left: 50,
            top: ch - 48,
            right: SIDEBAR_W - 16,
            bottom: ch - 22,
        },
        f_small,
        pal.muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // === MAIN CONTENT AREA ===
    let x0 = SIDEBAR_W + 20;
    let x_end = cw - 20;

    // Top mini bar: green status dot + Theme switch
    draw_circle(hdc, x0 + 6, 36, 4, pal.mint, pal.mint, 1);
    draw_txt(
        hdc,
        &format!("Visible as \"{alias}\"  •  Wi-Fi {ip_str}"),
        RECT {
            left: x0 + 18,
            top: 20,
            right: x_end - 110,
            bottom: 52,
        },
        f_small,
        pal.muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    draw_pill(
        hdc,
        &mut zones,
        hover_idx,
        RECT {
            left: x_end - 92,
            top: 21,
            right: x_end,
            bottom: 51,
        },
        if dark { "Light" } else { "Dark" },
        Action::ToggleTheme,
        pal.surface,
        pal.surface_alt,
        pal.border,
        pal.text,
        f_small,
    );

    let footer_top = ch - 56;
    let body_bot = footer_top - 14;

    match active_tab {
        NavTab::Settings => {
            let card = RECT {
                left: x0,
                top: 66,
                right: x_end,
                bottom: body_bot,
            };
            round_card(hdc, card, 20, pal.surface, pal.border, 1);
            draw_txt(
                hdc,
                "Settings & Pairing Details",
                RECT {
                    left: x0 + 24,
                    top: 84,
                    right: x_end - 24,
                    bottom: 112,
                },
                f_title,
                pal.text,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            let rows: [(&str, &str, &str, Action); 6] = [
                ("Downloads folder", &dl_dir, "Change", Action::ChangeFolder),
                (
                    "Duplicate filenames",
                    conflict_label(conflict),
                    "Cycle Rule",
                    Action::CycleConflict,
                ),
                (
                    "Auto-accept paired phone/browser",
                    if auto_accept {
                        "ON (this session)"
                    } else {
                        "OFF (asks once per batch)"
                    },
                    "Toggle",
                    Action::ToggleAutoAccept,
                ),
                (
                    "Pairing code & manual IP",
                    "Show 32-char code for manual Android pairing",
                    "Show Code",
                    Action::ShowManual,
                ),
                (
                    "Windows Firewall ports",
                    "PC 45317 · Android 45319 · Browser 45320",
                    "View Rules",
                    Action::ShowFirewall,
                ),
                (
                    "Diagnostics report",
                    "Export privacy-safe redacted text log",
                    "Export",
                    Action::ExportReport,
                ),
            ];
            for (i, (title, sub, btn_lbl, act)) in rows.iter().enumerate() {
                let y = 128 + (i as i32) * 62;
                let row_rc = RECT {
                    left: x0 + 22,
                    top: y,
                    right: x_end - 22,
                    bottom: y + 52,
                };
                round_card(hdc, row_rc, 14, pal.surface_alt, pal.border, 1);
                draw_txt(
                    hdc,
                    title,
                    RECT {
                        left: x0 + 40,
                        top: y + 6,
                        right: x_end - 180,
                        bottom: y + 28,
                    },
                    f_bold,
                    pal.text,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    sub,
                    RECT {
                        left: x0 + 40,
                        top: y + 27,
                        right: x_end - 180,
                        bottom: y + 46,
                    },
                    f_small,
                    pal.muted,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: x_end - 156,
                        top: y + 10,
                        right: x_end - 36,
                        bottom: y + 42,
                    },
                    btn_lbl,
                    act.clone(),
                    pal.surface,
                    pal.accent_soft,
                    pal.border,
                    pal.text,
                    f_bold,
                );
            }
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: x0 + 22,
                    top: 508,
                    right: x0 + 206,
                    bottom: 546,
                },
                "Reset Pairing QR",
                Action::ResetPairing,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_bold,
            );
        }
        NavTab::About => {
            let card = RECT {
                left: x0,
                top: 66,
                right: x_end,
                bottom: body_bot,
            };
            round_card(hdc, card, 20, pal.surface, pal.border, 1);
            draw_brand_logo(hdc, x0 + 36, 100, 74, pal.accent, pal.accent_bright);
            draw_txt(
                hdc,
                "RustLink",
                RECT {
                    left: x0 + 126,
                    top: 102,
                    right: x_end - 30,
                    bottom: 138,
                },
                f_brand,
                pal.text,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            draw_txt(
                hdc,
                "Share. Transfer. Connect.",
                RECT {
                    left: x0 + 126,
                    top: 138,
                    right: x_end - 30,
                    bottom: 162,
                },
                f_bold,
                pal.accent_bright,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            draw_txt(
                hdc,
                &format!(
                    "Version {APP_VERSION_LABEL}  •  100% Free & Open Source  •  MIT / Apache-2.0"
                ),
                RECT {
                    left: x0 + 126,
                    top: 162,
                    right: x_end - 30,
                    bottom: 184,
                },
                f_small,
                pal.muted,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );

            let specs = [
                (
                    "100% Offline",
                    "No cloud, no accounts, no ads, zero telemetry or CDNs.",
                ),
                (
                    "Blazing Fast",
                    "4-stream striped TCP+TLS 1.3 + tuned QUIC Cubic + BLAKE3.",
                ),
                (
                    "Zero Overwrites",
                    "Atomic KeepBoth promotion, Ed25519/P-256 pinning, DPAPI keys.",
                ),
                (
                    "Multi-File & Folders",
                    "Nested folders, single batch approval, ZIP64 Browser Share.",
                ),
            ];
            for (i, (t, s)) in specs.iter().enumerate() {
                let col = (i % 2) as i32;
                let row = (i / 2) as i32;
                let w = (x_end - x0 - 80) / 2;
                let sx = x0 + 34 + col * (w + 12);
                let sy = 216 + row * 84;
                let sr = RECT {
                    left: sx,
                    top: sy,
                    right: sx + w,
                    bottom: sy + 72,
                };
                round_card(hdc, sr, 14, pal.surface_alt, pal.border, 1);
                draw_circle(hdc, sx + 22, sy + 24, 5, pal.mint, pal.mint, 1);
                draw_txt(
                    hdc,
                    t,
                    RECT {
                        left: sx + 34,
                        top: sy + 12,
                        right: sx + w - 16,
                        bottom: sy + 34,
                    },
                    f_bold,
                    pal.text,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    s,
                    RECT {
                        left: sx + 18,
                        top: sy + 36,
                        right: sx + w - 16,
                        bottom: sy + 64,
                    },
                    f_small,
                    pal.muted,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }

            draw_txt(
                hdc,
                "GitHub Repository: github.com/Jack026/rustlink",
                RECT {
                    left: x0 + 34,
                    top: 416,
                    right: x_end - 34,
                    bottom: 440,
                },
                f_body,
                pal.muted,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: x0 + 34,
                    top: 452,
                    right: x0 + 278,
                    bottom: 492,
                },
                "Open GitHub (Free Releases)",
                Action::OpenGitHub,
                pal.accent,
                pal.accent_bright,
                pal.accent,
                pal.accent_text,
                f_bold,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: x0 + 292,
                    top: 452,
                    right: x0 + 472,
                    bottom: 492,
                },
                "Open Downloads",
                Action::OpenFolder,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_bold,
            );
        }
        NavTab::Transfers => {
            let card = RECT {
                left: x0,
                top: 66,
                right: x_end,
                bottom: body_bot,
            };
            round_card(hdc, card, 20, pal.surface, pal.border, 1);
            let title_lbl = if queue_items.is_empty() {
                "Transfer Queue & Controls".to_owned()
            } else {
                format_batch_summary(queue_items.len(), queue_total)
            };
            draw_txt(
                hdc,
                &title_lbl,
                RECT {
                    left: x0 + 24,
                    top: 84,
                    right: x_end - 340,
                    bottom: 114,
                },
                f_title,
                pal.text,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: x_end - 322,
                    top: 84,
                    right: x_end - 224,
                    bottom: 114,
                },
                "Add Files",
                Action::PickFiles,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_small,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: x_end - 216,
                    top: 84,
                    right: x_end - 114,
                    bottom: 114,
                },
                "Add Folder",
                Action::PickFolder,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_small,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: x_end - 106,
                    top: 84,
                    right: x_end - 22,
                    bottom: 114,
                },
                "Clear All",
                Action::ClearFiles,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.muted,
                f_small,
            );

            if queue_items.is_empty() {
                draw_txt(
                    hdc,
                    "No files queued right now.",
                    RECT {
                        left: x0 + 24,
                        top: 240,
                        right: x_end - 24,
                        bottom: 268,
                    },
                    f_title,
                    pal.text,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    "Click Add Files / Add Folder above, or drag & drop items onto RustLink.",
                    RECT {
                        left: x0 + 24,
                        top: 270,
                        right: x_end - 24,
                        bottom: 294,
                    },
                    f_body,
                    pal.muted,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: (x0 + x_end) / 2 - 90,
                        top: 312,
                        right: (x0 + x_end) / 2 + 90,
                        bottom: 348,
                    },
                    "Open Downloads",
                    Action::OpenFolder,
                    pal.accent,
                    pal.accent_bright,
                    pal.accent,
                    pal.accent_text,
                    f_bold,
                );
            } else {
                let vis_rows = 7usize;
                let max_scroll = queue_items.len().saturating_sub(vis_rows);
                let scroll = queue_scroll.min(max_scroll);
                for (vis_idx, (rel_path, sz)) in
                    queue_items.iter().skip(scroll).take(vis_rows).enumerate()
                {
                    let actual_idx = scroll.saturating_add(vis_idx);
                    let ry = 132 + (vis_idx as i32) * 56;
                    let row_rc = RECT {
                        left: x0 + 22,
                        top: ry,
                        right: x_end - 22,
                        bottom: ry + 48,
                    };
                    round_card(hdc, row_rc, 12, pal.surface_alt, pal.border, 1);
                    let (tag, badge_col) = file_badge_style(rel_path);
                    round_card(
                        hdc,
                        RECT {
                            left: x0 + 34,
                            top: ry + 10,
                            right: x0 + 70,
                            bottom: ry + 38,
                        },
                        8,
                        badge_col,
                        badge_col,
                        1,
                    );
                    draw_txt(
                        hdc,
                        tag,
                        RECT {
                            left: x0 + 34,
                            top: ry + 10,
                            right: x0 + 70,
                            bottom: ry + 38,
                        },
                        f_badge,
                        rgb(255, 255, 255),
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_txt(
                        hdc,
                        rel_path,
                        RECT {
                            left: x0 + 82,
                            top: ry + 4,
                            right: x_end - 170,
                            bottom: ry + 26,
                        },
                        f_bold,
                        pal.text,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                    draw_txt(
                        hdc,
                        &format!("Ready  •  {}", format_bytes(*sz)),
                        RECT {
                            left: x0 + 82,
                            top: ry + 26,
                            right: x_end - 170,
                            bottom: ry + 44,
                        },
                        f_small,
                        pal.mint,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_pill(
                        hdc,
                        &mut zones,
                        hover_idx,
                        RECT {
                            left: x_end - 66,
                            top: ry + 10,
                            right: x_end - 34,
                            bottom: ry + 38,
                        },
                        "×",
                        Action::RemoveQueueItem(actual_idx),
                        pal.surface,
                        pal.accent_soft,
                        pal.border,
                        pal.text,
                        f_bold,
                    );
                }
            }
            if queue_items.len() > 7 {
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: x_end - 102,
                        top: body_bot - 42,
                        right: x_end - 66,
                        bottom: body_bot - 12,
                    },
                    "▲",
                    Action::QueuePrev,
                    pal.surface_alt,
                    pal.accent_soft,
                    pal.border,
                    pal.text,
                    f_small,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: x_end - 60,
                        top: body_bot - 42,
                        right: x_end - 24,
                        bottom: body_bot - 12,
                    },
                    "▼",
                    Action::QueueNext,
                    pal.surface_alt,
                    pal.accent_soft,
                    pal.border,
                    pal.text,
                    f_small,
                );
            }
        }
        NavTab::Home => {
            let left_r = x0 + 498;
            let drop_top = 66;
            let drop_bot = if queue_items.is_empty() { 268 } else { 326 };
            let drop_rc = RECT {
                left: x0,
                top: drop_top,
                right: left_r,
                bottom: drop_bot,
            };
            let mid_x = (x0 + left_r) / 2;

            if queue_items.is_empty() {
                let drop_idx = zones.len();
                let drop_hover = hover_idx == Some(drop_idx);
                round_card(
                    hdc,
                    drop_rc,
                    20,
                    if drop_hover {
                        pal.accent_soft
                    } else {
                        pal.drop_bg
                    },
                    pal.accent,
                    2,
                );
                zones.push(HitZone {
                    rect: drop_rc,
                    action: Action::PickFiles,
                });

                draw_circle(hdc, mid_x, 120, 26, pal.accent, pal.accent, 1);
                draw_txt(
                    hdc,
                    "↑",
                    RECT {
                        left: mid_x - 26,
                        top: 94,
                        right: mid_x + 26,
                        bottom: 146,
                    },
                    f_brand,
                    pal.accent_text,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    "Drag & Drop Files Here",
                    RECT {
                        left: x0 + 16,
                        top: 154,
                        right: left_r - 16,
                        bottom: 180,
                    },
                    f_title,
                    pal.text,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    "or browse files & nested folders below",
                    RECT {
                        left: x0 + 16,
                        top: 180,
                        right: left_r - 16,
                        bottom: 204,
                    },
                    f_small,
                    pal.muted,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: mid_x - 124,
                        top: 214,
                        right: mid_x - 6,
                        bottom: 248,
                    },
                    "Browse Files",
                    Action::PickFiles,
                    pal.surface,
                    pal.accent_soft,
                    pal.accent,
                    pal.text,
                    f_bold,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: mid_x + 6,
                        top: 214,
                        right: mid_x + 124,
                        bottom: 248,
                    },
                    "Add Folder",
                    Action::PickFolder,
                    pal.surface,
                    pal.accent_soft,
                    pal.border,
                    pal.text,
                    f_bold,
                );
            } else {
                round_card(hdc, drop_rc, 20, pal.drop_bg, pal.accent, 2);
                let summary = format_batch_summary(queue_items.len(), queue_total);
                draw_txt(
                    hdc,
                    &summary,
                    RECT {
                        left: x0 + 16,
                        top: 80,
                        right: left_r - 238,
                        bottom: 108,
                    },
                    f_bold,
                    pal.text,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: left_r - 232,
                        top: 78,
                        right: left_r - 154,
                        bottom: 108,
                    },
                    "Add Files",
                    Action::PickFiles,
                    pal.surface,
                    pal.accent_soft,
                    pal.border,
                    pal.text,
                    f_small,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: left_r - 148,
                        top: 78,
                        right: left_r - 68,
                        bottom: 108,
                    },
                    "Folder",
                    Action::PickFolder,
                    pal.surface,
                    pal.accent_soft,
                    pal.border,
                    pal.text,
                    f_small,
                );
                draw_pill(
                    hdc,
                    &mut zones,
                    hover_idx,
                    RECT {
                        left: left_r - 62,
                        top: 78,
                        right: left_r - 14,
                        bottom: 108,
                    },
                    "Clear",
                    Action::ClearFiles,
                    pal.surface,
                    pal.surface_alt,
                    pal.border,
                    pal.muted,
                    f_small,
                );

                let max_scroll = queue_items.len().saturating_sub(3);
                let scroll = queue_scroll.min(max_scroll);
                for (vis_idx, (rel_path, sz)) in queue_items.iter().skip(scroll).take(3).enumerate()
                {
                    let actual_idx = scroll.saturating_add(vis_idx);
                    let ry = 120 + (vis_idx as i32) * 50;
                    let row_rc = RECT {
                        left: x0 + 14,
                        top: ry,
                        right: left_r - 14,
                        bottom: ry + 44,
                    };
                    round_card(hdc, row_rc, 12, pal.surface, pal.border, 1);
                    let (tag, badge_col) = file_badge_style(rel_path);
                    round_card(
                        hdc,
                        RECT {
                            left: x0 + 24,
                            top: ry + 9,
                            right: x0 + 58,
                            bottom: ry + 35,
                        },
                        7,
                        badge_col,
                        badge_col,
                        1,
                    );
                    draw_txt(
                        hdc,
                        tag,
                        RECT {
                            left: x0 + 24,
                            top: ry + 9,
                            right: x0 + 58,
                            bottom: ry + 35,
                        },
                        f_badge,
                        rgb(255, 255, 255),
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_txt(
                        hdc,
                        rel_path,
                        RECT {
                            left: x0 + 68,
                            top: ry + 4,
                            right: left_r - 122,
                            bottom: ry + 24,
                        },
                        f_bold,
                        pal.text,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                    draw_txt(
                        hdc,
                        &format!("Ready  •  {}", format_bytes(*sz)),
                        RECT {
                            left: x0 + 68,
                            top: ry + 23,
                            right: left_r - 122,
                            bottom: ry + 40,
                        },
                        f_small,
                        pal.mint,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_pill(
                        hdc,
                        &mut zones,
                        hover_idx,
                        RECT {
                            left: left_r - 52,
                            top: ry + 9,
                            right: left_r - 24,
                            bottom: ry + 35,
                        },
                        "×",
                        Action::RemoveQueueItem(actual_idx),
                        pal.surface_alt,
                        pal.accent_soft,
                        pal.border,
                        pal.text,
                        f_bold,
                    );
                }
                let hint_r = if queue_items.len() > 3 {
                    left_r - 134
                } else {
                    left_r - 16
                };
                draw_txt(
                    hdc,
                    "Click a nearby device below or scan Phone QR →",
                    RECT {
                        left: x0 + 18,
                        top: 278,
                        right: hint_r,
                        bottom: 312,
                    },
                    f_small,
                    pal.mint,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                if queue_items.len() > 3 {
                    let shown_end = scroll.saturating_add(3).min(queue_items.len());
                    draw_txt(
                        hdc,
                        &format!("{}-{}/{}", scroll + 1, shown_end, queue_items.len()),
                        RECT {
                            left: left_r - 132,
                            top: 280,
                            right: left_r - 82,
                            bottom: 308,
                        },
                        f_small,
                        pal.muted,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_pill(
                        hdc,
                        &mut zones,
                        hover_idx,
                        RECT {
                            left: left_r - 80,
                            top: 280,
                            right: left_r - 50,
                            bottom: 308,
                        },
                        "▲",
                        Action::QueuePrev,
                        pal.surface,
                        pal.accent_soft,
                        pal.border,
                        pal.text,
                        f_small,
                    );
                    draw_pill(
                        hdc,
                        &mut zones,
                        hover_idx,
                        RECT {
                            left: left_r - 46,
                            top: 280,
                            right: left_r - 16,
                            bottom: 308,
                        },
                        "▼",
                        Action::QueueNext,
                        pal.surface,
                        pal.accent_soft,
                        pal.border,
                        pal.text,
                        f_small,
                    );
                }
            }

            // Nearby Devices Card
            let near_top = drop_bot + 14;
            let near_rc = RECT {
                left: x0,
                top: near_top,
                right: left_r,
                bottom: body_bot,
            };
            round_card(hdc, near_rc, 20, pal.surface, pal.border, 1);
            draw_txt(
                hdc,
                "Nearby Devices",
                RECT {
                    left: x0 + 20,
                    top: near_top + 12,
                    right: left_r - 110,
                    bottom: near_top + 40,
                },
                f_title,
                pal.text,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: left_r - 102,
                    top: near_top + 12,
                    right: left_r - 16,
                    bottom: near_top + 40,
                },
                "Refresh",
                Action::ScanNow,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_small,
            );

            if peers.is_empty() {
                let radar_top = near_top + 46;
                let radar_bot = near_rc.bottom - 52;
                let rcx = mid_x;
                let rcy = (radar_top + radar_bot) / 2;
                let max_r = ((radar_bot - radar_top) / 2 - 4).clamp(32, 76);
                let pulse = (phase % 22) as i32;
                let outer_r = (max_r - 22 + pulse).min(max_r);
                let mid_r = (outer_r - 14).max(24);
                let inner_r = 20.min(mid_r - 4);
                draw_circle(hdc, rcx, rcy, outer_r, pal.surface, pal.accent_soft, 2);
                draw_circle(hdc, rcx, rcy, mid_r, pal.accent_soft, pal.accent, 1);
                draw_circle(hdc, rcx, rcy, inner_r, pal.accent, pal.accent, 1);
                draw_txt(
                    hdc,
                    "PC",
                    RECT {
                        left: rcx - inner_r,
                        top: rcy - inner_r,
                        right: rcx + inner_r,
                        bottom: rcy + inner_r,
                    },
                    f_bold,
                    pal.accent_text,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    "Searching for nearby RustLink PCs on Wi-Fi…",
                    RECT {
                        left: x0 + 20,
                        top: near_rc.bottom - 48,
                        right: left_r - 20,
                        bottom: near_rc.bottom - 28,
                    },
                    f_body,
                    pal.text,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                draw_txt(
                    hdc,
                    "Sending to a phone? Scan the QR code on the right →",
                    RECT {
                        left: x0 + 20,
                        top: near_rc.bottom - 28,
                        right: left_r - 20,
                        bottom: near_rc.bottom - 8,
                    },
                    f_small,
                    pal.muted,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            } else {
                let grid_top = near_top + 50;
                let avail_h = (near_rc.bottom - 12 - grid_top).max(112);
                let row_step = avail_h / 2;
                let tile_h = (row_step - 8).clamp(58, 96);
                let tile_w = (left_r - x0 - 44) / 2;
                for (i, peer) in peers.iter().take(4).enumerate() {
                    let col = (i % 2) as i32;
                    let row = (i / 2) as i32;
                    let tx = x0 + 16 + col * (tile_w + 12);
                    let ty = grid_top + row * row_step;
                    let tile = RECT {
                        left: tx,
                        top: ty,
                        right: tx + tile_w,
                        bottom: ty + tile_h,
                    };
                    let idx = zones.len();
                    let is_hover = hover_idx == Some(idx);
                    round_card(
                        hdc,
                        tile,
                        16,
                        if is_hover {
                            pal.accent_soft
                        } else {
                            pal.surface_alt
                        },
                        if is_hover { pal.accent } else { pal.border },
                        1,
                    );
                    let cy = ty + tile_h / 2;
                    draw_circle(hdc, tx + 28, cy, 18, pal.accent, pal.accent, 1);
                    let init = peer
                        .alias
                        .chars()
                        .next()
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_else(|| "D".to_owned());
                    draw_txt(
                        hdc,
                        &init,
                        RECT {
                            left: tx + 10,
                            top: cy - 18,
                            right: tx + 46,
                            bottom: cy + 18,
                        },
                        f_avatar,
                        pal.accent_text,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_txt(
                        hdc,
                        &peer.alias,
                        RECT {
                            left: tx + 54,
                            top: ty + 10,
                            right: tx + tile_w - 10,
                            bottom: ty + 32,
                        },
                        f_bold,
                        pal.text,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                    draw_circle(hdc, tx + 59, ty + 40, 3, pal.mint, pal.mint, 1);
                    draw_txt(
                        hdc,
                        if peer.kind == DeviceKind::Android {
                            "Android • Send"
                        } else {
                            "PC • Send"
                        },
                        RECT {
                            left: tx + 68,
                            top: ty + 31,
                            right: tx + tile_w - 10,
                            bottom: ty + 49,
                        },
                        f_small,
                        pal.mint,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    zones.push(HitZone {
                        rect: tile,
                        action: Action::SendToPeer(i),
                    });
                }
            }

            // Right Column: Phone QR + Quick Actions
            let rx = left_r + 16;
            let qr_card = RECT {
                left: rx,
                top: 66,
                right: x_end,
                bottom: 454,
            };
            round_card(hdc, qr_card, 20, pal.surface, pal.border, 1);
            draw_txt(
                hdc,
                if web_url.is_some() {
                    "Scan with Phone Camera"
                } else {
                    "Share with a Phone"
                },
                RECT {
                    left: rx + 16,
                    top: 82,
                    right: x_end - 16,
                    bottom: 108,
                },
                f_title,
                pal.text,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            draw_txt(
                hdc,
                if web_url.is_some() {
                    "Browser Share ON · No app needed"
                } else {
                    "RustLink Android QR · TLS 1.3"
                },
                RECT {
                    left: rx + 16,
                    top: 108,
                    right: x_end - 16,
                    bottom: 128,
                },
                f_small,
                if web_url.is_some() {
                    pal.mint
                } else {
                    pal.muted
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );

            let qr_mid = (rx + x_end) / 2;
            let qr_box = RECT {
                left: qr_mid - 92,
                top: 140,
                right: qr_mid + 92,
                bottom: 324,
            };
            round_card(hdc, qr_box, 14, rgb(255, 255, 255), pal.border, 1);
            if qr_w > 0 && qr_h > 0 && !qr_bgra.is_empty() {
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: qr_w as i32,
                        biHeight: -(qr_h as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        biSizeImage: 0,
                        biXPelsPerMeter: 0,
                        biYPelsPerMeter: 0,
                        biClrUsed: 0,
                        biClrImportant: 0,
                    },
                    bmiColors: [core::mem::zeroed(); 1],
                };
                let side = 162;
                StretchDIBits(
                    hdc,
                    qr_mid - side / 2,
                    232 - side / 2,
                    side,
                    side,
                    0,
                    0,
                    qr_w as i32,
                    qr_h as i32,
                    qr_bgra.as_ptr().cast(),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }

            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: rx + 18,
                    top: 342,
                    right: x_end - 18,
                    bottom: 382,
                },
                if web_url.is_some() {
                    "Stop Phone Camera Share"
                } else {
                    "Use Phone Camera (No App)"
                },
                Action::ToggleWebShare,
                if web_url.is_some() {
                    pal.mint
                } else {
                    pal.accent
                },
                if web_url.is_some() {
                    rgb(74, 222, 128)
                } else {
                    pal.accent_bright
                },
                if web_url.is_some() {
                    pal.mint
                } else {
                    pal.accent
                },
                if web_url.is_some() {
                    rgb(5, 46, 22)
                } else {
                    pal.accent_text
                },
                f_bold,
            );
            let hw = (x_end - rx - 46) / 2;
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: rx + 18,
                    top: 394,
                    right: rx + 18 + hw,
                    bottom: 432,
                },
                "Copy Link",
                Action::CopyLink,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_bold,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: rx + 28 + hw,
                    top: 394,
                    right: x_end - 18,
                    bottom: 432,
                },
                "Manual Code",
                Action::ShowManual,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_bold,
            );

            // Quick Actions Card
            let act_rc = RECT {
                left: rx,
                top: 468,
                right: x_end,
                bottom: body_bot,
            };
            round_card(hdc, act_rc, 20, pal.surface, pal.border, 1);
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: rx + 18,
                    top: 484,
                    right: rx + 18 + hw,
                    bottom: 522,
                },
                "Open Folder",
                Action::OpenFolder,
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_bold,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: rx + 28 + hw,
                    top: 484,
                    right: x_end - 18,
                    bottom: 522,
                },
                if peers.is_empty() {
                    "GitHub"
                } else {
                    "Send Clipboard"
                },
                if peers.is_empty() {
                    Action::OpenGitHub
                } else {
                    Action::SendClipboard
                },
                pal.surface_alt,
                pal.accent_soft,
                pal.border,
                pal.text,
                f_bold,
            );
            draw_pill(
                hdc,
                &mut zones,
                hover_idx,
                RECT {
                    left: rx + 18,
                    top: 534,
                    right: x_end - 18,
                    bottom: 568,
                },
                if auto_accept {
                    "Auto-accept: ON  (click to ask each batch)"
                } else {
                    "Auto-accept: OFF  (asks once per batch)"
                },
                Action::ToggleAutoAccept,
                if auto_accept {
                    pal.accent_soft
                } else {
                    pal.surface_alt
                },
                pal.accent_soft,
                if auto_accept { pal.mint } else { pal.border },
                if auto_accept { pal.mint } else { pal.muted },
                f_small,
            );
        }
    }

    // Bottom Live Progress / Status Bar
    let foot_rc = RECT {
        left: x0,
        top: footer_top,
        right: x_end,
        bottom: ch - 16,
    };
    round_card(hdc, foot_rc, 16, pal.surface, pal.border, 1);
    if batch_active || (prog_total > 0 && can_cancel) {
        let track = RECT {
            left: x0 + 18,
            top: ch - 29,
            right: x_end - 110,
            bottom: ch - 23,
        };
        round_card(hdc, track, 6, pal.surface_alt, pal.surface_alt, 1);
        let pct = prog_done
            .min(prog_total)
            .saturating_mul(100)
            .checked_div(prog_total)
            .unwrap_or(0);
        let fill_w = ((track.right - track.left) as u64).saturating_mul(pct) / 100;
        if fill_w > 0 {
            round_card(
                hdc,
                RECT {
                    left: track.left,
                    top: track.top,
                    right: track.left + fill_w as i32,
                    bottom: track.bottom,
                },
                6,
                pal.accent,
                pal.accent,
                1,
            );
        }
        let lbl = if prog_label.is_empty() {
            format!("Transferring…  ({pct}%)")
        } else {
            format!("{prog_label}  ({pct}%)")
        };
        draw_txt(
            hdc,
            &lbl,
            RECT {
                left: x0 + 18,
                top: ch - 52,
                right: x_end - 110,
                bottom: ch - 30,
            },
            f_small,
            pal.text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_pill(
            hdc,
            &mut zones,
            hover_idx,
            RECT {
                left: x_end - 98,
                top: ch - 50,
                right: x_end - 14,
                bottom: ch - 22,
            },
            "Cancel",
            Action::CancelTransfer,
            pal.surface_alt,
            pal.accent_soft,
            pal.border,
            pal.text,
            f_small,
        );
    } else if prog_total > 0 {
        let track = RECT {
            left: x0 + 18,
            top: ch - 29,
            right: x_end - 18,
            bottom: ch - 23,
        };
        round_card(hdc, track, 6, pal.surface_alt, pal.surface_alt, 1);
        let pct = prog_done
            .min(prog_total)
            .saturating_mul(100)
            .checked_div(prog_total)
            .unwrap_or(0);
        let fill_w = ((track.right - track.left) as u64).saturating_mul(pct) / 100;
        if fill_w > 0 {
            round_card(
                hdc,
                RECT {
                    left: track.left,
                    top: track.top,
                    right: track.left + fill_w as i32,
                    bottom: track.bottom,
                },
                6,
                pal.mint,
                pal.mint,
                1,
            );
        }
        draw_txt(
            hdc,
            &format!("{prog_label}  ({pct}%)"),
            RECT {
                left: x0 + 18,
                top: ch - 52,
                right: x_end - 18,
                bottom: ch - 30,
            },
            f_small,
            pal.text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    } else if let Some(err_msg) = failed_error {
        draw_txt(
            hdc,
            &err_msg,
            RECT {
                left: x0 + 18,
                top: ch - 54,
                right: x_end - 110,
                bottom: ch - 18,
            },
            f_small,
            pal.text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_pill(
            hdc,
            &mut zones,
            hover_idx,
            RECT {
                left: x_end - 98,
                top: ch - 50,
                right: x_end - 14,
                bottom: ch - 22,
            },
            "Retry",
            Action::RetryBatch,
            pal.accent,
            pal.accent_bright,
            pal.accent,
            pal.accent_text,
            f_small,
        );
    } else if has_completed_folder {
        draw_txt(
            hdc,
            &status,
            RECT {
                left: x0 + 18,
                top: ch - 54,
                right: x_end - 134,
                bottom: ch - 18,
            },
            f_small,
            pal.mint,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_pill(
            hdc,
            &mut zones,
            hover_idx,
            RECT {
                left: x_end - 122,
                top: ch - 50,
                right: x_end - 14,
                bottom: ch - 22,
            },
            "Open Folder",
            Action::OpenFolder,
            pal.surface_alt,
            pal.accent_soft,
            pal.mint,
            pal.text,
            f_small,
        );
    } else {
        draw_txt(
            hdc,
            &status,
            RECT {
                left: x0 + 18,
                top: ch - 54,
                right: x_end - 18,
                bottom: ch - 18,
            },
            f_small,
            pal.muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    BitBlt(hdc_win, 0, 0, cw, ch, hdc, 0, 0, SRCCOPY);

    for f in [f_brand, f_title, f_body, f_bold, f_small, f_badge, f_avatar] {
        DeleteObject(f);
    }
    SelectObject(hdc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(hdc);
    EndPaint(hwnd, &ps);

    if let Ok(mut st) = app.lock() {
        st.zones = zones;
    }
}

fn handle_action(hwnd: HWND, app: &Arc<Mutex<SharedApp>>, action: Action) {
    match action {
        Action::SelectTab(tab) => {
            if let Ok(mut st) = app.lock() {
                st.active_tab = tab;
                st.show_settings = tab == NavTab::Settings;
                st.hover_idx = None;
            }
        }
        Action::OpenGitHub => {
            let _ = std::process::Command::new("explorer.exe")
                .arg(GITHUB_URL)
                .spawn();
        }
        Action::ToggleTheme => {
            if let Ok(mut st) = app.lock() {
                st.dark_mode = !st.dark_mode;
            }
        }
        Action::PickFiles => {
            let files = pick_files_dialog();
            if !files.is_empty() {
                add_selected_paths(app, files);
            }
        }
        Action::PickFolder => {
            if let Some(dir) = pick_folder_dialog() {
                add_selected_paths(app, vec![dir]);
            }
        }
        Action::ClearFiles => {
            if let Ok(mut st) = app.lock() {
                st.selected_queue.clear();
                sync_selected_files_from_queue(&mut st);
                st.queue_scroll = 0;
                st.status_line = "Selection cleared — drop files or folders anytime.".to_owned();
            }
        }
        Action::RemoveQueueItem(idx) => {
            let msg = {
                let Ok(mut st) = app.lock() else { return };
                if idx < st.selected_queue.len() {
                    st.selected_queue.remove(idx);
                    sync_selected_files_from_queue(&mut st);
                }
                if st.selected_queue.is_empty() {
                    "Selection cleared — drop files or folders anytime.".to_owned()
                } else {
                    let total: u64 = st.selected_queue.iter().map(|i| i.size_bytes).sum();
                    let count = st.selected_queue.len();
                    let noun = if count == 1 { "item" } else { "items" };
                    format!("{count} {noun} ready ({})", format_bytes(total))
                }
            };
            append_log(app, LogLevel::Info, "files", &msg);
        }
        Action::QueuePrev => {
            if let Ok(mut st) = app.lock() {
                st.queue_scroll = st.queue_scroll.saturating_sub(1);
            }
        }
        Action::QueueNext => {
            if let Ok(mut st) = app.lock() {
                if st.queue_scroll.saturating_add(3) < st.selected_queue.len() {
                    st.queue_scroll = st.queue_scroll.saturating_add(1);
                }
            }
        }
        Action::CancelTransfer => {
            if let Ok(mut st) = app.lock() {
                if let Some(cancel) = st.active_cancel.as_ref() {
                    cancel.store(true, Ordering::Relaxed);
                    st.status_line = "Cancelling transfer…".to_owned();
                }
            }
        }
        Action::RetryBatch => {
            let retry = app.lock().ok().and_then(|mut st| {
                if st.batch_active {
                    None
                } else {
                    st.last_failed_batch.take()
                }
            });
            if let Some(failed) = retry {
                spawn_send_items(app.clone(), failed.target, failed.remaining);
            }
        }
        Action::ToggleWebShare => {
            let msg = {
                let Ok(mut st) = app.lock() else { return };
                if let Some(ws) = st.web_share.take() {
                    ws.stop();
                    let uri = st.qr_uri_app.clone();
                    if let Ok((w, h, bgra)) = make_qr_dib(&uri) {
                        st.qr_w = w;
                        st.qr_h = h;
                        st.qr_bgra = bgra;
                    }
                    "Camera share stopped — showing RustLink App QR.".to_owned()
                } else {
                    let id = st.identity.clone();
                    drop(st);
                    match webshare::start_web_share(app.clone(), &id) {
                        Ok(handle) => {
                            let url = handle.url().to_owned();
                            let dib = make_qr_dib(&url);
                            if let Ok(mut st2) = app.lock() {
                                if let Ok((w, h, bgra)) = dib {
                                    st2.qr_w = w;
                                    st2.qr_h = h;
                                    st2.qr_bgra = bgra;
                                }
                                st2.web_share = Some(handle);
                            }
                            format!("Point any phone camera at the QR code • {url}")
                        }
                        Err(e) => e,
                    }
                }
            };
            append_log(app, LogLevel::Info, "share", &msg);
        }
        Action::CopyLink => {
            let link = app.lock().ok().map(|s| active_share_uri(&s).to_owned());
            if let Some(u) = link {
                if WindowsClipboard
                    .write_current(&ClipboardPayload::Text(u))
                    .is_ok()
                {
                    append_log(app, LogLevel::Info, "pairing", "Link copied to clipboard ✓");
                }
            }
        }
        Action::ShowManual => {
            let info = app.lock().ok().map(|st| {
                (
                    st.qr_uri_app.clone(),
                    st.web_share.as_ref().map(|w| w.url().to_owned()),
                )
            });
            if let Some((uri, web)) = info {
                let mut parts = uri.split('/').skip(3);
                let ips = parts.next().unwrap_or_default().replace(',', "  or  ");
                let key = parts.next().unwrap_or_default();
                let code = key
                    .as_bytes()
                    .chunks(4)
                    .map(String::from_utf8_lossy)
                    .collect::<Vec<_>>()
                    .join(" ");
                let web_line = web
                    .map(|u| format!("\n\nPhone browser link:\n{u}"))
                    .unwrap_or_default();
                show_info(
                    hwnd,
                    "Manual Pairing Code",
                    &format!("On Android, tap Enter code (or Paste link):\n\nPC address:\n{ips}\n\nPhone code:\n{code}{web_line}"),
                );
            }
        }
        Action::ResetPairing => {
            let pair = app
                .lock()
                .ok()
                .map(|s| (s.identity.clone(), s.pin.clone(), s.phone_port));
            if let Some((id, pin, pport)) = pair {
                if let Ok((uri, w, h, bgra)) = build_app_qr(&id, &pin, pport) {
                    if let Ok(mut st) = app.lock() {
                        if let Some(ws) = st.web_share.take() {
                            ws.stop();
                        }
                        st.qr_uri_app = uri;
                        st.qr_w = w;
                        st.qr_h = h;
                        st.qr_bgra = bgra;
                    }
                    append_log(
                        app,
                        LogLevel::Info,
                        "pairing",
                        "New QR code generated — old code revoked.",
                    );
                }
            }
        }
        Action::OpenFolder => {
            let folder = app.lock().ok().map(|s| {
                s.last_completed_folder
                    .clone()
                    .unwrap_or_else(|| s.download_dir.clone())
            });
            if let Some(dir) = folder {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
            }
        }
        Action::ToggleAutoAccept => {
            let on = match app.lock() {
                Ok(mut st) => {
                    st.auto_accept_paired = !st.auto_accept_paired;
                    st.auto_accept_paired
                }
                Err(_) => false,
            };
            append_log(
                app,
                LogLevel::Info,
                "security",
                if on {
                    "Auto-accept ON for this session — incoming files save directly."
                } else {
                    "Auto-accept OFF — RustLink will ask before saving."
                },
            );
        }
        Action::SendClipboard => {
            let peer = app.lock().ok().and_then(|s| s.peers.first().cloned());
            if let Some(p) = peer {
                spawn_send_clipboard_to_peer(app.clone(), p);
            }
        }
        Action::CycleConflict => {
            if let Ok(mut st) = app.lock() {
                st.conflict_policy = next_conflict(st.conflict_policy);
            }
        }
        Action::ChangeFolder => {
            if let Some(dir) = pick_folder_dialog() {
                if let Ok(mut st) = app.lock() {
                    st.download_dir = dir;
                }
                append_log(
                    app,
                    LogLevel::Info,
                    "settings",
                    "Downloads folder updated ✓",
                );
            }
        }
        Action::ScanNow => {
            refresh_qr_if_needed(app);
            spawn_scan(app.clone());
        }
        Action::ShowFirewall => {
            let (pc_p, ph_p) = app
                .lock()
                .ok()
                .map(|s| (s.pc_port, s.phone_port))
                .unwrap_or((DEFAULT_TRANSFER_PORT, phone::DEFAULT_PHONE_PORT));
            let rules = recommended_firewall_rules(pc_p)
                .into_iter()
                .map(|r| {
                    format!(
                        "{} — {} {} ({})",
                        r.rule_name, r.protocol, r.port, r.profile
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            show_info(
                hwnd,
                "Firewall Ports",
                &format!(
                    "{rules}\nAndroid app: TCP {ph_p}\nBrowser share (optional): TCP {}",
                    webshare::WEB_PORT
                ),
            );
        }
        Action::ExportReport => {
            let report = app.lock().ok().map(|s| {
                s.diagnostics
                    .export_report(env!("CARGO_PKG_VERSION"), "windows")
            });
            if let Some(rep) = report {
                let out = default_download_dir().join("rustlink-diagnostics.txt");
                let _ = std::fs::create_dir_all(default_download_dir());
                let _ = std::fs::write(&out, &rep);
                show_info(
                    hwnd,
                    "Report Saved",
                    &format!("Privacy-safe report saved to:\n{}", out.display()),
                );
            }
        }
        Action::SendToPeer(idx) => {
            let peer = app.lock().ok().and_then(|s| s.peers.get(idx).cloned());
            if let Some(p) = peer {
                spawn_send_batch(app.clone(), p);
            }
        }
    }
    // SAFETY: Redraw updated double-buffered UI cleanly.
    unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1, // Fully double-buffered; eliminates flicker completely.
        WM_DROPFILES_MSG => {
            if let Some(app) = APP.get() {
                let hdrop = wparam as HDROP;
                let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, ptr::null_mut(), 0);
                let mut paths = Vec::new();
                for i in 0..count {
                    let mut buf = vec![0u16; 1024];
                    let n = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                    if n > 0 {
                        paths.push(PathBuf::from(String::from_utf16_lossy(
                            &buf[..(n as usize)],
                        )));
                    }
                }
                DragFinish(hdrop);
                add_selected_paths(app, paths);
            }
            0
        }
        WM_TIMER => {
            if let Some(app) = APP.get() {
                if wparam == TIMER_RADAR {
                    let animate = if let Ok(mut st) = app.lock() {
                        st.radar_phase = st.radar_phase.wrapping_add(2);
                        !st.show_settings && st.active_tab == NavTab::Home && st.peers.is_empty()
                    } else {
                        false
                    };
                    if animate {
                        let r = RECT {
                            left: SIDEBAR_W + 20,
                            top: 280,
                            right: SIDEBAR_W + 520,
                            bottom: 615,
                        };
                        InvalidateRect(hwnd, &r, 0);
                    }
                } else if wparam == TIMER_DISCOVER {
                    spawn_scan(app.clone());
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if let Some(app) = APP.get() {
                let (changed, hovering) = if let Ok(mut st) = app.lock() {
                    // Reverse scan so nested child pills (e.g. Clear inside dropzone) win hit tests.
                    let next = st
                        .zones
                        .iter()
                        .enumerate()
                        .rev()
                        .find(|(_, z)| pt_in_rect(&z.rect, x, y))
                        .map(|(i, _)| i);
                    let ch = next != st.hover_idx;
                    st.hover_idx = next;
                    (ch, next.is_some())
                } else {
                    (false, false)
                };
                if hovering {
                    windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(LoadCursorW(
                        ptr::null_mut(),
                        IDC_HAND,
                    ));
                }
                if changed {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if let Some(app) = APP.get() {
                let hit = app.lock().ok().and_then(|st| {
                    st.zones
                        .iter()
                        .rev()
                        .find(|z| pt_in_rect(&z.rect, x, y))
                        .map(|z| z.action.clone())
                });
                if let Some(act) = hit {
                    handle_action(hwnd, app, act);
                }
            }
            0
        }
        WM_APP_REFRESH => {
            InvalidateRect(hwnd, ptr::null(), 0);
            0
        }
        WM_PAINT => {
            if let Some(app) = APP.get() {
                paint_ui(hwnd, app);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_RADAR);
            KillTimer(hwnd, TIMER_DISCOVER);
            if let Some(app) = APP.get() {
                if let Ok(mut st) = app.lock() {
                    if let Some(ws) = st.web_share.take() {
                        ws.stop();
                    }
                }
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let alias = default_alias();
    let identity = Arc::new(load_or_create_identity(&alias)?);
    let download_dir = default_download_dir().join("Received");
    let (phone_config, pin) = phone::setup()?;
    let (phone_listener, phone_port) = phone::bind_listener()?;
    let (qr_uri_app, qr_w, qr_h, qr_bgra) = match build_app_qr(&identity, &pin, phone_port) {
        Ok(v) => v,
        Err(_) => (
            format!("rustlink://pair/127.0.0.1:{phone_port}/00000000000000000000000000000000"),
            0,
            0,
            Vec::new(),
        ),
    };
    let local_id = identity.local_device_id();
    let mut diagnostics = DiagnosticBuffer::new(128);
    diagnostics.record(now_unix_ms(), LogLevel::Info, "core", None, "started");

    let shared = Arc::new(Mutex::new(SharedApp {
        rt,
        identity,
        download_dir,
        selected_queue: Vec::new(),
        selected_files: Vec::new(),
        approved_batches: Arc::new(ApprovedBatches::new()),
        active_cancel: None,
        batch_active: false,
        queue_scroll: 0,
        last_failed_batch: None,
        last_completed_folder: None,
        conflict_policy: ConflictPolicy::KeepBoth,
        auto_accept_paired: false,
        dark_mode: true,
        show_settings: false,
        active_tab: NavTab::Home,
        status_line: "Ready — drop files or folders, pick a device, or scan with your phone."
            .to_owned(),
        pin,
        phone_port,
        pc_port: DEFAULT_TRANSFER_PORT,
        qr_uri_app,
        qr_w,
        qr_h,
        qr_bgra,
        web_share: None,
        progress_done: 0,
        progress_total: 0,
        progress_label: String::new(),
        peers: Vec::new(),
        diagnostics,
        clipboard_engine: ClipboardSyncEngine::new(local_id, ClipboardConfig::default()),
        trust: TrustStore::new(),
        stripes: Arc::new(StripeCoordinator::new()),
        hwnd: 0,
        radar_phase: 0,
        hover_idx: None,
        zones: Vec::new(),
        scanning: false,
    }));
    let _ = APP.set(shared.clone());

    let class_name = wide("RustLinkQuickShareWnd");
    let title = wide("RustLink");

    // SAFETY: Standard Win32 window creation, drag-and-drop registration, timers, and message loop.
    unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW & !(0x0004_0000 | 0x0001_0000),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIN_W,
            WIN_H,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".into());
        }
        DragAcceptFiles(hwnd, 1);

        if let Ok(mut st) = shared.lock() {
            st.hwnd = hwnd as usize;
        }
        rustlink_platform_windows::native::register_clipboard_window(hwnd as usize);
        phone::start(shared.clone(), phone_config, phone_listener, phone_port);
        spawn_server(shared.clone());
        spawn_scan(shared.clone());

        SetTimer(hwnd, TIMER_RADAR, 70, None);
        SetTimer(hwnd, TIMER_DISCOVER, 6000, None);

        ShowWindow(hwnd, SW_SHOW);
        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_app(dl_dir: PathBuf, auto_accept: bool) -> Result<Arc<Mutex<SharedApp>>, String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let identity = Arc::new(DeviceIdentity::generate("WinTest").map_err(|e| e.to_string())?);
        let local_id = identity.local_device_id();
        Ok(Arc::new(Mutex::new(SharedApp {
            rt,
            identity,
            download_dir: dl_dir,
            selected_queue: Vec::new(),
            selected_files: Vec::new(),
            approved_batches: Arc::new(ApprovedBatches::new()),
            active_cancel: None,
            batch_active: false,
            queue_scroll: 0,
            last_failed_batch: None,
            last_completed_folder: None,
            conflict_policy: ConflictPolicy::KeepBoth,
            auto_accept_paired: auto_accept,
            dark_mode: true,
            show_settings: false,
            active_tab: NavTab::Home,
            status_line: String::new(),
            pin: "00000000000000000000".to_owned(),
            phone_port: phone::DEFAULT_PHONE_PORT,
            pc_port: DEFAULT_TRANSFER_PORT,
            qr_uri_app: format!(
                "rustlink://pair/127.0.0.1:{}/test",
                phone::DEFAULT_PHONE_PORT
            ),
            qr_w: 0,
            qr_h: 0,
            qr_bgra: Vec::new(),
            web_share: None,
            progress_done: 0,
            progress_total: 0,
            progress_label: String::new(),
            peers: Vec::new(),
            diagnostics: DiagnosticBuffer::new(32),
            clipboard_engine: ClipboardSyncEngine::new(local_id, ClipboardConfig::default()),
            trust: TrustStore::new(),
            stripes: Arc::new(StripeCoordinator::new()),
            hwnd: 0,
            radar_phase: 0,
            hover_idx: None,
            zones: Vec::new(),
            scanning: false,
        })))
    }

    #[test]
    fn default_caps_includes_batch_and_safe_defaults() -> Result<(), String> {
        assert!(default_caps().contains(CapabilityFlags::BATCH));
        let root =
            std::env::temp_dir().join(format!("rustlink-win-defaults-{}", std::process::id()));
        let app = make_test_app(root.clone(), false)?;
        let st = app.lock().map_err(|_| "lock poisoned".to_owned())?;
        assert!(!st.auto_accept_paired);
        assert!(st.web_share.is_none());
        assert_eq!(st.conflict_policy, ConflictPolicy::KeepBoth);
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn add_selected_paths_collects_folders_dedups_and_mirrors_files() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("rustlink-win-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = root.join("Album");
        let sub = folder.join("Trip");
        std::fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
        let f1 = root.join("top.txt");
        let f2 = folder.join("a.txt");
        let f3 = sub.join("b.txt");
        std::fs::write(&f1, b"top").map_err(|e| e.to_string())?;
        std::fs::write(&f2, b"aaa").map_err(|e| e.to_string())?;
        std::fs::write(&f3, b"bbb").map_err(|e| e.to_string())?;

        let app = make_test_app(root.join("recv"), false)?;
        add_selected_paths(&app, vec![f1.clone(), folder.clone(), f1.clone()]);
        {
            let mut st = app.lock().map_err(|_| "lock poisoned".to_owned())?;
            assert_eq!(st.selected_queue.len(), 3);
            assert_eq!(st.selected_files.len(), 3);
            assert_eq!(
                st.selected_queue[0].relative_path.as_unix_string(),
                "top.txt"
            );
            assert_eq!(
                st.selected_queue[1].relative_path.as_unix_string(),
                "Album/Trip/b.txt"
            );
            assert_eq!(
                st.selected_queue[2].relative_path.as_unix_string(),
                "Album/a.txt"
            );
            st.selected_queue.remove(1);
            sync_selected_files_from_queue(&mut st);
            assert_eq!(st.selected_files.len(), 2);
            assert!(!st.selected_files.contains(&f3));
        }

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn handle_incoming_receives_batch_and_sets_completed_folder() -> Result<(), String> {
        let root =
            std::env::temp_dir().join(format!("rustlink-win-batch-rx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("src").join("Folder");
        let dl_dir = root.join("recv");
        std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
        std::fs::write(src.join("one.txt"), b"first-payload").map_err(|e| e.to_string())?;
        std::fs::write(src.join("two.txt"), b"second-payload").map_err(|e| e.to_string())?;
        let items = collect_batch_items(&[src]).map_err(|e| e.to_string())?;

        let app = make_test_app(dl_dir.clone(), true)?;
        let cli_id = DeviceIdentity::generate("Sender").map_err(|e| e.to_string())?;
        let cli_peer_id = cli_id.local_device_id();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;

        rt.block_on(async {
            let (mut cli_stream, srv_stream) = tokio::io::duplex(256 * 1024);

            let app_srv = app.clone();
            let srv_task = tokio::spawn(async move {
                handle_incoming(srv_stream, cli_peer_id, "TEST", app_srv).await;
            });

            let hello = HelloMsg {
                device_id: cli_peer_id,
                alias: "Sender".to_owned(),
                kind: DeviceKind::Cli,
                capabilities: default_caps(),
                listen_port: DEFAULT_TRANSFER_PORT,
            };
            let hb = hello.encode().map_err(|e| e.to_string())?;
            let hf = Frame::new(FrameType::Hello, FrameFlags::default(), 0, hb)
                .map_err(|e| e.to_string())?;
            write_frame(&mut cli_stream, &hf)
                .await
                .map_err(|e| e.to_string())?;
            let peer_hello_f = read_frame(&mut cli_stream)
                .await
                .map_err(|e| e.to_string())?;
            let peer_hello = HelloMsg::decode(&peer_hello_f.payload).map_err(|e| e.to_string())?;
            assert!(peer_hello.capabilities.contains(CapabilityFlags::BATCH));

            let batch_id = TransferId::from_bytes([9u8; 16]);
            let out = send_batch_stream(
                &mut cli_stream,
                batch_id,
                &items,
                peer_hello.capabilities,
                None,
                true,
                None,
                |_| {},
            )
            .await
            .map_err(|e| e.to_string())?;
            assert_eq!(out.completed_items, 2);
            assert!(out.error.is_none());

            srv_task.await.map_err(|e| e.to_string())
        })?;

        assert_eq!(
            std::fs::read(dl_dir.join("Folder").join("one.txt")).map_err(|e| e.to_string())?,
            b"first-payload"
        );
        assert_eq!(
            std::fs::read(dl_dir.join("Folder").join("two.txt")).map_err(|e| e.to_string())?,
            b"second-payload"
        );
        {
            let st = app.lock().map_err(|_| "lock poisoned".to_owned())?;
            assert_eq!(st.last_completed_folder, Some(dl_dir));
        }

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
