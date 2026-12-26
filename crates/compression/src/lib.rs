//! Adaptive compression decision policy and decompression bomb guards.
//!
//! Concrete Zstandard encoding/decoding binds to the `zstd` crate once external dependencies are
//! enabled. This module implements format skipping, entropy/ratio sampling, CPU throttling, and
//! strict output bounds.

#![forbid(unsafe_code)]

use rustlink_core::{ErrorCode, FileKind, RustLinkError, RustLinkResult};
use std::io::Read;

/// Default upper cap for a single decompressed chunk (16 MiB).
pub const DEFAULT_MAX_DECOMPRESSED_CHUNK_BYTES: usize = 16 * 1024 * 1024;

/// Default maximum expansion ratio guarding against decompression bombs (`4096:1`, strictly capped
/// by `max_output_bytes` = 16 MiB so highly repetitive text/logs compress freely without OOM risk).
pub const DEFAULT_MAX_EXPANSION_RATIO: usize = 4096;

/// Limits enforcing safe decompression against maliciously crafted payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecompressionLimits {
    /// Absolute maximum allowed output size for one chunk.
    pub max_output_bytes: usize,
    /// Maximum `output_len / input_len` ratio permitted.
    pub max_ratio: usize,
}

impl Default for DecompressionLimits {
    fn default() -> Self {
        Self {
            max_output_bytes: DEFAULT_MAX_DECOMPRESSED_CHUNK_BYTES,
            max_ratio: DEFAULT_MAX_EXPANSION_RATIO,
        }
    }
}

impl DecompressionLimits {
    /// Validates a claimed decompressed length before allocating output memory.
    pub fn validate(&self, compressed_len: usize, claimed_output_len: usize) -> RustLinkResult<()> {
        if claimed_output_len > self.max_output_bytes {
            return Err(RustLinkError::new(
                ErrorCode::DecompressionLimit,
                "decompressed chunk exceeds maximum byte cap",
            ));
        }
        let max_by_ratio = compressed_len.saturating_mul(self.max_ratio).max(1024);
        if claimed_output_len > max_by_ratio {
            return Err(RustLinkError::new(
                ErrorCode::DecompressionLimit,
                "decompressed chunk exceeds maximum expansion ratio",
            ));
        }
        Ok(())
    }
}

/// Decides whether compressing a chunk is likely to improve end-to-end throughput.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressionDecision {
    /// True if compression should be attempted.
    pub enable: bool,
    /// Recommended Zstd level when enabled (`1..=5` for fast LAN sharing).
    pub level: i32,
}

/// Selects adaptive compression based on file kind, payload size, CPU load, and link speed.
#[must_use]
pub fn decide_compression(
    kind: FileKind,
    payload_len: usize,
    cpu_percent: u8,
    link_throughput_mb_s: u32,
) -> CompressionDecision {
    // Skip tiny chunks and pre-compressed media/archives.
    if payload_len < 4096
        || matches!(
            kind,
            FileKind::Image | FileKind::Video | FileKind::Audio | FileKind::Archive
        )
    {
        return CompressionDecision {
            enable: false,
            level: 0,
        };
    }
    // Disable compression when CPU is saturated or link is already faster than fast Zstd.
    if cpu_percent >= 80 || link_throughput_mb_s >= 400 {
        return CompressionDecision {
            enable: false,
            level: 0,
        };
    }
    let level = if kind == FileKind::TextOrCode {
        if link_throughput_mb_s < 50 {
            3
        } else {
            1
        }
    } else {
        1
    };
    CompressionDecision {
        enable: true,
        level,
    }
}

/// Quick byte-uniqueness heuristic estimating whether a sample is already incompressible.
/// Returns `true` when the sample contains enough repeated structure to justify compression.
#[must_use]
pub fn sample_looks_compressible(sample: &[u8]) -> bool {
    if sample.len() < 256 {
        return false;
    }
    let slice = &sample[..sample.len().min(4096)];
    let mut seen = [false; 256];
    let mut unique = 0usize;
    for &b in slice {
        let idx = usize::from(b);
        if !seen[idx] {
            seen[idx] = true;
            unique = unique.saturating_add(1);
        }
    }
    // High-entropy encrypted/compressed data typically uses nearly all 256 byte values.
    unique < 220
}

