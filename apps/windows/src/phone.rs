use super::*;
use ring::digest::{digest, Context, SHA256};
use rustlink_core::{resolve_conflict, ConflictDecision, ErrorCode, RustLinkError, RustLinkResult};
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::thread;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const BLOCK_RLP2: usize = 128 * 1024;
const BLOCK_RLP3: usize = 1024 * 1024;
const TEXT: usize = 1024 * 1024;
const MAX_BATCH_ITEMS: usize = 10_000;
const MAX_REL_PATH_BYTES: usize = 4096;

// Win32 flags keeping approval dialogs strictly in front of RustLink and other windows.
const MB_SETFOREGROUND: u32 = 0x0001_0000;
const MB_TOPMOST: u32 = 0x0004_0000;

pub(super) fn setup() -> Result<(Arc<rustls::ServerConfig>, String)> {
    let cert = rcgen::generate_simple_self_signed(vec!["rustlink.local".to_string()])?;
    let der = cert.cert.der().clone();
    let pin = hex(&digest(&SHA256, der.as_ref()).as_ref()[..10]);
    let provider = rustlink_security::fast_tls_provider();
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(
            vec![der],
            rustls::pki_types::PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()).into(),
        )?;
    Ok((Arc::new(config), pin))
}

pub(super) fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lists real LAN IPv4 endpoints prioritized with Wi-Fi and Hotspot FIRST (virtual adapters filtered).
pub(super) fn lan_ipv4_list(port: u16) -> Vec<String> {
    detect_local_endpoints(port)
        .into_iter()
        .filter(|e| e.addr.is_ipv4())
        .map(|e| e.addr.ip().to_string())
        .take(5)
        .collect()
}

/// Default Android RLP2 TLS 1.3 port (below 49152 to avoid Hyper-V/WSL2 exclusions).
pub(super) const DEFAULT_PHONE_PORT: u16 = 45319;

