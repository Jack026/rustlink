//! Centralized typed error codes, safe recovery hints, and error representation.

use core::fmt;

/// Machine-readable error codes for every recoverable failure condition in RustLink.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// No local Wi-Fi or LAN connection available.
    NoWifiConnection,
    /// Bluetooth hardware is turned off or unavailable.
    BluetoothDisabled,
    /// OS permission denied (storage, camera, Bluetooth, notifications).
    PermissionDenied,
    /// Local firewall appears to be blocking connections.
    FirewallBlocked,
    /// Wi-Fi router client isolation blocks peer-to-peer traffic.
    RouterClientIsolation,
    /// UDP/QUIC traffic is blocked on the network.
    UdpBlocked,
    /// mDNS multicast discovery unavailable.
    MdnsUnavailable,
    /// VPN interface may be interfering with LAN routing.
    VpnInterference,
    /// Peer IP address changed during session.
    IpAddressChanged,
    /// Network congestion detected.
    NetworkCongestion,
    /// Excessive packet loss observed.
    PacketLoss,
    /// Connection attempt timed out.
    ConnectionTimeout,
    /// Pairing session expired before completion.
    PairingExpired,
    /// Pairing session was already used (replay attempt).
    PairingReplayed,
    /// QR payload was malformed or invalid.
    InvalidQrCode,
    /// Protocol version mismatch.
    IncompatibleProtocol,
    /// Not enough free storage space at destination.
    InsufficientStorage,
    /// File read/write access denied.
    FileAccessDenied,
    /// Destination file already exists and policy forbids overwrite.
    DuplicateFilename,
    /// Transfer was interrupted before completion.
    TransferInterrupted,
    /// Source file modified during transfer.
    SourceModified,
    /// File or chunk integrity check failed.
    IntegrityFailed,
    /// Invalid or malicious path rejected.
    InvalidPath,
    /// Symlink or reparse point rejected.
    SymlinkRejected,
    /// Malformed or oversized protocol frame.
    MalformedFrame,
    /// Decompression safety limit exceeded.
    DecompressionLimit,
    /// Unauthenticated or untrusted peer rejected.
    UnauthorizedPeer,
    /// Rate limit exceeded.
    RateLimited,
    /// Unavailable clipboard access (e.g., Android background restriction).
    ClipboardUnavailable,
    /// Clipboard payload exceeded configured size limit.
    ClipboardTooLarge,
    /// Invalid application configuration.
    InvalidConfig,
    /// Corrupted local state or journal.
    CorruptedState,
    /// Requested hardware or feature is unsupported.
    UnsupportedHardware,
    /// Low battery condition paused or throttled operation.
    LowBattery,
    /// Feature not yet implemented in the current build profile.
    NotImplemented,
    /// Underlying I/O error.
    IoError,
    /// Arithmetic overflow prevented.
    ArithmeticOverflow,
}

