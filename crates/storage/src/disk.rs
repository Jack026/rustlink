//! Real local filesystem storage backend implementing path-jail enforcement, symlink refusal,
//! random-access `.rustlink-part` chunk writes, durable `.rustlink-journal` bitmaps, streaming
//! BLAKE3 verification, and atomic rename with conflict policy (never silently overwrites).

use crate::{
    resolve_in_jail, staging_path_for, ChunkBitmap, PartialCleanupPolicy, StorageProvider,
    JOURNAL_FILE_SUFFIX, PARTIAL_FILE_SUFFIX,
};
use rustlink_core::{
    resolve_conflict, ConflictDecision, ConflictPolicy, ErrorCode, RustLinkError, RustLinkResult,
    SafeRelativePath, TransferId,
};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Validated local file entry collected for a multi-file or folder batch transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchSourceItem {
    /// Local filesystem path to read bytes from.
    pub disk_path: PathBuf,
    /// Validated safe relative path preserving folder hierarchy for the receiver.
    pub relative_path: SafeRelativePath,
    /// File length in bytes.
    pub size_bytes: u64,
}

fn is_internal_sidecar_name(name: &str) -> bool {
    name.ends_with(PARTIAL_FILE_SUFFIX) || name.ends_with(JOURNAL_FILE_SUFFIX)
}

fn push_unique_batch_item(
    out: &mut Vec<BatchSourceItem>,
    seen: &mut HashSet<(PathBuf, String)>,
    disk_path: PathBuf,
    relative_path: SafeRelativePath,
    size_bytes: u64,
) {
    let canonical = fs::canonicalize(&disk_path).unwrap_or_else(|_| disk_path.clone());
    let key = (canonical, relative_path.as_unix_string());
    if seen.insert(key) {
        out.push(BatchSourceItem {
            disk_path,
            relative_path,
            size_bytes,
        });
    }
}

fn collect_dir_recursive(
    dir: &Path,
    rel_prefix: &str,
    out: &mut Vec<BatchSourceItem>,
    seen: &mut HashSet<(PathBuf, String)>,
) -> RustLinkResult<()> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_str().ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidPath, "non-UTF-8 filename encountered")
        })?;
        entries.push((name_str.to_owned(), path));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    for (seg_name, child_path) in entries {
        let meta = fs::symlink_metadata(&child_path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if is_internal_sidecar_name(&seg_name) {
            continue;
        }
        let child_rel = format!("{rel_prefix}/{seg_name}");
        if meta.is_dir() {
            collect_dir_recursive(&child_path, &child_rel, out, seen)?;
        } else if meta.is_file() {
            let relative_path = SafeRelativePath::parse(&child_rel)?;
            push_unique_batch_item(out, seen, child_path, relative_path, meta.len());
        }
    }
    Ok(())
}

/// Collects files and recursively walks directories from `inputs` into deterministic, validated,
/// deduplicated [`BatchSourceItem`] entries while skipping symlinks and RustLink sidecars.
pub fn collect_batch_items(inputs: &[PathBuf]) -> RustLinkResult<Vec<BatchSourceItem>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for input in inputs {
        let meta = fs::symlink_metadata(input)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            let file_name = input
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| RustLinkError::new(ErrorCode::InvalidPath, "invalid file name"))?;
            if is_internal_sidecar_name(file_name) {
                continue;
            }
            let relative_path = SafeRelativePath::parse(file_name)?;
            push_unique_batch_item(
                &mut out,
                &mut seen,
                input.clone(),
                relative_path,
                meta.len(),
            );
        } else if meta.is_dir() {
            let root_name = input
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| {
                    fs::canonicalize(input).ok().and_then(|canon| {
                        canon
                            .file_name()
                            .and_then(|s| s.to_str())
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                    })
                })
                .unwrap_or_else(|| "SharedFolder".to_owned());
            let validated_root = SafeRelativePath::parse(&root_name)?;
            collect_dir_recursive(input, &validated_root.as_unix_string(), &mut out, &mut seen)?;
        }
    }
    Ok(out)
}