pub(super) fn bind_listener() -> Result<(TcpListener, u16)> {
    let mut last_err = None;
    for port in [DEFAULT_PHONE_PORT, 45329, 45339, 0] {
        match TcpListener::bind(("0.0.0.0", port)) {
            Ok(listener) => {
                let actual = listener.local_addr()?.port();
                return Ok((listener, actual));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err
        .map(Into::into)
        .unwrap_or_else(|| "Unable to bind Android TCP listener".into()))
}

pub(super) fn link(
    id: &DeviceIdentity,
    pin: &str,
    phone_port: u16,
) -> std::result::Result<String, String> {
    let ips = lan_ipv4_list(phone_port)
        .into_iter()
        .map(|ip| {
            if phone_port == DEFAULT_PHONE_PORT {
                ip
            } else {
                format!("{ip}:{phone_port}")
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    if ips.is_empty() {
        return Err(
            "No Wi-Fi/LAN adapter found. Connect to Wi-Fi or turn on a mobile hotspot.".into(),
        );
    }
    let token = hex(&id.random_bytes::<6>().map_err(|e| e.to_string())?);
    Ok(format!("rustlink://pair/{ips}/{pin}{token}"))
}

pub(super) fn confirm_owned(owner_raw: usize, message: &str) -> bool {
    // SAFETY: Both UTF-16 strings live through the synchronous foreground dialog.
    unsafe {
        MessageBoxW(
            owner_raw as HWND,
            wide(message).as_ptr(),
            wide("RustLink | Confirm transfer").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
        ) == IDYES
    }
}

pub(super) fn start(
    app: Arc<Mutex<SharedApp>>,
    cfg: Arc<rustls::ServerConfig>,
    listener: TcpListener,
    port: u16,
) {
    let (alias, local_id) = app
        .lock()
        .ok()
        .map(|s| (s.identity.alias().to_owned(), s.identity.local_device_id()))
        .unwrap_or_else(|| ("Windows PC".to_owned(), DeviceId::from_bytes([0u8; 32])));
    let udp_app = app.clone();
    // Single unified UDP discovery listener on 45318:
    // - Replies to Android `RLD1?` probes with ONLY alias + public IP/port (zero secrets/PIN).
    // - Parses RustLink PC JSON `WireBeacon` packets directly into SharedApp.peers (no port conflict).
    thread::spawn(move || {
        let Ok(udp) = std::net::UdpSocket::bind(("0.0.0.0", DEFAULT_DISCOVERY_PORT)) else {
            append_log(
                &udp_app,
                LogLevel::Warn,
                "discovery",
                &format!("UDP :{DEFAULT_DISCOVERY_PORT} already in use; relying on mDNS/QR"),
            );
            return;
        };
        let _ = udp.join_multicast_v4(
            &rustlink_discovery::DISCOVERY_MULTICAST_V4,
            &Ipv4Addr::UNSPECIFIED,
        );
        let mut buf = [0u8; 1024];
        loop {
            if let Ok((len, src)) = udp.recv_from(&mut buf) {
                if &buf[..len] == b"RLD1?" {
                    let ip = lan_ipv4_list(port).into_iter().next().unwrap_or_default();
                    let safe_alias = alias.replace(['"', '\\', '\r', '\n'], "");
                    let reply = format!(
                        "{{\"v\":1,\"name\":\"{safe_alias}\",\"ip\":\"{ip}\",\"port\":{port},\"kind\":\"windows\"}}"
                    );
                    let _ = udp.send_to(reply.as_bytes(), src);
                } else if let Some(beacon) =
                    rustlink_discovery::parse_udp_beacon(&buf[..len], src.ip(), local_id)
                {
                    let peer = DiscoveredPeer {
                        alias: beacon.alias,
                        addr: beacon.endpoint.addr,
                        kind: beacon.kind,
                        last_seen_ms: now_unix_ms(),
                    };
                    upsert_peers(&udp_app, vec![peer]);
                }
            }
        }
    });
    append_log(
        &app,
        LogLevel::Info,
        "Android",
        &format!("Phone TLS 1.3 server listening on TCP :{port}"),
    );
    thread::spawn(move || {
        let limit = Arc::new(());
        for socket in listener.incoming().flatten() {
            if Arc::strong_count(&limit) > 4 {
                continue;
            }
            let guard = limit.clone();
            let app = app.clone();
            let cfg = cfg.clone();
            thread::spawn(move || {
                let _guard = guard;
                match serve(socket, cfg, &app) {
                    Ok(msg) => append_log(&app, LogLevel::Info, "Android", &msg),
                    Err(e) => append_log(&app, LogLevel::Warn, "Android", &e.to_string()),
                }
            });
        }
    });
}

fn number(r: &mut impl Read) -> io::Result<usize> {
    let mut bytes = [0; 4];
    r.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes) as usize)
}

fn read_u32_be(r: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    r.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn read_u64_be(r: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    r.read_exact(&mut bytes)?;
    Ok(u64::from_be_bytes(bytes))
}

fn field(r: &mut impl Read, max: usize) -> Result<String> {
    let n = number(r)?;
    if n == 0 || n > max {
        return Err("Invalid field length".into());
    }
    let mut bytes = vec![0; n];
    r.read_exact(&mut bytes)?;
    let s = String::from_utf8(bytes)?;
    if s.contains('\0') {
        return Err("Invalid text".into());
    }
    Ok(s)
}

fn put(w: &mut impl Write, s: &str) -> Result<()> {
    w.write_all(&u32::try_from(s.len())?.to_be_bytes())?;
    w.write_all(s.as_bytes())?;
    Ok(())
}

/// Strictly validates a wire filename for `phone::valid` (used by unit tests & outgoing names).
pub(super) fn valid(name: &str) -> Result<()> {
    let path = SafeRelativePath::parse(name)?;
    if path.file_name() != Some(name) || name.contains(['\u{202e}', '\u{202d}']) {
        return Err("Invalid filename".into());
    }
    Ok(())
}

fn is_bidi_char(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Safely normalizes an untrusted single filename from Android/browser (replaces Windows-invalid
/// chars with `_`, trims trailing dots/spaces, prefixes reserved DOS names) while strictly
/// rejecting path traversal (`..`, `/`, `\`).
pub(super) fn sanitize_incoming_name(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err("Invalid filename".into());
    }
    let mut clean: String = trimmed
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{202e}' | '\u{202d}'))
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while clean.ends_with(' ') || clean.ends_with('.') {
        clean.pop();
    }
    if clean.is_empty() || clean == "." || clean == ".." {
        clean = "received_file.bin".to_owned();
    }
    if rustlink_core::is_windows_reserved_name(&clean) {
        clean = format!("_{clean}");
    }
    if clean.len() > 240 {
        // Keep extension when truncating long filenames.
        if let Some(dot) = clean.rfind('.') {
            let ext = clean[dot..].to_owned();
            if ext.len() < 16 {
                let mut end = 240usize.saturating_sub(ext.len());
                while !clean.is_char_boundary(end) {
                    end = end.saturating_sub(1);
                }
                clean = format!("{}{ext}", &clean[..end]);
            } else {
                let mut end = 240;
                while !clean.is_char_boundary(end) {
                    end = end.saturating_sub(1);
                }
                clean.truncate(end);
            }
        }
    }
    valid(&clean)?;
    Ok(clean)
}

/// Strictly validates and normalizes an untrusted nested relative path (rejecting traversal,
/// absolute/UNC paths, drive prefixes, backslashes, control/bidi characters, and empty segments)
/// while safely normalizing OS-hostile filename characters per segment.
pub(crate) fn sanitize_incoming_relative_path(raw: &str) -> RustLinkResult<SafeRelativePath> {
    if raw.is_empty() || raw.len() > MAX_REL_PATH_BYTES {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "relative path is empty or exceeds maximum length",
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.contains('\\') {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "absolute, UNC, or backslash path rejected",
        ));
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "Windows drive prefix rejected",
        ));
    }
    if raw
        .chars()
        .any(|c| c == '\0' || c.is_control() || is_bidi_char(c))
    {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "control or bidi character rejected in relative path",
        ));
    }
    let raw_segs: Vec<&str> = raw.split('/').collect();
    if raw_segs.is_empty() || raw_segs.len() > 32 {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "invalid relative path segment count",
        ));
    }
    let mut clean_segs = Vec::with_capacity(raw_segs.len());
    for seg in raw_segs {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(RustLinkError::new(
                ErrorCode::InvalidPath,
                "empty or traversal path segment rejected",
            ));
        }
        let clean = sanitize_incoming_name(seg).map_err(|_| {
            RustLinkError::new(ErrorCode::InvalidPath, "path segment failed sanitization")
        })?;
        clean_segs.push(clean);
    }
    let joined = clean_segs.join("/");
    if joined.len() > MAX_REL_PATH_BYTES {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "sanitized relative path exceeds maximum length",
        ));
    }
    SafeRelativePath::parse(&joined)
}

