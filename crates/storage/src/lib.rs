//! Storage abstractions, safe staging filenames, chunk bitmap journal, and cleanup policy.

#![forbid(unsafe_code)]

pub mod disk;

pub use disk::{collect_batch_items, BatchSourceItem, LocalDiskStorage};

use rustlink_core::{ErrorCode, RustLinkError, RustLinkResult, SafeRelativePath, TransferId};
use std::path::{Component, Path, PathBuf};

/// Suffix appended to incomplete temporary transfer files.
pub const PARTIAL_FILE_SUFFIX: &str = ".rustlink-part";

/// Suffix appended to durable transfer journal sidecar files.
pub const JOURNAL_FILE_SUFFIX: &str = ".rustlink-journal";

/// Resolves a validated [`SafeRelativePath`] strictly inside `root`, rejecting any escape.
pub fn resolve_in_jail(root: &Path, rel: &SafeRelativePath) -> RustLinkResult<PathBuf> {
    let mut joined = root.to_path_buf();
    for seg in rel.segments() {
        let p = Path::new(seg);
        let mut comps = p.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(name)), None) => joined.push(name),
            _ => {
                return Err(RustLinkError::new(
                    ErrorCode::InvalidPath,
                    "path segment failed jail normalization check",
                ));
            }
        }
    }
    Ok(joined)
}

/// Returns the temporary staging path for an in-progress transfer file.
#[must_use]
pub fn staging_path_for(final_path: &Path, transfer_id: &TransferId) -> PathBuf {
    let name = final_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("transfer");
    let staged_name = format!(
        "{name}.{}.{}",
        transfer_id.short_hex(),
        PARTIAL_FILE_SUFFIX.trim_start_matches('.')
    );
    final_path.with_file_name(staged_name)
}

/// Durable chunk-completion bitmap used for crash-safe transfer resumption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkBitmap {
    /// Total number of chunks in the file.
    pub total_chunks: u32,
    /// Packed completion bits (`1` = durably written & verified).
    bits: Vec<u8>,
}

impl ChunkBitmap {
    /// Creates an empty bitmap covering `total_chunks`.
    pub fn new(total_chunks: u32) -> RustLinkResult<Self> {
        let total_usize = usize::try_from(total_chunks).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk count exceeds usize")
        })?;
        let byte_len = total_usize
            .checked_add(7)
            .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "bitmap overflow"))?
            / 8;
        Ok(Self {
            total_chunks,
            bits: vec![0u8; byte_len],
        })
    }

    /// Marks chunk `index` as complete.
    pub fn mark_complete(&mut self, index: u32) -> RustLinkResult<()> {
        if index >= self.total_chunks {
            return Err(RustLinkError::new(
                ErrorCode::CorruptedState,
                "chunk index out of bitmap range",
            ));
        }
        let idx = usize::try_from(index).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk index overflow")
        })?;
        self.bits[idx / 8] |= 1u8 << (idx % 8);
        Ok(())
    }

    /// Returns true if chunk `index` is already complete.
    #[must_use]
    pub fn is_complete(&self, index: u32) -> bool {
        if index >= self.total_chunks {
            return false;
        }
        let Ok(idx) = usize::try_from(index) else {
            return false;
        };
        (self.bits[idx / 8] & (1u8 << (idx % 8))) != 0
    }

    /// Returns how many chunks have been durably completed.
    #[must_use]
    pub fn completed_count(&self) -> u32 {
        let mut count = 0u32;
        for b in &self.bits {
            count = count.saturating_add(b.count_ones());
        }
        count.min(self.total_chunks)
    }

    /// Returns missing chunk indices up to `limit` for selective retransmission/resume.
    #[must_use]
    pub fn missing_indices(&self, limit: usize) -> Vec<u32> {
        let mut out = Vec::new();
        for i in 0..self.total_chunks {
            if !self.is_complete(i) {
                out.push(i);
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }

    /// Returns true if all chunks are complete.
    #[must_use]
    pub fn is_all_complete(&self) -> bool {
        self.completed_count() == self.total_chunks
    }

    /// Encodes the bitmap with magic header for durable journal persistence.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8usize.saturating_add(self.bits.len()));
        out.extend_from_slice(b"RLBM");
        out.extend_from_slice(&self.total_chunks.to_be_bytes());
        out.extend_from_slice(&self.bits);
        out
    }

    /// Decodes a persisted bitmap, validating magic and exact byte length.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        if bytes.len() < 8 || &bytes[0..4] != b"RLBM" {
            return Err(RustLinkError::new(
                ErrorCode::CorruptedState,
                "invalid chunk bitmap header",
            ));
        }
        let mut count_bytes = [0u8; 4];
        count_bytes.copy_from_slice(&bytes[4..8]);
        let total_chunks = u32::from_be_bytes(count_bytes);
        let expected_bitmap = Self::new(total_chunks)?;
        let expected_len = 8usize
            .checked_add(expected_bitmap.bits.len())
            .ok_or_else(|| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "bitmap len overflow")
            })?;
        if bytes.len() != expected_len {
            return Err(RustLinkError::new(
                ErrorCode::CorruptedState,
                "chunk bitmap length mismatch",
            ));
        }
        Ok(Self {
            total_chunks,
            bits: bytes[8..].to_vec(),
        })
    }
}

/// Abstract storage backend (filesystem on Windows, SAF/MediaStore on Android, in-memory in tests).
pub trait StorageProvider: Send + Sync {
    /// Returns free bytes available at the destination root if detectable.
    fn free_space_bytes(&self) -> Option<u64>;
    /// Returns true if an entry exists at `relative_path`.
    fn exists(&self, relative_path: &SafeRelativePath) -> bool;
    /// Returns true if the target entry is a symbolic link or Windows reparse point.
    fn is_symlink_or_reparse(&self, relative_path: &SafeRelativePath) -> bool;
    /// Atomically promotes a verified staging file to its final safe destination.
    fn finalize_atomic(
        &self,
        transfer_id: &TransferId,
        target: &SafeRelativePath,
        overwrite_existing: bool,
    ) -> RustLinkResult<()>;
}

/// Configurable cleanup rule for abandoned `.rustlink-part` files (never touches user files).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartialCleanupPolicy {
    /// Max age in seconds before an abandoned partial file is eligible for cleanup.
    pub max_age_secs: u64,
    /// Whether cleanup runs automatically on startup.
    pub auto_cleanup: bool,
}

impl Default for PartialCleanupPolicy {
    fn default() -> Self {
        Self {
            max_age_secs: 7 * 24 * 60 * 60,
            auto_cleanup: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_bitmap_roundtrip_and_missing() -> RustLinkResult<()> {
        let mut bm = ChunkBitmap::new(10)?;
        bm.mark_complete(0)?;
        bm.mark_complete(3)?;
        bm.mark_complete(9)?;
        assert_eq!(bm.completed_count(), 3);
        assert_eq!(bm.missing_indices(3), vec![1, 2, 4]);
        let enc = bm.encode();
        assert_eq!(ChunkBitmap::decode(&enc), Ok(bm));
        Ok(())
    }

    #[test]
    fn jail_joins_validated_path() -> RustLinkResult<()> {
        let rel = SafeRelativePath::parse("Docs/report.pdf")?;
        let joined = resolve_in_jail(Path::new("Downloads"), &rel);
        assert_eq!(
            joined,
            Ok(PathBuf::from("Downloads").join("Docs").join("report.pdf"))
        );
        Ok(())
    }
}