/// Disk-backed storage rooted inside a single validated destination directory.
#[derive(Debug, Clone)]
pub struct LocalDiskStorage {
    root: PathBuf,
}

impl LocalDiskStorage {
    /// Creates or opens `root` as the transfer destination jail.
    pub fn open(root: impl Into<PathBuf>) -> RustLinkResult<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    /// Returns the destination root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves `rel` inside the destination root and checks that no existing parent/leaf is a
    /// symbolic link or Windows reparse point.
    pub fn safe_target_path(&self, rel: &SafeRelativePath) -> RustLinkResult<PathBuf> {
        let mut cursor = self.root.clone();
        for seg in rel.segments() {
            cursor.push(seg);
            if let Ok(meta) = fs::symlink_metadata(&cursor) {
                if meta.file_type().is_symlink() {
                    return Err(RustLinkError::new(
                        ErrorCode::SymlinkRejected,
                        "destination contains a symbolic link or reparse point",
                    ));
                }
            }
        }
        resolve_in_jail(&self.root, rel)
    }

    /// Returns the journal sidecar path for a staged transfer.
    #[must_use]
    pub fn journal_path_for(&self, final_path: &Path, transfer_id: &TransferId) -> PathBuf {
        let staged = staging_path_for(final_path, transfer_id);
        let name = staged
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("transfer");
        let jname = format!("{name}.{}", JOURNAL_FILE_SUFFIX.trim_start_matches('.'));
        staged.with_file_name(jname)
    }

    /// Loads a persisted [`ChunkBitmap`] for `transfer_id` if a valid journal exists.
    pub fn load_journal(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
        expected_chunks: u32,
    ) -> RustLinkResult<ChunkBitmap> {
        let final_path = self.safe_target_path(rel)?;
        let jpath = self.journal_path_for(&final_path, transfer_id);
        if !jpath.exists() {
            return ChunkBitmap::new(expected_chunks);
        }
        let bytes = fs::read(&jpath)?;
        let bm = ChunkBitmap::decode(&bytes)?;
        if bm.total_chunks != expected_chunks {
            return Err(RustLinkError::new(
                ErrorCode::CorruptedState,
                "existing journal chunk count does not match transfer offer",
            ));
        }
        Ok(bm)
    }

    /// Atomically persists a [`ChunkBitmap`] journal (write temp + rename).
    pub fn save_journal(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
        bitmap: &ChunkBitmap,
    ) -> RustLinkResult<()> {
        let final_path = self.safe_target_path(rel)?;
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let jpath = self.journal_path_for(&final_path, transfer_id);
        let tmp = jpath.with_extension("tmp");
        let mut f = File::create(&tmp)?;
        f.write_all(&bitmap.encode())?;
        f.sync_data()?;
        drop(f);
        fs::rename(&tmp, &jpath)?;
        Ok(())
    }

    /// Returns the validated staging file path for `transfer_id` inside the destination jail,
    /// ensuring parent directories exist.
    pub fn ensure_staged_path(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
    ) -> RustLinkResult<PathBuf> {
        let final_path = self.safe_target_path(rel)?;
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(staging_path_for(&final_path, transfer_id))
    }