fn ensure_not_symlink(path: &Path) -> RustLinkResult<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(RustLinkError::new(
                    ErrorCode::SymlinkRejected,
                    "destination contains a symbolic link or reparse point",
                ));
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Ensures `root` and every parent directory segment of `rel` exist and contain no symlinks or
/// reparse points, returning the jailed parent directory path.
pub(crate) fn ensure_safe_parent_dir(
    root: &Path,
    rel: &SafeRelativePath,
) -> RustLinkResult<PathBuf> {
    match std::fs::symlink_metadata(root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(RustLinkError::new(
                    ErrorCode::SymlinkRejected,
                    "destination root is a symbolic link or reparse point",
                ));
            }
            if !meta.is_dir() {
                return Err(RustLinkError::new(
                    ErrorCode::InvalidPath,
                    "destination root is not a directory",
                ));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::fs::create_dir_all(root)?;
        }
        Err(e) => return Err(e.into()),
    }
    let mut cursor = root.to_path_buf();
    let segs = rel.segments();
    let parent_count = segs.len().saturating_sub(1);
    for seg in &segs[..parent_count] {
        cursor.push(seg);
        match std::fs::symlink_metadata(&cursor) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(RustLinkError::new(
                        ErrorCode::SymlinkRejected,
                        "destination contains a symbolic link or reparse point",
                    ));
                }
                if !meta.is_dir() {
                    return Err(RustLinkError::new(
                        ErrorCode::InvalidPath,
                        "parent path segment exists as a non-directory file",
                    ));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                std::fs::create_dir(&cursor)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    if let Some(leaf) = rel.file_name() {
        ensure_not_symlink(&cursor.join(leaf))?;
    }
    Ok(cursor)
}

fn receive(
    r: &mut impl Read,
    out: &mut impl Write,
    max_block: usize,
    mut on_bytes: impl FnMut(u64),
) -> Result<u64> {
    let mut hash = Context::new(&SHA256);
    let mut buf = vec![0; max_block];
    let mut total = 0u64;
    loop {
        let n = number(r)?;
        if n == 0 {
            break;
        }
        if n > max_block {
            return Err("Oversized block".into());
        }
        r.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])?;
        total = total.checked_add(n as u64).ok_or("Size overflow")?;
        on_bytes(total);
    }
    let mut expected = [0; 32];
    r.read_exact(&mut expected)?;
    if hash.finish().as_ref() != expected {
        return Err("File checksum mismatch".into());
    }
    out.flush()?;
    Ok(total)
}

fn send(input: &mut impl Read, w: &mut impl Write, block_size: usize) -> Result<u64> {
    let mut hash = Context::new(&SHA256);
    // Single contiguous `[4-byte len | payload]` buffer eliminates double syscall per block.
    let cap = 4usize
        .checked_add(block_size)
        .ok_or("Block size overflow")?;
    let mut wire = vec![0; cap];
    let mut total = 0u64;
    loop {
        let n = input.read(&mut wire[4..])?;
        let n_u32 = u32::try_from(n)?;
        wire[..4].copy_from_slice(&n_u32.to_be_bytes());
        if n == 0 {
            w.write_all(&wire[..4])?;
            break;
        }
        let end = 4usize.checked_add(n).ok_or("Block len overflow")?;
        hash.update(&wire[4..end]);
        w.write_all(&wire[..end])?;
        total = total.checked_add(u64::from(n_u32)).ok_or("Size overflow")?;
    }
    w.write_all(hash.finish().as_ref())?;
    w.flush()?;
    Ok(total)
}

