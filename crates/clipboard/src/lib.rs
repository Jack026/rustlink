//! Bidirectional clipboard synchronization engine with loop prevention, duplicate suppression,
//! trusted-device enforcement, size limits, and best-effort sensitive-content safeguards.

use rustlink_core::{DeviceId, ErrorCode, EventId, RustLinkError, RustLinkResult};
use rustlink_security::TrustStore;
use std::collections::VecDeque;

/// Default maximum clipboard text payload size (2 MiB).
pub const DEFAULT_MAX_CLIPBOARD_BYTES: usize = 2 * 1024 * 1024;

/// Supported clipboard payload types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardPayload {
    /// Plain UTF-8 / Unicode text or URL.
    Text(String),
    /// HTML markup fragment with optional plain-text fallback.
    Html {
        /// HTML fragment.
        html: String,
        /// Plain fallback.
        fallback_text: String,
    },
    /// Encoded image bytes with MIME type (e.g., `image/png`).
    Image {
        /// Safe MIME type.
        mime: String,
        /// Raw image bytes.
        bytes: Vec<u8>,
    },
}

impl ClipboardPayload {
    /// Returns payload size in bytes.
    #[must_use]
    pub fn byte_len(&self) -> usize {
        match self {
            Self::Text(s) => s.len(),
            Self::Html {
                html,
                fallback_text,
            } => html.len().saturating_add(fallback_text.len()),
            Self::Image { bytes, .. } => bytes.len(),
        }
    }
}

/// Wire-level clipboard event envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardEvent {
    /// Unique event ID preventing replay/loops.
    pub event_id: EventId,
    /// Origin device ID.
    pub origin_device: DeviceId,
    /// Event timestamp in Unix milliseconds.
    pub timestamp_ms: u64,
    /// Content hash hex (computed by `blake3` in production builds).
    pub content_hash_hex: String,
    /// True if OS flagged this item as sensitive/private (must NOT be synced).
    pub marked_sensitive: bool,
    /// Clipboard payload.
    pub payload: ClipboardPayload,
}

/// Best-effort heuristic warning for likely passwords, API keys, or 6-digit OTP codes.
/// Never claims perfect detection.
#[must_use]
pub fn looks_likely_sensitive_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Common secret prefixes.
    for prefix in ["sk-", "ghp_", "AKIA", "xoxb-", "-----BEGIN "] {
        if trimmed.starts_with(prefix) {
            return true;
        }
    }
    // Standalone 6-digit OTP.
    trimmed.len() == 6 && trimmed.bytes().all(|b| b.is_ascii_digit())
}

/// Configuration for clipboard synchronization privacy and bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardConfig {
    /// Maximum allowed payload size.
    pub max_bytes: usize,
    /// Skip items matching [`looks_likely_sensitive_text`].
    pub skip_likely_secrets: bool,
    /// Clipboard history is **disabled by default** for privacy.
    pub enable_history: bool,
    /// Maximum history items retained when explicitly enabled.
    pub max_history_items: usize,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_CLIPBOARD_BYTES,
            skip_likely_secrets: true,
            enable_history: false,
            max_history_items: 50,
        }
    }
}

/// Loop-free clipboard synchronization filter and optional history store.
#[derive(Debug)]
pub struct ClipboardSyncEngine {
    local_device: DeviceId,
    config: ClipboardConfig,
    seen_event_ids: VecDeque<EventId>,
    last_applied_hash: Option<String>,
    last_applied_ts_ms: u64,
    history: VecDeque<ClipboardEvent>,
}

impl ClipboardSyncEngine {
    /// Creates a new clipboard sync engine for `local_device`.
    #[must_use]
    pub fn new(local_device: DeviceId, config: ClipboardConfig) -> Self {
        Self {
            local_device,
            config,
            seen_event_ids: VecDeque::with_capacity(64),
            last_applied_hash: None,
            last_applied_ts_ms: 0,
            history: VecDeque::new(),
        }
    }

    fn record_event_id(&mut self, id: EventId) {
        if self.seen_event_ids.len() >= 128 {
            let _ = self.seen_event_ids.pop_front();
        }
        self.seen_event_ids.push_back(id);
    }

    /// Evaluates whether an outgoing local clipboard change should be sent to peers.
    pub fn should_send_local(&mut self, ev: &ClipboardEvent) -> RustLinkResult<bool> {
        if ev.marked_sensitive {
            return Ok(false);
        }
        if ev.payload.byte_len() > self.config.max_bytes {
            return Err(RustLinkError::new(
                ErrorCode::ClipboardTooLarge,
                "clipboard item exceeds configured size limit",
            ));
        }
        if self.config.skip_likely_secrets {
            if let ClipboardPayload::Text(ref t) = ev.payload {
                if looks_likely_sensitive_text(t) {
                    return Ok(false);
                }
            }
        }
        // Loop/duplicate suppression.
        if self.seen_event_ids.contains(&ev.event_id) {
            return Ok(false);
        }
        if self.last_applied_hash.as_deref() == Some(ev.content_hash_hex.as_str()) {
            return Ok(false);
        }
        self.record_event_id(ev.event_id);
        self.last_applied_hash = Some(ev.content_hash_hex.clone());
        self.last_applied_ts_ms = self.last_applied_ts_ms.max(ev.timestamp_ms);
        if self.config.enable_history {
            self.push_history(ev.clone());
        }
        Ok(true)
    }