impl ErrorCode {
    /// Returns the stable machine-readable string code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoWifiConnection => "RL_NO_WIFI",
            Self::BluetoothDisabled => "RL_BT_DISABLED",
            Self::PermissionDenied => "RL_PERMISSION_DENIED",
            Self::FirewallBlocked => "RL_FIREWALL_BLOCKED",
            Self::RouterClientIsolation => "RL_ROUTER_ISOLATION",
            Self::UdpBlocked => "RL_UDP_BLOCKED",
            Self::MdnsUnavailable => "RL_MDNS_UNAVAILABLE",
            Self::VpnInterference => "RL_VPN_INTERFERENCE",
            Self::IpAddressChanged => "RL_IP_CHANGED",
            Self::NetworkCongestion => "RL_CONGESTION",
            Self::PacketLoss => "RL_PACKET_LOSS",
            Self::ConnectionTimeout => "RL_TIMEOUT",
            Self::PairingExpired => "RL_PAIRING_EXPIRED",
            Self::PairingReplayed => "RL_PAIRING_REPLAYED",
            Self::InvalidQrCode => "RL_INVALID_QR",
            Self::IncompatibleProtocol => "RL_PROTO_MISMATCH",
            Self::InsufficientStorage => "RL_NO_STORAGE",
            Self::FileAccessDenied => "RL_FILE_ACCESS_DENIED",
            Self::DuplicateFilename => "RL_DUPLICATE_FILE",
            Self::TransferInterrupted => "RL_INTERRUPTED",
            Self::SourceModified => "RL_SOURCE_MODIFIED",
            Self::IntegrityFailed => "RL_INTEGRITY_FAILED",
            Self::InvalidPath => "RL_INVALID_PATH",
            Self::SymlinkRejected => "RL_SYMLINK_REJECTED",
            Self::MalformedFrame => "RL_MALFORMED_FRAME",
            Self::DecompressionLimit => "RL_DECOMP_LIMIT",
            Self::UnauthorizedPeer => "RL_UNAUTHORIZED",
            Self::RateLimited => "RL_RATE_LIMITED",
            Self::ClipboardUnavailable => "RL_CLIPBOARD_UNAVAILABLE",
            Self::ClipboardTooLarge => "RL_CLIPBOARD_TOO_LARGE",
            Self::InvalidConfig => "RL_INVALID_CONFIG",
            Self::CorruptedState => "RL_CORRUPTED_STATE",
            Self::UnsupportedHardware => "RL_UNSUPPORTED_HW",
            Self::LowBattery => "RL_LOW_BATTERY",
            Self::NotImplemented => "RL_NOT_IMPLEMENTED",
            Self::IoError => "RL_IO_ERROR",
            Self::ArithmeticOverflow => "RL_OVERFLOW",
        }
    }

    /// Returns a safe, user-facing recovery action hint.
    #[must_use]
    pub const fn default_recovery(self) -> RecoveryAction {
        match self {
            Self::NoWifiConnection | Self::RouterClientIsolation => RecoveryAction::EnableHotspot,
            Self::BluetoothDisabled => RecoveryAction::EnableBluetooth,
            Self::PermissionDenied | Self::FileAccessDenied => RecoveryAction::GrantPermission,
            Self::FirewallBlocked => RecoveryAction::CheckFirewall,
            Self::UdpBlocked => RecoveryAction::FallbackToTcpTls,
            Self::MdnsUnavailable => RecoveryAction::UseQrOrManualIp,
            Self::VpnInterference => RecoveryAction::CheckVpnSplitTunnel,
            Self::IpAddressChanged | Self::TransferInterrupted | Self::ConnectionTimeout => {
                RecoveryAction::RetryWithResume
            }
            Self::PairingExpired | Self::PairingReplayed | Self::InvalidQrCode => {
                RecoveryAction::RegenerateQr
            }
            Self::IncompatibleProtocol => RecoveryAction::UpdateApp,
            Self::InsufficientStorage => RecoveryAction::FreeDiskSpace,
            Self::DuplicateFilename => RecoveryAction::ChooseConflictPolicy,
            Self::ClipboardUnavailable => RecoveryAction::UseForegroundOrManualSend,
            Self::NetworkCongestion | Self::PacketLoss | Self::RateLimited => {
                RecoveryAction::RetryLater
            }
            Self::LowBattery => RecoveryAction::ConnectCharger,
            _ => RecoveryAction::InspectDiagnostics,
        }
    }

    /// Returns true if retrying the operation automatically may succeed.
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::IpAddressChanged
                | Self::NetworkCongestion
                | Self::PacketLoss
                | Self::ConnectionTimeout
                | Self::TransferInterrupted
                | Self::RateLimited
        )
    }
}