// Same-directory publication without replacing a competing download.
fn move_new(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(src: *const u16, dst: *const u16) -> i32;
    }
    let wide_path = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let (a, b) = (wide_path(src), wide_path(dst));
    // SAFETY: Both paths are NUL-terminated and valid for the call.
    if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Atomically publishes `temp` inside `dir` as `name` or `stem (n).ext`, never overwriting.
pub(super) fn publish(temp: &Path, dir: &Path, name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Missing file name")?;
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 0..10000 {
        let dest = if i == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({i}){ext}"))
        };
        match move_new(temp, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err("Too many duplicate filenames".into())
}

/// Atomically publishes `temp` under `root` at nested `rel` path after checking every segment
/// for symlinks/reparse points and applying `policy` (never silently overwriting).
pub(crate) fn publish_at(
    temp: &Path,
    root: &Path,
    rel: &SafeRelativePath,
    policy: ConflictPolicy,
) -> RustLinkResult<PathBuf> {
    let parent = ensure_safe_parent_dir(root, rel)?;
    let orig_name = rel
        .file_name()
        .ok_or_else(|| RustLinkError::new(ErrorCode::InvalidPath, "missing target filename"))?;
    let effective_policy = match policy {
        ConflictPolicy::Skip | ConflictPolicy::Overwrite | ConflictPolicy::KeepBoth => policy,
        _ => ConflictPolicy::KeepBoth,
    };

    if effective_policy == ConflictPolicy::Skip {
        let dest = parent.join(orig_name);
        ensure_not_symlink(&dest)?;
        if dest.exists() {
            let _ = std::fs::remove_file(temp);
            return Ok(dest);
        }
    }

    if effective_policy == ConflictPolicy::Overwrite {
        let dest = parent.join(orig_name);
        ensure_not_symlink(&dest)?;
        if dest.exists() {
            std::fs::remove_file(&dest)?;
        }
        std::fs::rename(temp, &dest)?;
        return Ok(dest);
    }

    let resolved = resolve_conflict(orig_name, ConflictPolicy::KeepBoth, None, |cand| {
        parent.join(cand).exists()
    });
    if let ConflictDecision::Write { file_name, .. } = resolved.decision {
        let candidate = parent.join(&file_name);
        ensure_not_symlink(&candidate)?;
        match move_new(temp, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }

    let (stem, ext) = match orig_name.rfind('.') {
        Some(idx) if idx > 0 => (&orig_name[..idx], &orig_name[idx..]),
        _ => (orig_name, ""),
    };
    for i in 1..=10_000u32 {
        let dest = parent.join(format!("{stem} ({i}){ext}"));
        ensure_not_symlink(&dest)?;
        match move_new(temp, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(RustLinkError::new(
        ErrorCode::DuplicateFilename,
        "too many duplicate filenames at destination",
    ))
}

fn serve(
    socket: TcpStream,
    cfg: Arc<rustls::ServerConfig>,
    app: &Arc<Mutex<SharedApp>>,
) -> Result<String> {
    let (uri, dir, selected_queue, auto_accept, conflict_policy, owner_hwnd) = {
        let st = app.lock().map_err(|_| "State unavailable")?;
        (
            st.qr_uri_app.clone(),
            st.download_dir.clone(),
            st.selected_queue.clone(),
            st.auto_accept_paired,
            st.conflict_policy,
            st.hwnd,
        )
    };
    let app_prog = app.clone();
    let res = exchange(
        socket,
        cfg,
        &uri,
        dir.clone(),
        &selected_queue,
        conflict_policy,
        |question| {
            let live = app.lock().is_ok_and(|st| st.qr_uri_app == uri);
            if !live {
                return false;
            }
            if auto_accept {
                return true;
            }
            confirm_owned(owner_hwnd, question) && app.lock().is_ok_and(|st| st.qr_uri_app == uri)
        },
        WindowsClipboard,
        |done, total, label| {
            set_progress(&app_prog, done, total, label);
        },
    );
    if res.is_ok() {
        if let Ok(mut st) = app.lock() {
            st.progress_done = 0;
            st.progress_total = 0;
            st.progress_label.clear();
            st.last_completed_folder = Some(dir);
        }
    } else {
        set_progress(app, 0, 0, "");
    }
    res
}

#[allow(clippy::too_many_arguments)]
fn exchange(
    socket: TcpStream,
    cfg: Arc<rustls::ServerConfig>,
    uri: &str,
    dir: PathBuf,
    selected_queue: &[BatchSourceItem],
    conflict_policy: ConflictPolicy,
    approve: impl FnOnce(&str) -> bool,
    clipboard: impl ClipboardProvider,
    mut on_progress: impl FnMut(u64, u64, &str),
) -> Result<String> {
    rustlink_transport::tune_std_tcp_stream(&socket);
    let peer = socket.peer_addr()?.ip();
    socket.set_read_timeout(Some(Duration::from_secs(20)))?;
    socket.set_write_timeout(Some(Duration::from_secs(60)))?;
    let mut tls = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg)?, socket);
    let mut header = [0; 17];
    tls.read_exact(&mut header)?;
    let max_block = match &header[..4] {
        b"RLP3" => BLOCK_RLP3,
        b"RLP2" => BLOCK_RLP2,
        _ => {
            tls.write_all(&[2])?;
            tls.flush()?;
            return Err("Pair again with the current QR".into());
        }
    };
    if !uri.as_bytes().ends_with(&header[4..16]) {
        tls.write_all(&[2])?;
        tls.flush()?;
        return Err("Pair again with the current QR".into());
    }
    tls.sock.set_read_timeout(Some(Duration::from_secs(120)))?;
    let op = header[16];
    // A probe verifies the live pairing code without requesting any user data.
    if op == 0 {
        tls.write_all(&[1])?;
        tls.flush()?;
        return Ok(format!("Phone connected from {peer}"));
    }

    if (op == 11 || op == 13) && max_block != BLOCK_RLP3 {
        let _ = tls.write_all(&[0]);
        let _ = tls.flush();
        return Err("Batch transfer requires RLP3".into());
    }

    if op == 11 {
        return handle_batch_upload(
            &mut tls,
            peer,
            &dir,
            max_block,
            conflict_policy,
            approve,
            &mut on_progress,
        );
    }
    if op == 13 {
        return handle_batch_download(
            &mut tls,
            peer,
            selected_queue,
            max_block,
            approve,
            &mut on_progress,
        );
    }

    let selected = selected_queue.first().map(|i| i.disk_path.clone());
    let mut name = String::new();
    let question = match op {
        1 => {
            let raw_name = field(&mut tls, 255)?;
            name = sanitize_incoming_name(&raw_name)?;
            format!("Save {name} to {}?", dir.display())
        }
        2 => "Replace your Windows clipboard with text from this phone?".to_string(),
        3 => format!(
            "Send {} to this phone?",
            selected
                .as_ref()
                .ok_or("Choose a file on Windows first")?
                .display()
        ),
        4 => "Share the current Windows clipboard text with this phone?".to_string(),
        _ => return Err("Unknown request".into()),
    };
    if !approve(&format!("Android request from {peer}\n\n{question}")) {
        tls.write_all(&[0])?;
        tls.flush()?;
        return Err("Request declined".into());
    }
    tls.write_all(&[1])?;
    tls.flush()?;
    let msg = match op {
        1 => {
            std::fs::create_dir_all(&dir)?;
            let temp = dir.join(format!(
                ".rustlink-{}-{}.part",
                std::process::id(),
                socket_id(&tls.sock)?
            ));
            let f = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            let mut bw = BufWriter::with_capacity(max_block, f);
            let result = (|| -> Result<_> {
                let size = receive(
                    &mut tls,
                    &mut bw,
                    max_block,
                    &mut on_bytes_throttled(&mut |bytes| {
                        on_progress(bytes, 0, "Receiving from phone...");
                    }),
                )?;
                let f = bw.into_inner().map_err(|e| e.into_error())?;
                f.sync_all()?;
                drop(f);
                Ok((size, publish(&temp, &dir, &name)?))
            })();
            if result.is_err() {
                let _ = std::fs::remove_file(temp);
            }
            let (size, path) = result?;
            format!("Saved {} ({})", path.display(), format_bytes(size))
        }
        2 => {
            let s = field(&mut tls, TEXT)?;
            clipboard.write_current(&ClipboardPayload::Text(s))?;
            "Clipboard received".into()
        }
        3 => {
            let path = selected.ok_or("Choose a file first")?;
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Invalid name")?;
            valid(fname)?;
            let mut f = BufReader::with_capacity(max_block, File::open(&path)?);
            put(&mut tls, fname)?;
            let _ = send(&mut f, &mut tls, max_block)?;
            format!("Sent {fname}")
        }
        _ => {
            let Some(ClipboardPayload::Text(text)) = clipboard.read_current()? else {
                return Err("Copy text on Windows first".into());
            };
            if text.is_empty() || text.len() > TEXT {
                return Err("Clipboard must be 1 byte to 1 MiB".into());
            }
            put(&mut tls, &text)?;
            "Clipboard sent".into()
        }
    };
    if op <= 2 {
        tls.write_all(&[1])?;
        tls.flush()?;
    } else {
        tls.flush()?;
        let mut ack = [0];
        tls.read_exact(&mut ack)?;
        if ack != [1] {
            return Err("Phone did not confirm receipt".into());
        }
    }
    Ok(msg)
}

fn handle_batch_upload(
    tls: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
    peer: IpAddr,
    dir: &Path,
    max_block: usize,
    conflict_policy: ConflictPolicy,
    approve: impl FnOnce(&str) -> bool,
    on_progress: &mut impl FnMut(u64, u64, &str),
) -> Result<String> {
    let count = usize::try_from(read_u32_be(tls)?)?;
    let declared_total = read_u64_be(tls)?;
    if count == 0 || count > MAX_BATCH_ITEMS {
        let _ = tls.write_all(&[0]);
        let _ = tls.flush();
        return Err("Invalid batch item count".into());
    }
    let mut items = Vec::with_capacity(count);
    let mut sum_bytes = 0u64;
    for _ in 0..count {
        let raw_rel = match field(tls, MAX_REL_PATH_BYTES) {
            Ok(r) => r,
            Err(e) => {
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err(e);
            }
        };
        let item_size = read_u64_be(tls)?;
        let rel = match sanitize_incoming_relative_path(&raw_rel) {
            Ok(r) => r,
            Err(e) => {
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err(e.into());
            }
        };
        sum_bytes = match sum_bytes.checked_add(item_size) {
            Some(s) => s,
            None => {
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err("Batch size overflow".into());
            }
        };
        items.push((rel, item_size));
    }
    if sum_bytes != declared_total {
        let _ = tls.write_all(&[0]);
        let _ = tls.flush();
        return Err("Batch declared total mismatch".into());
    }
    let first_rel = items
        .first()
        .map(|(r, _)| r.as_unix_string())
        .unwrap_or_default();
    let question = format!(
        "Save {count} item(s) ({}) to {}?\n\nFirst: {first_rel}",
        format_bytes(declared_total),
        dir.display()
    );
    if !approve(&format!("Android request from {peer}\n\n{question}")) {
        tls.write_all(&[0])?;
        tls.flush()?;
        return Err("Request declined".into());
    }
    tls.write_all(&[1])?;
    tls.flush()?;

    let sock_id = socket_id(&tls.sock)?;
    let pid = std::process::id();
    let mut batch_done = 0u64;
    for (idx, (rel, item_size)) in items.iter().enumerate() {
        let parent_dir = match ensure_safe_parent_dir(dir, rel) {
            Ok(p) => p,
            Err(e) => {
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err(e.into());
            }
        };
        let temp = parent_dir.join(format!(".rustlink-{pid}-{sock_id}-{idx}.part"));
        let res = (|| -> Result<u64> {
            let f = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            let mut bw = BufWriter::with_capacity(max_block, f);
            let rel_label = rel.as_unix_string();
            let item_num = idx.saturating_add(1);
            let got = receive(
                tls,
                &mut bw,
                max_block,
                &mut on_bytes_throttled(&mut |item_bytes| {
                    let cum = batch_done.saturating_add(item_bytes);
                    on_progress(
                        cum,
                        declared_total,
                        &format!("Receiving {item_num}/{count}: {rel_label}"),
                    );
                }),
            )?;
            if got != *item_size {
                return Err("Received item size mismatch".into());
            }
            let f = bw.into_inner().map_err(|e| e.into_error())?;
            f.sync_all()?;
            drop(f);
            publish_at(&temp, dir, rel, conflict_policy)?;
            Ok(got)
        })();
        match res {
            Ok(got) => {
                batch_done = batch_done.saturating_add(got);
                tls.write_all(&[1])?;
                tls.flush()?;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&temp);
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err(e);
            }
        }
    }
    tls.write_all(&[1])?;
    tls.flush()?;
    Ok(format!(
        "Saved {count} item(s) ({}) to {}",
        format_bytes(batch_done),
        dir.display()
    ))
}

fn handle_batch_download(
    tls: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
    peer: IpAddr,
    selected_queue: &[BatchSourceItem],
    max_block: usize,
    approve: impl FnOnce(&str) -> bool,
    on_progress: &mut impl FnMut(u64, u64, &str),
) -> Result<String> {
    if selected_queue.is_empty() {
        tls.write_all(&[3])?;
        tls.flush()?;
        return Err("Choose files on Windows first".into());
    }
    if selected_queue.len() > MAX_BATCH_ITEMS {
        let _ = tls.write_all(&[0]);
        let _ = tls.flush();
        return Err("Too many items in batch".into());
    }
    let mut entries = Vec::with_capacity(selected_queue.len());
    let mut total_bytes = 0u64;
    for item in selected_queue {
        let size = match std::fs::metadata(&item.disk_path) {
            Ok(m) => m.len(),
            Err(e) => {
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err(e.into());
            }
        };
        total_bytes = match total_bytes.checked_add(size) {
            Some(s) => s,
            None => {
                let _ = tls.write_all(&[0]);
                let _ = tls.flush();
                return Err("Batch size overflow".into());
            }
        };
        entries.push((&item.disk_path, item.relative_path.as_unix_string(), size));
    }
    let count = entries.len();
    let count_u32 = u32::try_from(count)?;
    let first_rel = entries
        .first()
        .map(|(_, r, _)| r.as_str())
        .unwrap_or_default();
    let question = format!(
        "Send {count} item(s) ({}) to this phone?\n\nFirst: {first_rel}",
        format_bytes(total_bytes)
    );
    if !approve(&format!("Android request from {peer}\n\n{question}")) {
        tls.write_all(&[0])?;
        tls.flush()?;
        return Err("Request declined".into());
    }
    tls.write_all(&[1])?;
    tls.write_all(&count_u32.to_be_bytes())?;
    tls.write_all(&total_bytes.to_be_bytes())?;

    let mut sent_total = 0u64;
    for (idx, (disk_path, rel_str, expected_size)) in entries.into_iter().enumerate() {
        let item_num = idx.saturating_add(1);
        on_progress(
            sent_total,
            total_bytes,
            &format!("Sending {item_num}/{count}: {rel_str}"),
        );
        put(tls, &rel_str)?;
        tls.write_all(&expected_size.to_be_bytes())?;
        let mut f = BufReader::with_capacity(max_block, File::open(disk_path)?);
        let sent = send(&mut f, tls, max_block)?;
        if sent != expected_size {
            return Err("Source file size changed during batch send".into());
        }
        let mut ack = [0];
        tls.read_exact(&mut ack)?;
        if ack != [1] {
            return Err("Phone did not confirm item receipt".into());
        }
        sent_total = sent_total.saturating_add(sent);
    }
    let mut final_ack = [0];
    tls.read_exact(&mut final_ack)?;
    if final_ack != [1] {
        return Err("Phone did not confirm batch receipt".into());
    }
    Ok(format!(
        "Sent {count} item(s) ({})",
        format_bytes(sent_total)
    ))
}

fn on_bytes_throttled<'a>(cb: &'a mut impl FnMut(u64)) -> impl FnMut(u64) + 'a {
    let mut last = std::time::Instant::now();
    move |bytes| {
        if last.elapsed() >= Duration::from_millis(200) {
            last = std::time::Instant::now();
            cb(bytes);
        }
    }
}