    /// Opens a persistent single-handle staging writer preallocated to `total_size`, eliminating
    /// per-chunk `open`/`stat`/`close` syscalls and metadata fragmentation.
    pub fn open_staged_writer(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
        total_size: u64,
    ) -> RustLinkResult<StagedFileWriter> {
        let final_path = self.safe_target_path(rel)?;
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let staged = staging_path_for(&final_path, transfer_id);
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&staged)?;
        if file.metadata()?.len() != total_size {
            file.set_len(total_size)?;
        }
        Ok(StagedFileWriter {
            file,
            total_size,
            cursor: 0,
        })
    }

    /// Finalizes a staged file using a caller-verified streaming BLAKE3 digest (skips redundant
    /// full-file disk re-read when all chunks were received & hashed sequentially in order).
    pub fn finalize_already_verified(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
        policy: ConflictPolicy,
        explicit_rename: Option<&str>,
    ) -> RustLinkResult<Option<PathBuf>> {
        let final_path = self.safe_target_path(rel)?;
        let staged = staging_path_for(&final_path, transfer_id);
        let jpath = self.journal_path_for(&final_path, transfer_id);

        if !staged.exists() {
            if let Some(parent) = final_path.parent() {
                fs::create_dir_all(parent)?;
            }
            File::create(&staged)?;
        }

        let parent = final_path.parent().unwrap_or(&self.root);
        let orig_name = rel.file_name().unwrap_or("file");
        let resolved = resolve_conflict(orig_name, policy, explicit_rename, |name| {
            parent.join(name).exists()
        });

        let target = match resolved.decision {
            ConflictDecision::Skip => {
                let _ = fs::remove_file(&staged);
                let _ = fs::remove_file(&jpath);
                return Ok(None);
            }
            ConflictDecision::NeedsUserPrompt => {
                return Err(RustLinkError::new(
                    ErrorCode::DuplicateFilename,
                    "destination file exists and requires conflict decision",
                ));
            }
            ConflictDecision::Write {
                file_name,
                overwrite_existing,
            } => {
                let dest = parent.join(file_name);
                if overwrite_existing && dest.exists() {
                    fs::remove_file(&dest)?;
                }
                dest
            }
        };

        fs::rename(&staged, &target)?;
        let _ = fs::remove_file(&jpath);
        Ok(Some(target))
    }

    /// Writes a verified chunk to its exact offset in the `.rustlink-part` staging file.
    pub fn write_staged_chunk(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
        total_size: u64,
        offset: u64,
        data: &[u8],
    ) -> RustLinkResult<()> {
        let end = offset
            .checked_add(u64::try_from(data.len()).map_err(|_| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk len overflow")
            })?)
            .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "offset overflow"))?;
        if end > total_size {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "chunk extends past declared file size",
            ));
        }
        let final_path = self.safe_target_path(rel)?;
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let staged = staging_path_for(&final_path, transfer_id);
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&staged)?;
        if f.metadata()?.len() != total_size {
            f.set_len(total_size)?;
        }
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(data)?;
        Ok(())
    }

    /// Computes the BLAKE3 digest of the staged file in bounded 1 MiB streaming reads.
    pub fn hash_staged_file(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
    ) -> RustLinkResult<[u8; 32]> {
        let final_path = self.safe_target_path(rel)?;
        let staged = staging_path_for(&final_path, transfer_id);
        let mut f = File::open(&staged)?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(*hasher.finalize().as_bytes())
    }

    /// Verifies and promotes the staged file using [`ConflictPolicy`], removing the journal sidecar.
    /// Returns the final written path on disk, or `None` when skipped by conflict policy.
    pub fn finalize_with_policy(
        &self,
        rel: &SafeRelativePath,
        transfer_id: &TransferId,
        expected_blake3: &[u8; 32],
        policy: ConflictPolicy,
        explicit_rename: Option<&str>,
    ) -> RustLinkResult<Option<PathBuf>> {
        let final_path = self.safe_target_path(rel)?;
        let staged = staging_path_for(&final_path, transfer_id);
        let jpath = self.journal_path_for(&final_path, transfer_id);

        if !staged.exists() {
            // Handle 0-byte empty file cleanly.
            if let Some(parent) = final_path.parent() {
                fs::create_dir_all(parent)?;
            }
            File::create(&staged)?;
        }

        let actual_hash = self.hash_staged_file(rel, transfer_id)?;
        if &actual_hash != expected_blake3 {
            return Err(RustLinkError::new(
                ErrorCode::IntegrityFailed,
                "final BLAKE3 verification failed; partial file preserved for recovery",
            ));
        }

        let parent = final_path.parent().unwrap_or(&self.root);
        let orig_name = rel.file_name().unwrap_or("file");
        let resolved = resolve_conflict(orig_name, policy, explicit_rename, |name| {
            parent.join(name).exists()
        });

        let target = match resolved.decision {
            ConflictDecision::Skip => {
                let _ = fs::remove_file(&staged);
                let _ = fs::remove_file(&jpath);
                return Ok(None);
            }
            ConflictDecision::NeedsUserPrompt => {
                return Err(RustLinkError::new(
                    ErrorCode::DuplicateFilename,
                    "destination file exists and requires conflict decision",
                ));
            }
            ConflictDecision::Write {
                file_name,
                overwrite_existing,
            } => {
                let dest = parent.join(file_name);
                if overwrite_existing && dest.exists() {
                    fs::remove_file(&dest)?;
                }
                dest
            }
        };

        fs::rename(&staged, &target)?;
        let _ = fs::remove_file(&jpath);
        Ok(Some(target))
    }

    /// Removes abandoned `.rustlink-part` / `.rustlink-journal` files older than `policy.max_age_secs`.
    /// Never touches unrelated user files.
    pub fn cleanup_abandoned_partials(
        &self,
        policy: PartialCleanupPolicy,
    ) -> RustLinkResult<usize> {
        if !policy.auto_cleanup {
            return Ok(0);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut removed = 0usize;
        let part_tag = PARTIAL_FILE_SUFFIX.trim_start_matches('.');
        let journal_tag = JOURNAL_FILE_SUFFIX.trim_start_matches('.');
        cleanup_dir_recursive(
            &self.root,
            part_tag,
            journal_tag,
            now,
            policy.max_age_secs,
            &mut removed,
        )?;
        Ok(removed)
    }
}