    /// Validates an incoming remote clipboard event against trust, loop, size, and conflict rules.
    pub fn accept_remote(
        &mut self,
        ev: ClipboardEvent,
        trust_store: &TrustStore,
    ) -> RustLinkResult<Option<ClipboardEvent>> {
        if !trust_store.can_sync_clipboard(&ev.origin_device) {
            return Err(RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                "clipboard rejected from untrusted or clipboard-disabled peer",
            ));
        }
        if ev.origin_device == self.local_device || ev.marked_sensitive {
            return Ok(None);
        }
        if ev.payload.byte_len() > self.config.max_bytes {
            return Err(RustLinkError::new(
                ErrorCode::ClipboardTooLarge,
                "incoming clipboard item exceeds size limit",
            ));
        }
        if self.seen_event_ids.contains(&ev.event_id) {
            return Ok(None);
        }
        if self.last_applied_hash.as_deref() == Some(ev.content_hash_hex.as_str()) {
            return Ok(None);
        }
        // Last-writer-wins conflict check.
        if ev.timestamp_ms < self.last_applied_ts_ms {
            return Ok(None);
        }
        self.record_event_id(ev.event_id);
        self.last_applied_hash = Some(ev.content_hash_hex.clone());
        self.last_applied_ts_ms = ev.timestamp_ms;
        if self.config.enable_history {
            self.push_history(ev.clone());
        }
        Ok(Some(ev))
    }

    fn push_history(&mut self, ev: ClipboardEvent) {
        if self.config.max_history_items == 0 {
            return;
        }
        if self.history.len() >= self.config.max_history_items {
            let _ = self.history.pop_front();
        }
        self.history.push_back(ev);
    }

    /// Clears all stored clipboard history immediately.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Returns stored history items (empty unless user opted in).
    #[must_use]
    pub fn history(&self) -> Vec<&ClipboardEvent> {
        self.history.iter().collect()
    }
}

/// Platform clipboard abstraction (native notifications on Windows, foreground/share on Android).
pub trait ClipboardProvider: Send + Sync {
    /// Returns true if background reads are permitted by the OS.
    fn supports_background_read(&self) -> bool;
    /// Reads current clipboard payload if allowed.
    fn read_current(&self) -> RustLinkResult<Option<ClipboardPayload>>;
    /// Writes a verified remote clipboard payload to the local clipboard.
    fn write_current(&self, payload: &ClipboardPayload) -> RustLinkResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustlink_security::TrustedPeer;

    fn make_ev(origin: u8, id: u8, hash: &str, ts: u64, text: &str) -> ClipboardEvent {
        ClipboardEvent {
            event_id: EventId::from_bytes([id; 16]),
            origin_device: DeviceId::from_bytes([origin; 32]),
            timestamp_ms: ts,
            content_hash_hex: hash.to_owned(),
            marked_sensitive: false,
            payload: ClipboardPayload::Text(text.to_owned()),
        }
    }

    #[test]
    fn suppresses_loops_untrusted_and_likely_otps() {
        let local = DeviceId::from_bytes([1; 32]);
        let remote = DeviceId::from_bytes([2; 32]);
        let mut trust = TrustStore::new();
        let mut engine = ClipboardSyncEngine::new(local, ClipboardConfig::default());

        let ev = make_ev(2, 10, "hash-a", 100, "hello world");
        assert_eq!(
            engine.accept_remote(ev.clone(), &trust).map_err(|e| e.code),
            Err(ErrorCode::UnauthorizedPeer)
        );

        trust.trust(TrustedPeer {
            device_id: remote,
            display_name: "Phone".to_owned(),
            allow_quick_send: false,
            allow_clipboard: true,
            paired_at_unix_secs: 1,
            revoked: false,
        });
        assert!(engine
            .accept_remote(ev.clone(), &trust)
            .is_ok_and(|r| r.is_some()));
        // Re-echo back out must be suppressed.
        assert_eq!(engine.should_send_local(&ev), Ok(false));
        // History disabled by default.
        assert!(engine.history().is_empty());

        let otp = make_ev(1, 11, "hash-otp", 200, "482910");
        assert_eq!(engine.should_send_local(&otp), Ok(false));
    }
}
