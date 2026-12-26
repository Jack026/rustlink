//! Native Windows implementations via `windows-sys` (no administrator privileges required).
//!
//! Covers:
//! - DPAPI secret storage (`CryptProtectData` / `CryptUnprotectData`) implementing [`KeyStore`]
//! - Native clipboard read/write & sequence-number change detection (`OpenClipboard`, `CF_UNICODETEXT`)
//! - Native file picker (`GetOpenFileNameW`) and folder picker (`SHBrowseForFolderW`)

#![allow(unsafe_code)]

use rustlink_clipboard::{ClipboardPayload, ClipboardProvider};
use rustlink_core::{ErrorCode, RustLinkError, RustLinkResult, SafeRelativePath};
use rustlink_security::KeyStore;
use std::fs;
use std::path::PathBuf;
use std::ptr;
use windows_sys::Win32::Foundation::{GlobalFree, LocalFree, HGLOBAL};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
};

/// Standard Win32 clipboard format identifier for UTF-16LE Unicode text (`CF_UNICODETEXT`).
const CF_UNICODETEXT: u32 = 13;

/// Windows DPAPI-backed secret store scoped to the current user account (no admin required).
#[derive(Debug, Clone)]
pub struct DpapiKeyStore {
    dir: PathBuf,
}

impl DpapiKeyStore {
    /// Opens a DPAPI secret directory (creates it if absent).
    pub fn open(dir: impl Into<PathBuf>) -> RustLinkResult<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    fn slot_path(&self, slot: &str) -> RustLinkResult<PathBuf> {
        let safe = SafeRelativePath::parse(slot)?;
        if safe.segments().len() != 1 {
            return Err(RustLinkError::new(
                ErrorCode::InvalidPath,
                "keystore slot must be a single safe name",
            ));
        }
        Ok(self.dir.join(format!("{safe}.dpapi")))
    }

    fn dpapi_protect(plain: &[u8]) -> RustLinkResult<Vec<u8>> {
        let len_u32 = u32::try_from(plain.len()).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "secret exceeds u32 length")
        })?;
        let input = CRYPT_INTEGER_BLOB {
            cbData: len_u32,
            pbData: plain.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // SAFETY: `input` points to valid `plain` bytes for the duration of the call.
        // On success, Windows allocates `output.pbData` with LocalAlloc, which we copy and free.
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(RustLinkError::new(
                ErrorCode::PermissionDenied,
                "Windows DPAPI CryptProtectData failed",
            ));
        }
        // SAFETY: `output.pbData` holds `output.cbData` readable bytes allocated by DPAPI.
        let encrypted = unsafe {
            let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
            let vec = slice.to_vec();
            let _ = LocalFree(output.pbData.cast());
            vec
        };
        Ok(encrypted)
    }

    fn dpapi_unprotect(cipher: &[u8]) -> RustLinkResult<Vec<u8>> {
        let len_u32 = u32::try_from(cipher.len()).map_err(|_| {
            RustLinkError::new(
                ErrorCode::ArithmeticOverflow,
                "ciphertext exceeds u32 length",
            )
        })?;
        let input = CRYPT_INTEGER_BLOB {
            cbData: len_u32,
            pbData: cipher.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // SAFETY: `input` points to valid `cipher` bytes for the duration of the call.
        // On success, Windows allocates `output.pbData` via LocalAlloc, copied and freed immediately.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(RustLinkError::new(
                ErrorCode::PermissionDenied,
                "Windows DPAPI CryptUnprotectData failed",
            ));
        }
        // SAFETY: `output.pbData` holds `output.cbData` readable bytes allocated by DPAPI.
        let plain = unsafe {
            let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
            let vec = slice.to_vec();
            let _ = LocalFree(output.pbData.cast());
            vec
        };
        Ok(plain)
    }
}

impl KeyStore for DpapiKeyStore {
    fn store_secret(&self, slot: &str, bytes: &[u8]) -> RustLinkResult<()> {
        let path = self.slot_path(slot)?;
        let enc = Self::dpapi_protect(bytes)?;
        fs::write(path, enc)?;
        Ok(())
    }

    fn load_secret(&self, slot: &str) -> RustLinkResult<Option<Vec<u8>>> {
        let path = self.slot_path(slot)?;
        if !path.exists() {
            return Ok(None);
        }
        let enc = fs::read(path)?;
        Ok(Some(Self::dpapi_unprotect(&enc)?))
    }