fn cleanup_dir_recursive(
    dir: &Path,
    part_tag: &str,
    journal_tag: &str,
    now_secs: u64,
    max_age_secs: u64,
    removed: &mut usize,
) -> RustLinkResult<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            cleanup_dir_recursive(
                &path,
                part_tag,
                journal_tag,
                now_secs,
                max_age_secs,
                removed,
            )?;
            continue;
        }
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.ends_with(part_tag) || name.ends_with(journal_tag) {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(now_secs);
            if now_secs.saturating_sub(modified) >= max_age_secs && fs::remove_file(&path).is_ok() {
                *removed = removed.saturating_add(1);
            }
        }
    }
    Ok(())
}

/// Persistent staging file handle avoiding per-chunk `open`/`stat`/`seek`/`close` overhead.
pub struct StagedFileWriter {
    file: File,
    total_size: u64,
    cursor: u64,
}

impl StagedFileWriter {
    /// Writes `data` at `offset`, skipping `seek` when streaming sequentially.
    pub fn write_at(&mut self, offset: u64, data: &[u8]) -> RustLinkResult<()> {
        let len_u64 = u64::try_from(data.len())
            .map_err(|_| RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk len overflow"))?;
        let end = offset
            .checked_add(len_u64)
            .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "offset overflow"))?;
        if end > self.total_size {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "chunk extends past declared file size",
            ));
        }
        if offset != self.cursor {
            self.file.seek(SeekFrom::Start(offset))?;
        }
        self.file.write_all(data)?;
        self.cursor = end;
        Ok(())
    }

    /// Flushes OS userspace buffers without waiting for an extra full-file re-read.
    pub fn flush(&mut self) -> RustLinkResult<()> {
        self.file.flush()?;
        Ok(())
    }
}

impl StorageProvider for LocalDiskStorage {
    fn free_space_bytes(&self) -> Option<u64> {
        None
    }

    fn exists(&self, relative_path: &SafeRelativePath) -> bool {
        self.safe_target_path(relative_path)
            .map(|p| p.exists())
            .unwrap_or(false)
    }

    fn is_symlink_or_reparse(&self, relative_path: &SafeRelativePath) -> bool {
        self.safe_target_path(relative_path).is_err()
    }