fn socket_id(s: &TcpStream) -> io::Result<u16> {
    Ok(s.peer_addr()?.port())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustlink_core::RustLinkResult;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Mock;
    impl ClipboardProvider for Mock {
        fn supports_background_read(&self) -> bool {
            false
        }
        fn read_current(&self) -> RustLinkResult<Option<ClipboardPayload>> {
            Ok(Some(ClipboardPayload::Text("RustLink ✓ नमस्ते".into())))
        }
        fn write_current(&self, p: &ClipboardPayload) -> RustLinkResult<()> {
            assert!(matches!(p, ClipboardPayload::Text(s) if s == "RustLink ✓ नमस्ते"));
            Ok(())
        }
    }

    #[test]
    fn framing_and_filename_sanitization() -> Result<()> {
        for block in [BLOCK_RLP2, BLOCK_RLP3] {
            for len in [0, 1, block, block.saturating_add(1)] {
                let data = vec![7; len];
                let mut wire = Vec::new();
                send(&mut data.as_slice(), &mut wire, block)?;
                let mut out = Vec::new();
                receive(&mut wire.as_slice(), &mut out, block, |_| {})?;
                assert_eq!(data, out);
                wire.pop();
                assert!(receive(&mut wire.as_slice(), &mut io::sink(), block, |_| {}).is_err());
                wire.push(0);
                wire[4] ^= 1;
                assert!(receive(&mut wire.as_slice(), &mut io::sink(), block, |_| {}).is_err());
            }
        }
        for name in ["../bad", "dir/file", "NUL", "C:\\data", "a\u{202e}exe"] {
            assert!(valid(name).is_err());
        }
        assert_eq!(sanitize_incoming_name("photo:1?.jpg")?, "photo_1_.jpg");
        assert_eq!(sanitize_incoming_name("CON.txt")?, "_CON.txt");
        assert_eq!(sanitize_incoming_name("trailing. ")?, "trailing");
        assert!(sanitize_incoming_name("../evil").is_err());
        Ok(())
    }

    #[test]
    fn relative_path_sanitization_and_keep_both_publish_at() -> Result<()> {
        for bad in [
            "",
            "../evil.txt",
            "a/../../b",
            "/etc/passwd",
            "\\Windows\\cmd.exe",
            "C:\\Users\\a.txt",
            "C:rel.txt",
            "dir//file.txt",
            "dir/./file.txt",
            "a\u{202e}exe",
            "dir/nul\0.txt",
        ] {
            assert!(sanitize_incoming_relative_path(bad).is_err(), "{bad:?}");
        }
        let nested = sanitize_incoming_relative_path("Batch/sub/photo:1?.jpg")?;
        assert_eq!(nested.as_unix_string(), "Batch/sub/photo_1_.jpg");

        let root = std::env::temp_dir().join(format!("rustlink-phone-pub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;

        let rel = sanitize_incoming_relative_path("Folder/note.txt")?;
        let t1 = root.join("t1.part");
        std::fs::write(&t1, b"first")?;
        let p1 = publish_at(&t1, &root, &rel, ConflictPolicy::KeepBoth)?;
        assert_eq!(p1, root.join("Folder").join("note.txt"));

        let t2 = root.join("t2.part");
        std::fs::write(&t2, b"second")?;
        let p2 = publish_at(&t2, &root, &rel, ConflictPolicy::KeepBoth)?;
        assert_eq!(p2, root.join("Folder").join("note (1).txt"));
        assert_eq!(std::fs::read(&p1)?, b"first");
        assert_eq!(std::fs::read(&p2)?, b"second");

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    #[ignore = "requires JDK 17+ on PATH"]
    fn android_interop() -> Result<()> {
        use std::process::Command;
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = base.join(format!("target/interop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        assert!(Command::new("javac")
            .args(["-encoding", "UTF-8", "-d"])
            .arg(&dir)
            .arg(base.join("apps/android/apk-project/src/io/rustlink/app/RustLinkEngine.java"))
            .arg(base.join("tests/PhoneInterop.java"))
            .status()?
            .success());
        let (cfg, pin) = setup()?;
        let code = format!("{pin}123456abcdef");
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let mut child = Command::new("java")
            .arg("-cp")
            .arg(&dir)
            .arg("io.rustlink.app.PhoneInterop")
            .arg(&code)
            .arg(listener.local_addr()?.port().to_string())
            .spawn()?;
        let start = std::time::Instant::now();
        for i in 0..12 {
            let socket = loop {
                if let Ok((sock, _)) = listener.accept() {
                    break sock;
                }
                if child.try_wait()?.is_some() || start.elapsed().as_secs() > 30 {
                    return Err("Java client stopped or timed out".into());
                }
                thread::sleep(Duration::from_millis(20));
            };
            socket.set_nonblocking(false)?;
            let queue = if i == 10 {
                vec![
                    BatchSourceItem {
                        disk_path: dir.join("Batch").join("a.txt"),
                        relative_path: SafeRelativePath::parse("Batch/a.txt")?,
                        size_bytes: 1024,
                    },
                    BatchSourceItem {
                        disk_path: dir.join("Batch").join("sub").join("b.bin"),
                        relative_path: SafeRelativePath::parse("Batch/sub/b.bin")?,
                        size_bytes: 1_200_000,
                    },
                ]
            } else {
                vec![BatchSourceItem {
                    disk_path: dir.join("sample.bin"),
                    relative_path: SafeRelativePath::parse("sample.bin")?,
                    size_bytes: 350_001,
                }]
            };
            let approvals = AtomicUsize::new(0);
            let result = exchange(
                socket,
                cfg.clone(),
                &code,
                dir.clone(),
                &queue,
                ConflictPolicy::KeepBoth,
                |_| {
                    approvals.fetch_add(1, Ordering::SeqCst);
                    true
                },
                Mock,
                |_, _, _| {},
            );
            match i {
                0..=6 => {
                    result?;
                }
                7 | 8 | 11 => {
                    assert!(result.is_err(), "expected failure for interop index {i}");
                }
                9 => {
                    result?;
                    assert_eq!(approvals.load(Ordering::SeqCst), 1);
                    let mut exp_a = vec![0u8; 1024];
                    for (idx, b) in exp_a.iter_mut().enumerate() {
                        *b = u8::try_from((idx.wrapping_mul(13).wrapping_add(5)) & 0xff)?;
                    }
                    let mut exp_b = vec![0u8; 1_200_000];
                    for (idx, b) in exp_b.iter_mut().enumerate() {
                        *b = u8::try_from((idx.wrapping_mul(29).wrapping_add(11)) & 0xff)?;
                    }
                    assert_eq!(std::fs::read(dir.join("Batch").join("a.txt"))?, exp_a);
                    assert_eq!(
                        std::fs::read(dir.join("Batch").join("sub").join("b.bin"))?,
                        exp_b
                    );
                }
                10 => {
                    result?;
                    assert_eq!(approvals.load(Ordering::SeqCst), 1);
                }
                _ => {}
            }
        }
        assert!(child.wait()?.success());
        assert_eq!(
            std::fs::read(dir.join("sample.bin"))?,
            std::fs::read(dir.join("sample (1).bin"))?
        );
        Ok(())
    }
}
