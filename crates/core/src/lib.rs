//! Core domain types, centralized errors, path sanitization, and conflict resolution for RustLink.

pub mod conflict;
pub mod error;
pub mod ids;
pub mod path;
pub mod types;

pub use conflict::{resolve_conflict, ConflictDecision, ConflictPolicy, ResolvedPath};
pub use error::{ErrorCode, RecoveryAction, RustLinkError, RustLinkResult};
pub use ids::{DeviceId, EventId, HexDecodeError, PairingSessionId, SessionId, TransferId};
pub use path::{
    is_windows_reserved_name, sanitize_file_name, sanitize_relative_path, SafeRelativePath,
};
pub use types::{
    CapabilityFlags, DeviceKind, Endpoint, EndpointKind, FileEntry, FileKind, ProtocolVersion,
    TransferDirection, TransferPriority, PROTOCOL_VERSION_CURRENT,
};
