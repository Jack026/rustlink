//! Core metadata types shared across RustLink crates.

use crate::path::SafeRelativePath;
use core::net::SocketAddr;

/// Semantic major/minor protocol version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProtocolVersion {
    /// Major version (breaking wire changes).
    pub major: u8,
    /// Minor version (backward-compatible additions).
    pub minor: u8,
}

impl ProtocolVersion {
    /// Returns true if two versions share a compatible major version.
    #[must_use]
    pub const fn is_compatible_with(self, other: Self) -> bool {
        self.major == other.major
    }
}

/// Current RustLink wire protocol version.
pub const PROTOCOL_VERSION_CURRENT: ProtocolVersion = ProtocolVersion { major: 1, minor: 0 };

/// Device platform class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    /// Windows desktop/laptop.
    Windows,
    /// Android smartphone/tablet.
    Android,
    /// Other desktop/CLI node.
    Cli,
    /// Unknown/unverified platform.
    Unknown,
}

/// Physical or logical network path kind used for SmartConnect scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndpointKind {
    /// Wired Ethernet LAN.
    Ethernet,
    /// Existing local Wi-Fi infrastructure network.
    WifiLan,
    /// Windows mobile hotspot.
    WindowsHotspot,
    /// Android mobile hotspot.
    AndroidHotspot,
    /// Wi-Fi Direct group link.
    WifiDirect,
    /// USB tethering network interface.
    UsbTethering,
    /// Bluetooth Classic fallback (RFCOMM).
    BluetoothClassic,
    /// Bluetooth Low Energy (discovery, pairing, tiny control messages).
    BluetoothLe,
    /// Manually entered IP/port.
    ManualIp,
}

/// Reachable local endpoint advertised during discovery or QR pairing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Endpoint {
    /// IP socket address (IPv4 or IPv6).
    pub addr: SocketAddr,
    /// Underlying link classification.
    pub kind: EndpointKind,
    /// True if QUIC/UDP is expected to work on this endpoint.
    pub supports_quic: bool,
    /// True if TCP/TLS 1.3 is listening on this endpoint.
    pub supports_tcp_tls: bool,
}

/// Bitmask of negotiated transport/application capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct CapabilityFlags(pub u32);

impl CapabilityFlags {
    /// Supports QUIC transport via Quinn.
    pub const QUIC: u32 = 1 << 0;
    /// Supports TCP + TLS 1.3 fallback.
    pub const TCP_TLS: u32 = 1 << 1;
    /// Supports Zstandard adaptive compression.
    pub const ZSTD: u32 = 1 << 2;
    /// Supports resumable chunk manifests.
    pub const RESUME: u32 = 1 << 3;
    /// Supports clipboard synchronization.
    pub const CLIPBOARD: u32 = 1 << 4;
    /// Supports BLE discovery/assist.
    pub const BLE_ASSIST: u32 = 1 << 5;
    /// Supports folder tree transfers.
    pub const FOLDERS: u32 = 1 << 6;
    /// Supports BLAKE3 streaming integrity checks.
    pub const BLAKE3: u32 = 1 << 7;
    /// Supports multi-file and folder batch offers (`BatchOffer` / `BatchAccept`).
    pub const BATCH: u32 = 1 << 8;

    /// Returns the standard capability bitmask advertised by current RustLink nodes.
    #[must_use]
    pub const fn default_caps() -> Self {
        Self(
            Self::QUIC
                | Self::TCP_TLS
                | Self::ZSTD
                | Self::RESUME
                | Self::CLIPBOARD
                | Self::FOLDERS
                | Self::BLAKE3
                | Self::BATCH,
        )
    }

    /// Returns true if all bits in `flag` are enabled.
    #[must_use]
    pub const fn contains(self, flag: u32) -> bool {
        (self.0 & flag) == flag
    }

    /// Computes common negotiated capabilities between two peers.
    #[must_use]
    pub const fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

/// Transfer direction relative to the local device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferDirection {
    /// Outgoing from local device to peer.
    Send,
    /// Incoming from peer to local device.
    Receive,
}

/// Priority class used by the transfer scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TransferPriority {
    /// Bulk background folder sync or large archive.
    Bulk = 0,
    /// Normal user-initiated file transfer.
    Normal = 1,
    /// Small interactive transfer.
    Interactive = 2,
    /// Clipboard and control traffic (never starved by large files).
    ClipboardControl = 3,
}

/// High-level file category for UI display and compression hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// Image file.
    Image,
    /// Video file.
    Video,
    /// Audio file.
    Audio,
    /// Document / PDF.
    Document,
    /// Archive / compressed package (ZIP, APK, etc.).
    Archive,
    /// Source code or plain text.
    TextOrCode,
    /// Executable / binary installer.
    Executable,
    /// Any other binary file.
    Binary,
}

impl FileKind {
    /// Infers a coarse [`FileKind`] from a filename extension (case-insensitive).
    #[must_use]
    pub fn from_file_name(name: &str) -> Self {
        let ext = name
            .rsplit('.')
            .next()
            .filter(|_| name.contains('.'))
            .map(str::to_ascii_lowercase);
        match ext.as_deref() {
            Some("jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "heic" | "bmp") => Self::Image,
            Some("mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v") => Self::Video,
            Some("mp3" | "flac" | "ogg" | "opus" | "m4a" | "wav" | "aac") => Self::Audio,
            Some("pdf" | "doc" | "docx" | "odt" | "ppt" | "pptx" | "xls" | "xlsx") => {
                Self::Document
            }
            Some("zip" | "7z" | "rar" | "gz" | "xz" | "zst" | "bz2" | "apk" | "aab" | "jar") => {
                Self::Archive
            }
            Some(
                "txt" | "md" | "rs" | "toml" | "json" | "yaml" | "yml" | "xml" | "html" | "css"
                | "js" | "ts" | "log" | "csv" | "c" | "h" | "cpp" | "java" | "kt",
            ) => Self::TextOrCode,
            Some("exe" | "msi" | "dll" | "so" | "bat" | "ps1" | "sh") => Self::Executable,
            _ => Self::Binary,
        }
    }
}

/// Metadata describing a single file inside a transfer offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Validated safe relative path inside the transfer root.
    pub relative_path: SafeRelativePath,
    /// File length in bytes (`u64` supports files well beyond 4 GiB / 100 GiB).
    pub size_bytes: u64,
    /// Optional Unix modification time in seconds.
    pub modified_unix_secs: Option<i64>,
    /// Coarse file category.
    pub kind: FileKind,
    /// Optional BLAKE3 digest hex (filled once verified/computed by crypto provider).
    pub blake3_hex: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_flags_include_batch_in_default_caps() {
        let caps = CapabilityFlags::default_caps();
        assert_eq!(CapabilityFlags::BATCH, 1 << 8);
        assert!(caps.contains(CapabilityFlags::BATCH));
        assert!(caps.contains(CapabilityFlags::QUIC));
        assert!(caps.contains(CapabilityFlags::TCP_TLS));
        assert!(caps.contains(CapabilityFlags::FOLDERS));
        let legacy = CapabilityFlags(CapabilityFlags::QUIC | CapabilityFlags::TCP_TLS);
        assert!(!caps.intersect(legacy).contains(CapabilityFlags::BATCH));
    }
}
