//! SmartConnect link ranking, retry backoff, and transport traits (QUIC/Quinn, TCP/TLS 1.3, BT).

#![forbid(unsafe_code)]

pub mod live;

pub use live::{
    read_frame, read_frame_into, tune_std_tcp_stream, write_frame, write_raw_frame,
    HIGH_SPEED_SOCK_BUF_BYTES, QuicNode, TcpTlsNode,
};

use rustlink_core::{Endpoint, EndpointKind, RustLinkResult};

/// Measured quality snapshot of a candidate transport path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkMetrics {
    /// Candidate endpoint.
    pub endpoint: Endpoint,
    /// Estimated or measured throughput in KiB/s.
    pub throughput_kib_s: u32,
    /// Round-trip latency in milliseconds.
    pub rtt_ms: u32,
    /// Packet loss in basis points (`0` = 0.00%, `100` = 1.00%).
    pub loss_bps: u16,
    /// Relative reliability score (`0..=100`).
    pub reliability: u8,
    /// Relative battery impact (`0` = lowest, `100` = highest).
    pub battery_cost: u8,
    /// True if compatible with the current platform APIs.
    pub platform_compatible: bool,
}

/// Computes a deterministic SmartConnect score for a candidate link.
/// Higher scores are preferred. Large transfers strongly penalize Bluetooth links.
#[must_use]
pub fn score_link(metrics: &LinkMetrics, large_payload: bool) -> i64 {
    if !metrics.platform_compatible {
        return i64::MIN / 4;
    }

    let base_kind: i64 = match metrics.endpoint.kind {
        EndpointKind::Ethernet => 500,
        EndpointKind::WifiLan => 460,
        EndpointKind::UsbTethering => 450,
        EndpointKind::WindowsHotspot | EndpointKind::AndroidHotspot => 420,
        EndpointKind::WifiDirect => 400,
        EndpointKind::ManualIp => 350,
        EndpointKind::BluetoothClassic => {
            if large_payload {
                -400
            } else {
                120
            }
        }
        EndpointKind::BluetoothLe => {
            if large_payload {
                -800
            } else {
                140
            }
        }
    };

    let quic_bonus: i64 = if metrics.endpoint.supports_quic {
        40
    } else if metrics.endpoint.supports_tcp_tls {
        15
    } else {
        0
    };

    let tp_score = i64::from(metrics.throughput_kib_s.min(500_000)) / 1000;
    let rtt_penalty = i64::from(metrics.rtt_ms.min(5000)) / 2;
    let loss_penalty = i64::from(metrics.loss_bps.min(10_000)) / 10;
    let rel_bonus = i64::from(metrics.reliability);
    let bat_penalty = i64::from(metrics.battery_cost) / 3;

    base_kind
        .saturating_add(quic_bonus)
        .saturating_add(tp_score)
        .saturating_add(rel_bonus)
        .saturating_sub(rtt_penalty)
        .saturating_sub(loss_penalty)
        .saturating_sub(bat_penalty)
}

/// Ranks available candidate links from best to worst using [`score_link`].
#[must_use]
pub fn rank_links(candidates: &[LinkMetrics], large_payload: bool) -> Vec<(&LinkMetrics, i64)> {
    let mut scored: Vec<_> = candidates
        .iter()
        .map(|m| (m, score_link(m, large_payload)))
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.1));
    scored
}

/// Exponential backoff schedule with deterministic caller-supplied jitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackoffPolicy {
    /// Initial delay in milliseconds.
    pub base_ms: u64,
    /// Upper delay cap in milliseconds.
    pub max_ms: u64,
    /// Maximum retry attempts before surfacing an error (prevents infinite loops).
    pub max_attempts: u32,
}

impl Default for BackoffPolicy {
    fn default() -> Self {
        Self {
            base_ms: 250,
            max_ms: 15_000,
            max_attempts: 8,
        }
    }
}

impl BackoffPolicy {
    /// Returns the next retry delay in milliseconds, or `None` once `max_attempts` is exceeded.
    #[must_use]
    pub fn delay_for_attempt(&self, attempt: u32, jitter_seed: u64) -> Option<u64> {
        if attempt >= self.max_attempts {
            return None;
        }
        let shift = attempt.min(16);
        let mult = 1u64.checked_shl(shift).unwrap_or(u64::MAX);
        let raw = self.base_ms.saturating_mul(mult).min(self.max_ms);
        let max_jitter = raw / 4;
        let jitter = jitter_seed.checked_rem(max_jitter).unwrap_or(0);
        Some(raw.saturating_add(jitter).min(self.max_ms))
    }
}

/// Underlying network transport mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransportKind {
    /// Preferred QUIC over UDP (via `quinn`).
    Quic,
    /// Fallback TCP with TLS 1.3 (via `rustls`).
    TcpTls,
    /// Bluetooth fallback for discovery/pairing/small messages.
    Bluetooth,
}

/// Abstract bidirectional transport implementation (injected in tests and platform apps).
pub trait TransportBackend: Send + Sync {
    /// Transport protocol kind.
    fn kind(&self) -> TransportKind;
    /// Attempts to connect to `endpoint` with a bounded timeout.
    fn connect(&self, endpoint: &Endpoint, timeout_ms: u64) -> RustLinkResult<()>;
    /// Reports whether the backend is available in the current build/runtime.
    fn is_available(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::net::{IpAddr, Ipv4Addr, SocketAddr};

    fn link(kind: EndpointKind, tp: u32, rtt: u32, quic: bool) -> LinkMetrics {
        LinkMetrics {
            endpoint: Endpoint {
                addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)), 53317),
                kind,
                supports_quic: quic,
                supports_tcp_tls: true,
            },
            throughput_kib_s: tp,
            rtt_ms: rtt,
            loss_bps: 0,
            reliability: 90,
            battery_cost: 20,
            platform_compatible: true,
        }
    }

    #[test]
    fn smartconnect_prefers_wifi_over_bluetooth_for_large_files() {
        let links = [
            link(EndpointKind::BluetoothLe, 100, 40, false),
            link(EndpointKind::BluetoothClassic, 1_500, 30, false),
            link(EndpointKind::WifiLan, 80_000, 4, true),
            link(EndpointKind::Ethernet, 115_000, 1, true),
        ];
        let ranked = rank_links(&links, true);
        assert_eq!(ranked[0].0.endpoint.kind, EndpointKind::Ethernet);
        assert_eq!(ranked[1].0.endpoint.kind, EndpointKind::WifiLan);
        assert!(ranked[3].1 < 0);
    }

    #[test]
    fn backoff_is_bounded_and_terminates() {
        let p = BackoffPolicy {
            base_ms: 100,
            max_ms: 1000,
            max_attempts: 4,
        };
        assert!(p.delay_for_attempt(0, 7).is_some());
        assert!(p.delay_for_attempt(3, 99).is_some_and(|d| d <= 1000));
        assert_eq!(p.delay_for_attempt(4, 0), None);
    }
}
