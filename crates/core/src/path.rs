//! Strict cross-platform path and filename sanitization preventing traversal and Windows hazards.

use crate::error::{ErrorCode, RustLinkError, RustLinkResult};
use core::fmt;

/// Maximum permitted relative path byte length.
pub const MAX_RELATIVE_PATH_BYTES: usize = 4096;

/// Maximum permitted single path segment byte length.
pub const MAX_SEGMENT_BYTES: usize = 255;

/// Validated, normalized, relative POSIX-style path guaranteed free of traversal and reserved names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SafeRelativePath {
    segments: Vec<String>,
}

impl SafeRelativePath {
    /// Parses and validates an untrusted relative path from a remote peer.
    pub fn parse(raw: &str) -> RustLinkResult<Self> {
        let segments = sanitize_relative_path(raw)?;
        Ok(Self { segments })
    }

    /// Returns validated path segments.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// Returns the final filename segment.
    #[must_use]
    pub fn file_name(&self) -> Option<&str> {
        self.segments.last().map(String::as_str)
    }

    /// Formats the path using forward slashes for wire transport.
    #[must_use]
    pub fn as_unix_string(&self) -> String {
        self.segments.join("/")
    }
}

impl fmt::Display for SafeRelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_unix_string())
    }
}

/// Returns `true` if `name` is a Windows reserved DOS device name (with or without extension).
#[must_use]
pub fn is_windows_reserved_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name).trim();
    if base.is_empty() {
        return false;
    }
    let upper = base.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CONIN$"
            | "CONOUT$"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn has_windows_invalid_char(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
}

/// Validates a single untrusted filename segment strictly (rejects hazards rather than mutating).
pub fn sanitize_file_name(segment: &str) -> RustLinkResult<String> {
    if segment.is_empty() {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "path segment must not be empty",
        ));
    }
    if segment == "." || segment == ".." {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "path traversal segment rejected",
        ));
    }
    if segment.len() > MAX_SEGMENT_BYTES {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "path segment exceeds maximum byte length",
        ));
    }
    if segment.chars().any(has_windows_invalid_char) {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "path segment contains invalid or control character",
        ));
    }
    if segment.ends_with(' ') || segment.ends_with('.') {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "path segment must not end with a trailing space or dot",
        ));
    }
    if is_windows_reserved_name(segment) {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "path segment matches a Windows reserved device name",
        ));
    }
    Ok(segment.to_owned())
}

/// Sanitizes an untrusted relative path into validated segments, blocking traversal, drive letters,
/// UNC prefixes, NUL/control bytes, invalid Windows chars, and reserved device names.
pub fn sanitize_relative_path(raw: &str) -> RustLinkResult<Vec<String>> {
    if raw.is_empty() {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "empty relative path rejected",
        ));
    }
    if raw.len() > MAX_RELATIVE_PATH_BYTES {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "relative path exceeds maximum byte length",
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "absolute or UNC path rejected",
        ));
    }
    // Reject Windows drive letter prefixes such as "C:" or "c:foo".
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "Windows drive prefix rejected",
        ));
    }
    if raw.chars().any(|c| c.is_control() || c == '\0') {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "control character in path rejected",
        ));
    }

    let mut out = Vec::new();
    for part in raw.split(['/', '\\']) {
        if part.is_empty() {
            return Err(RustLinkError::new(
                ErrorCode::InvalidPath,
                "empty path segment or double separator rejected",
            ));
        }
        out.push(sanitize_file_name(part)?);
    }
    if out.is_empty() {
        return Err(RustLinkError::new(
            ErrorCode::InvalidPath,
            "relative path resolved to no segments",
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_unicode_and_emoji_nested_paths() {
        let p = SafeRelativePath::parse("Photos/2026/日本語_🚀_vacation.jpg");
        assert!(p.is_ok());
        assert_eq!(
            p.map(|v| v.as_unix_string()),
            Ok("Photos/2026/日本語_🚀_vacation.jpg".to_owned())
        );
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        for bad in [
            "",
            "../secret.txt",
            "a/../../b",
            "/etc/passwd",
            "\\Windows\\System32\\cmd.exe",
            "\\\\server\\share\\file",
            "C:\\Users\\a.txt",
            "c:relative.txt",
            "dir//file.txt",
            "dir/CON.txt",
            "dir/nul",
            "dir/LPT1.log",
            "dir/bad:name.txt",
            "dir/bad?.txt",
            "dir/trailing.",
            "dir/trailing ",
            "dir/nul\0byte.txt",
            "a/./b",
        ] {
            assert!(
                SafeRelativePath::parse(bad).is_err(),
                "expected rejection for path: {bad:?}"
            );
        }
    }
}