    fn finalize_atomic(
        &self,
        transfer_id: &TransferId,
        target: &SafeRelativePath,
        overwrite_existing: bool,
    ) -> RustLinkResult<()> {
        let hash = self.hash_staged_file(target, transfer_id)?;
        let policy = if overwrite_existing {
            ConflictPolicy::Overwrite
        } else {
            ConflictPolicy::KeepBoth
        };
        let _ = self.finalize_with_policy(target, transfer_id, &hash, policy, None)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_write_journal_hash_and_keep_both_finalize() -> RustLinkResult<()> {
        let dir =
            std::env::temp_dir().join(format!("rustlink-storage-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = LocalDiskStorage::open(&dir)?;
        let rel = SafeRelativePath::parse("nested/hello.txt")?;
        let tid = TransferId::from_bytes([0x5a; 16]);
        let payload = b"rustlink real disk staging check";
        let expected = *blake3::hash(payload).as_bytes();

        // Pre-create colliding file to prove we never silently overwrite.
        let existing_path = dir.join("nested").join("hello.txt");
        fs::create_dir_all(existing_path.parent().unwrap_or(&dir))?;
        fs::write(&existing_path, b"original-content")?;

        let mut bm = ChunkBitmap::new(1)?;
        store.write_staged_chunk(&rel, &tid, payload.len() as u64, 0, payload)?;
        bm.mark_complete(0)?;
        store.save_journal(&rel, &tid, &bm)?;
        let loaded = store.load_journal(&rel, &tid, 1)?;
        assert!(loaded.is_all_complete());

        let written =
            store.finalize_with_policy(&rel, &tid, &expected, ConflictPolicy::KeepBoth, None)?;
        assert!(written.is_some());
        if let Some(p) = written {
            assert_ne!(p, existing_path);
            assert_eq!(fs::read(&p)?, payload);
        }
        assert_eq!(fs::read(&existing_path)?, b"original-content");

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn collect_batch_items_walks_sorts_dedups_and_skips_sidecars() -> RustLinkResult<()> {
        let root =
            std::env::temp_dir().join(format!("rustlink-batch-collect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = root.join("Photos");
        let nested = folder.join("2026");
        let empty_dir = folder.join("Empty");
        fs::create_dir_all(&nested)?;
        fs::create_dir_all(&empty_dir)?;

        let top_file = root.join("readme.txt");
        let f_b = folder.join("b.txt");
        let f_a = folder.join("a.txt");
        let f_nested = nested.join("pic.jpg");
        let sidecar_part = folder.join("stale.txt.1122.rustlink-part");
        let sidecar_journal = nested.join("stale.txt.1122.rustlink-part.rustlink-journal");

        fs::write(&top_file, b"hello")?;
        fs::write(&f_b, b"bb")?;
        fs::write(&f_a, b"a")?;
        fs::write(&f_nested, b"jpgdata")?;
        fs::write(&sidecar_part, b"ignore")?;
        fs::write(&sidecar_journal, b"ignore")?;

        // Pass duplicate top_file and empty_dir; verify deterministic order, dedup, and sidecar skip.
        let items = collect_batch_items(&[top_file.clone(), top_file, folder, empty_dir])?;

        let rels: Vec<String> = items
            .iter()
            .map(|i| i.relative_path.as_unix_string())
            .collect();
        assert_eq!(
            rels,
            vec![
                "readme.txt".to_owned(),
                "Photos/2026/pic.jpg".to_owned(),
                "Photos/a.txt".to_owned(),
                "Photos/b.txt".to_owned(),
            ]
        );
        assert_eq!(items[0].size_bytes, 5);
        assert_eq!(items[1].size_bytes, 7);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn collect_batch_items_handles_dot_root_canonical_fallback() -> RustLinkResult<()> {
        let root = std::env::temp_dir().join(format!("rustlink-batch-dot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        fs::write(root.join("note.txt"), b"ok")?;

        // Simulate a path with `.` tail where Path::file_name() is None.
        let dot_path = root.join(".");
        let items = collect_batch_items(&[dot_path])?;
        assert_eq!(items.len(), 1);
        let expected_prefix = root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("SharedFolder");
        assert_eq!(
            items[0].relative_path.as_unix_string(),
            format!("{expected_prefix}/note.txt")
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