/// Safe recovery action surfaced to the UI and CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecoveryAction {
    /// Retry the transfer or connection while preserving partial data.
    RetryWithResume,
    /// Wait briefly and retry with backoff.
    RetryLater,
    /// Fall back from QUIC/UDP to TCP with TLS 1.3.
    FallbackToTcpTls,
    /// Use QR pairing or manual IP entry instead of mDNS.
    UseQrOrManualIp,
    /// Set up a Windows or Android mobile hotspot.
    EnableHotspot,
    /// Enable Bluetooth on the device.
    EnableBluetooth,
    /// Grant the required OS permission in settings.
    GrantPermission,
    /// Allow RustLink on local private networks in Windows Firewall.
    CheckFirewall,
    /// Pause VPN or allow local LAN traffic through VPN settings.
    CheckVpnSplitTunnel,
    /// Generate a fresh pairing QR code or short auth code.
    RegenerateQr,
    /// Free disk space at the destination folder.
    FreeDiskSpace,
    /// Select overwrite, skip, rename, or keep-both.
    ChooseConflictPolicy,
    /// Open RustLink in foreground or use Share/Send Clipboard.
    UseForegroundOrManualSend,
    /// Update RustLink on the outdated peer.
    UpdateApp,
    /// Connect power or disable battery pause policy.
    ConnectCharger,
    /// Export privacy-safe diagnostics for inspection.
    InspectDiagnostics,
}

impl RecoveryAction {
    /// Returns a concise human-readable hint.
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::RetryWithResume => "Retry to resume from the last verified chunk.",
            Self::RetryLater => "Wait a moment and retry; network or peer is busy.",
            Self::FallbackToTcpTls => "Switch transport fallback to TCP with TLS 1.3.",
            Self::UseQrOrManualIp => {
                "Scan a pairing QR code or enter the peer IP and port manually."
            }
            Self::EnableHotspot => "Connect both devices to a Windows or Android mobile hotspot.",
            Self::EnableBluetooth => {
                "Turn on Bluetooth to assist discovery or small-message fallback."
            }
            Self::GrantPermission => "Grant the required permission in system settings and retry.",
            Self::CheckFirewall => "Allow RustLink on private local networks in Windows Firewall.",
            Self::CheckVpnSplitTunnel => "Enable LAN access in your VPN or temporarily pause it.",
            Self::RegenerateQr => "Generate a new pairing QR code or 6-digit authentication code.",
            Self::FreeDiskSpace => "Free storage space at the destination folder and resume.",
            Self::ChooseConflictPolicy => "Choose Overwrite, Skip, Rename, or Keep Both.",
            Self::UseForegroundOrManualSend => {
                "Open RustLink in the foreground or tap Send Clipboard."
            }
            Self::UpdateApp => "Update both devices to compatible RustLink versions.",
            Self::ConnectCharger => "Connect a charger or adjust low-battery transfer settings.",
            Self::InspectDiagnostics => "Open Diagnostics to export a privacy-safe report.",
        }
    }
}

/// Centralized privacy-safe RustLink error. Never store keys, clipboard text, or secrets in `message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustLinkError {
    /// Machine-readable code.
    pub code: ErrorCode,
    /// Human-readable, secret-free explanation.
    pub message: String,
    /// Suggested safe recovery action.
    pub recovery: RecoveryAction,
}

impl RustLinkError {
    /// Creates a new error using the default recovery action for `code`.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            recovery: code.default_recovery(),
        }
    }

    /// Creates a new error with an explicit recovery action.
    #[must_use]
    pub fn with_recovery(
        code: ErrorCode,
        message: impl Into<String>,
        recovery: RecoveryAction,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            recovery,
        }
    }

    /// Returns whether automatic retry with backoff is appropriate.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        self.code.is_retryable()
    }
}

impl fmt::Display for RustLinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} ({})",
            self.code.as_str(),
            self.message,
            self.recovery.hint()
        )
    }
}

impl std::error::Error for RustLinkError {}

impl From<std::io::Error> for RustLinkError {
    fn from(err: std::io::Error) -> Self {
        let code = match err.kind() {
            std::io::ErrorKind::PermissionDenied => ErrorCode::FileAccessDenied,
            std::io::ErrorKind::TimedOut => ErrorCode::ConnectionTimeout,
            std::io::ErrorKind::Interrupted => ErrorCode::TransferInterrupted,
            _ => ErrorCode::IoError,
        };
        Self::new(code, err.to_string())
    }
}

/// Convenience result type for RustLink operations.
pub type RustLinkResult<T> = Result<T, RustLinkError>;
