//! Privacy-safe structured diagnostics, secret redaction, and throughput bottleneck analysis.

use core::fmt;
use rustlink_core::ErrorCode;
use std::collections::VecDeque;

/// Severity level for diagnostic log entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogLevel {
    /// Fine-grained trace detail.
    Trace,
    /// Diagnostic debug detail.
    Debug,
    /// Normal operational milestone.
    Info,
    /// Recoverable anomaly.
    Warn,
    /// Error preventing current operation.
    Error,
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        };
        f.write_str(s)
    }
}

/// Structured, redacted diagnostic record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticEvent {
    /// Monotonic or Unix timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Severity.
    pub level: LogLevel,
    /// Subsystem name (e.g., `transport`, `pairing`, `transfer`).
    pub subsystem: String,
    /// Optional machine-readable error code.
    pub error_code: Option<ErrorCode>,
    /// Redacted message text.
    pub message: String,
}

/// Sensitive field keywords stripped from diagnostic messages.
const SENSITIVE_KEYS: &[&str] = &[
    "private_key",
    "privkey",
    "secret",
    "password",
    "token",
    "nonce",
    "clipboard_text",
    "clipboard_body",
    "otp",
    "passcode",
];

/// Redacts `key=value` and `key: value` segments matching sensitive keywords.
#[must_use]
pub fn redact_sensitive(input: &str) -> String {
    let mut parts = Vec::new();
    for token in input.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        let is_sensitive = SENSITIVE_KEYS
            .iter()
            .any(|k| lower.starts_with(&format!("{k}=")) || lower.starts_with(&format!("{k}:")));
        if is_sensitive {
            if let Some(eq_idx) = token.find(['=', ':']) {
                parts.push(format!("{}[REDACTED]", &token[..eq_idx.saturating_add(1)]));
            } else {
                parts.push("[REDACTED]".to_owned());
            }
        } else {
            parts.push(token.to_owned());
        }
    }
    parts.join(" ")
}

/// Bounded in-memory ring buffer retaining recent redacted diagnostic events.
#[derive(Debug, Clone)]
pub struct DiagnosticBuffer {
    capacity: usize,
    events: VecDeque<DiagnosticEvent>,
}

impl DiagnosticBuffer {
    /// Creates a bounded diagnostic buffer (minimum capacity 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            events: VecDeque::with_capacity(capacity.clamp(1, 256)),
        }
    }

    /// Records a diagnostic event after redacting any sensitive key-value tokens.
    pub fn record(
        &mut self,
        timestamp_ms: u64,
        level: LogLevel,
        subsystem: &str,
        error_code: Option<ErrorCode>,
        message: &str,
    ) {
        if self.events.len() == self.capacity {
            let _ = self.events.pop_front();
        }
        self.events.push_back(DiagnosticEvent {
            timestamp_ms,
            level,
            subsystem: subsystem.to_owned(),
            error_code,
            message: redact_sensitive(message),
        });
    }

    /// Returns stored events in chronological order.
    #[must_use]
    pub fn events(&self) -> Vec<&DiagnosticEvent> {
        self.events.iter().collect()
    }

    /// Exports a privacy-safe plain-text diagnostic report.
    #[must_use]
    pub fn export_report(&self, app_version: &str, platform: &str) -> String {
        let mut out = String::new();
        out.push_str("=== RustLink Privacy-Safe Diagnostic Report ===\n");
        out.push_str(&format!("Version: {app_version}\n"));
        out.push_str(&format!("Platform: {platform}\n"));
        out.push_str(&format!("Events: {}\n\n", self.events.len()));
        for ev in &self.events {
            let code = ev.error_code.map_or("-", ErrorCode::as_str);
            out.push_str(&format!(
                "[{} ms] {:5} {} ({}) {}\n",
                ev.timestamp_ms, ev.level, ev.subsystem, code, ev.message
            ));
        }
        out
    }
}

/// Measured throughput/utilization sample for bottleneck classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceSample {
    /// Observed network throughput in bytes/sec.
    pub network_bps: u64,
    /// Observed source disk read speed in bytes/sec.
    pub disk_read_bps: u64,
    /// Observed destination disk write speed in bytes/sec.
    pub disk_write_bps: u64,
    /// Estimated CPU utilization (0..=100).
    pub cpu_percent: u8,
}

/// Identified transfer bottleneck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bottleneck {
    /// Transfer is bounded by network bandwidth or latency.
    Network,
    /// Transfer is bounded by sender storage read throughput.
    DiskRead,
    /// Transfer is bounded by receiver storage write throughput.
    DiskWrite,
    /// Transfer is CPU-bound (encryption, hashing, or compression).
    Cpu,
    /// Balanced pipeline with no single dominant constraint.
    Balanced,
}

/// Classifies the primary transfer bottleneck from observed telemetry.
#[must_use]
pub fn identify_bottleneck(s: PerformanceSample) -> Bottleneck {
    if s.cpu_percent >= 88 {
        return Bottleneck::Cpu;
    }
    let min_disk = s.disk_read_bps.min(s.disk_write_bps);
    if min_disk > 0
        && s.network_bps > 0
        && s.disk_write_bps.saturating_mul(10) < s.network_bps.saturating_mul(11)
    {
        if s.disk_read_bps < s.disk_write_bps {
            return Bottleneck::DiskRead;
        }
        return Bottleneck::DiskWrite;
    }
    if s.network_bps > 0 && min_disk > s.network_bps.saturating_mul(2) {
        return Bottleneck::Network;
    }
    Bottleneck::Balanced
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_sensitive_tokens() {
        let cleaned = redact_sensitive("pairing ok private_key=abc123 nonce:xyz789 peer=ok");
        assert!(!cleaned.contains("abc123"));
        assert!(!cleaned.contains("xyz789"));
        assert!(cleaned.contains("private_key=[REDACTED]"));
        assert!(cleaned.contains("nonce:[REDACTED]"));
        assert!(cleaned.contains("peer=ok"));
    }

    #[test]
    fn ring_buffer_bounds_memory() {
        let mut buf = DiagnosticBuffer::new(2);
        buf.record(1, LogLevel::Info, "core", None, "first");
        buf.record(
            2,
            LogLevel::Warn,
            "net",
            Some(ErrorCode::UdpBlocked),
            "second",
        );
        buf.record(3, LogLevel::Error, "net", None, "third");
        let events = buf.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].timestamp_ms, 2);
        assert_eq!(events[1].timestamp_ms, 3);
    }
}