    fn delete_secret(&self, slot: &str) -> RustLinkResult<()> {
        let path = self.slot_path(slot)?;
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    fn is_os_protected(&self) -> bool {
        true
    }
}

/// Native Windows clipboard provider using Win32 clipboard APIs.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsClipboard;

impl WindowsClipboard {
    /// Returns the OS clipboard sequence counter (increments on every clipboard mutation without
    /// reading sensitive content).
    #[must_use]
    pub fn sequence_number() -> u32 {
        // SAFETY: `GetClipboardSequenceNumber` is a thread-safe lock-free OS query.
        unsafe { GetClipboardSequenceNumber() }
    }
}

static OWNER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Register the application window that owns clipboard writes from worker threads.
pub fn register_clipboard_window(window: usize) {
    OWNER.store(window, std::sync::atomic::Ordering::Release);
}

impl ClipboardProvider for WindowsClipboard {
    fn supports_background_read(&self) -> bool {
        true
    }

    fn read_current(&self) -> RustLinkResult<Option<ClipboardPayload>> {
        // SAFETY: Standard Win32 clipboard open/read/close sequence guarding null pointers.
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return Err(RustLinkError::new(
                    ErrorCode::ClipboardUnavailable,
                    "clipboard is temporarily locked by another window",
                ));
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                CloseClipboard();
                return Ok(None);
            }
            let ptr_u16 = GlobalLock(handle.cast::<core::ffi::c_void>()).cast::<u16>();
            if ptr_u16.is_null() {
                CloseClipboard();
                return Ok(None);
            }
            let mut len = 0usize;
            const MAX_UNITS: usize = 2 * 1024 * 1024;
            let capacity = windows_sys::Win32::System::Memory::GlobalSize(handle.cast()) / 2;
            while len < MAX_UNITS.min(capacity) && *ptr_u16.add(len) != 0 {
                len = len.saturating_add(1);
            }
            let units = std::slice::from_raw_parts(ptr_u16, len);
            let text = String::from_utf16_lossy(units);
            let _ = GlobalUnlock(handle.cast::<core::ffi::c_void>());
            CloseClipboard();
            Ok(Some(ClipboardPayload::Text(text)))
        }
    }

    fn write_current(&self, payload: &ClipboardPayload) -> RustLinkResult<()> {
        let ClipboardPayload::Text(text) = payload else {
            return Err(RustLinkError::new(
                ErrorCode::NotImplemented,
                "only UTF-16 text clipboard writes are enabled in this Windows build",
            ));
        };
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let byte_len = wide.len().checked_mul(2).ok_or_else(|| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "clipboard size overflow")
        })?;
        // SAFETY: Allocate moveable global buffer, copy UTF-16 text, transfer ownership to OS on
        // successful `SetClipboardData`; free buffer on failure.
        unsafe {
            let owner = OWNER.load(std::sync::atomic::Ordering::Acquire);
            if OpenClipboard(owner as _) == 0 {
                return Err(RustLinkError::new(
                    ErrorCode::ClipboardUnavailable,
                    "failed to open Windows clipboard for writing",
                ));
            }
            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                CloseClipboard();
                return Err(RustLinkError::new(
                    ErrorCode::InsufficientStorage,
                    "GlobalAlloc failed for clipboard payload",
                ));
            }
            let dst = GlobalLock(hmem).cast::<u16>();
            if dst.is_null() {
                let _ = GlobalFree(hmem);
                CloseClipboard();
                return Err(RustLinkError::new(
                    ErrorCode::ClipboardUnavailable,
                    "GlobalLock failed for clipboard payload",
                ));
            }
            ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            let _ = GlobalUnlock(hmem);
            if EmptyClipboard() == 0 {
                let _ = GlobalFree(hmem);
                CloseClipboard();
                return Err(RustLinkError::new(
                    ErrorCode::ClipboardUnavailable,
                    "Could not replace clipboard",
                ));
            }
            let res = SetClipboardData(CF_UNICODETEXT, hmem);
            if res.is_null() {
                let _ = GlobalFree(hmem);
                CloseClipboard();
                return Err(RustLinkError::new(
                    ErrorCode::ClipboardUnavailable,
                    "SetClipboardData rejected payload",
                ));
            }
            CloseClipboard();
            Ok(())
        }
    }
}