/// Compresses `input` with Zstandard at `level` (returns `None` if output is not smaller).
#[must_use]
pub fn zstd_compress_if_smaller(input: &[u8], level: i32) -> Option<Vec<u8>> {
    let compressed = zstd::bulk::compress(input, level.clamp(1, 5)).ok()?;
    if compressed.len() < input.len() {
        Some(compressed)
    } else {
        None
    }
}

/// Safely decompresses a Zstandard chunk while enforcing [`DecompressionLimits`] BEFORE reading
/// unbounded data into memory (protects against decompression bombs).
pub fn zstd_decompress_bounded(
    compressed: &[u8],
    claimed_output_len: usize,
    limits: DecompressionLimits,
) -> RustLinkResult<Vec<u8>> {
    limits.validate(compressed.len(), claimed_output_len)?;
    let max_allowed = limits
        .max_output_bytes
        .min(compressed.len().saturating_mul(limits.max_ratio).max(1024));
    let decoder = zstd::stream::Decoder::new(compressed).map_err(|e| {
        RustLinkError::new(
            ErrorCode::DecompressionLimit,
            format!("invalid zstd stream header: {e}"),
        )
    })?;
    let mut out = Vec::with_capacity(claimed_output_len.min(max_allowed));
    let read_limit = u64::try_from(max_allowed.saturating_add(1)).unwrap_or(u64::MAX);
    decoder
        .take(read_limit)
        .read_to_end(&mut out)
        .map_err(|e| {
            RustLinkError::new(
                ErrorCode::DecompressionLimit,
                format!("zstd decompression failed: {e}"),
            )
        })?;
    if out.len() > max_allowed {
        return Err(RustLinkError::new(
            ErrorCode::DecompressionLimit,
            "decompressed stream exceeded bomb-guard output cap",
        ));
    }
    if out.len() != claimed_output_len {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "decompressed length did not match declared uncompressed length",
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zstd_roundtrip_and_bomb_guard() -> RustLinkResult<()> {
        let data = b"rustlink ultra-fast offline sharing ".repeat(300);
        let compressed = zstd_compress_if_smaller(&data, 3);
        assert!(compressed.is_some());
        if let Some(c) = compressed {
            assert!(c.len() < data.len());
            let decoded = zstd_decompress_bounded(&c, data.len(), DecompressionLimits::default())?;
            assert_eq!(decoded, data);
            // Tight ratio limit must reject it safely.
            let tight = DecompressionLimits {
                max_output_bytes: 1024 * 1024,
                max_ratio: 2,
            };
            assert_eq!(
                zstd_decompress_bounded(&c, data.len(), tight).map_err(|e| e.code),
                Err(ErrorCode::DecompressionLimit)
            );
        }
        Ok(())
    }

    #[test]
    fn skips_compressed_formats_and_high_cpu() {
        assert!(!decide_compression(FileKind::Video, 1024 * 1024, 10, 50).enable);
        assert!(!decide_compression(FileKind::Archive, 1024 * 1024, 10, 50).enable);
        assert!(!decide_compression(FileKind::TextOrCode, 1024 * 1024, 85, 20).enable);
        assert!(decide_compression(FileKind::TextOrCode, 1024 * 1024, 15, 20).enable);
    }

    #[test]
    fn bomb_guard_rejects_excessive_expansion() {
        let lim = DecompressionLimits::default();
        assert!(lim.validate(1024, 8192).is_ok());
        assert_eq!(
            lim.validate(100, 1024 * 1024).map_err(|e| e.code),
            Err(ErrorCode::DecompressionLimit)
        );
    }

    #[test]
    fn compressibility_sample_distinguishes_text_from_dense_bytes() {
        let text = b"hello rustlink ".repeat(64);
        assert!(sample_looks_compressible(&text));
        let mut dense = Vec::with_capacity(512);
        for i in 0..512u32 {
            dense.push((i % 256) as u8);
        }
        assert!(!sample_looks_compressible(&dense));
    }
}