/// Opens the native Windows file chooser dialog and returns the selected file path.
#[must_use]
pub fn pick_file_dialog() -> Option<PathBuf> {
    let mut file_buf = vec![0u16; 4096];
    let filter: Vec<u16> = "All Files (*.*)\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = "RustLink — Select File to Send\0".encode_utf16().collect();
    // SAFETY: `OPENFILENAMEW` is zero-initialized and populated with live slice pointers valid
    // throughout the synchronous modal dialog call.
    unsafe {
        let mut ofn: OPENFILENAMEW = core::mem::zeroed();
        ofn.lStructSize = u32::try_from(core::mem::size_of::<OPENFILENAMEW>()).unwrap_or(0);
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = u32::try_from(file_buf.len()).unwrap_or(0);
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    let nul = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..nul])))
}

/// Opens the native Windows file chooser dialog supporting multi-file selection.
#[must_use]
pub fn pick_files_dialog() -> Vec<PathBuf> {
    let mut file_buf = vec![0u16; 32768];
    let filter: Vec<u16> = "All Files (*.*)\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = "RustLink — Choose Files to Share\0"
        .encode_utf16()
        .collect();
    // SAFETY: `OPENFILENAMEW` is zero-initialized with live slice pointers valid throughout call.
    unsafe {
        let mut ofn: OPENFILENAMEW = core::mem::zeroed();
        ofn.lStructSize = u32::try_from(core::mem::size_of::<OPENFILENAMEW>()).unwrap_or(0);
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = u32::try_from(file_buf.len()).unwrap_or(0);
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_ALLOWMULTISELECT
            | OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return Vec::new();
        }
    }
    let mut parts = Vec::new();
    let mut start = 0usize;
    for i in 0..file_buf.len() {
        if file_buf[i] == 0 {
            if i == start {
                break;
            }
            parts.push(String::from_utf16_lossy(&file_buf[start..i]));
            start = i.saturating_add(1);
        }
    }
    match parts.len() {
        0 => Vec::new(),
        1 => vec![PathBuf::from(&parts[0])],
        _ => {
            let dir = PathBuf::from(&parts[0]);
            parts[1..].iter().map(|name| dir.join(name)).collect()
        }
    }
}

/// Opens the native Windows folder chooser dialog and returns the selected directory path.
#[must_use]
pub fn pick_folder_dialog() -> Option<PathBuf> {
    let title: Vec<u16> = "RustLink — Select Folder\0".encode_utf16().collect();
    let mut path_buf = vec![0u16; 1024];
    // SAFETY: `BROWSEINFOW` uses valid pointers; returned PIDL is copied and not leaked across
    // repeated user actions via CoTaskMemFree omitted only if null (freed via CoTaskMemFree).
    unsafe {
        let mut bi: BROWSEINFOW = core::mem::zeroed();
        bi.lpszTitle = title.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
        windows_sys::Win32::System::Com::CoTaskMemFree(pidl.cast());
        if ok == 0 {
            return None;
        }
    }
    let nul = path_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(path_buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..nul])))
}

/// Returns the default per-user Downloads folder without requiring administrator privileges.
#[must_use]
pub fn default_download_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let dl = PathBuf::from(&profile).join("Downloads").join("RustLink");
        return dl;
    }
    PathBuf::from("RustLinkDownloads")
}

/// Returns the default per-user RustLink data/config directory (`%APPDATA%\RustLink`).
#[must_use]
pub fn default_app_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("RustLink");
    }
    PathBuf::from(".rustlink")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrips_secret_for_current_user() -> RustLinkResult<()> {
        let dir = std::env::temp_dir().join(format!("rustlink-dpapi-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let ks = DpapiKeyStore::open(&dir)?;
        assert!(ks.is_os_protected());
        let secret = b"ed25519-pkcs8-test-payload";
        ks.store_secret("identity_key", secret)?;
        let loaded = ks.load_secret("identity_key")?;
        assert_eq!(loaded.as_deref(), Some(secret.as_slice()));
        ks.delete_secret("identity_key")?;
        assert_eq!(ks.load_secret("identity_key")?, None);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
