//! High-throughput full-duplex pipelined streaming file transfer engine (sender & receiver) over
//! any authenticated async bidirectional stream (QUIC bi-stream or TCP+TLS 1.3 stream).
//!
//! Speed architecture:
//! - Single-pass streaming on both sender and receiver (incremental BLAKE3; zero redundant full-file
//!   pre-read or post-receive disk re-read when chunks arrive sequentially).
//! - Full-duplex pipelining (`IN_FLIGHT_WINDOW = 8`) over `tokio::io::split` so sender never stalls
//!   per RTT waiting for `ChunkAck`.
//! - Zero-extra-copy wire framing: raw file bytes read directly into `[FrameHeader(20) | ChunkHdr(68) | data]`
//!   reusable scratch buffers (eliminates `raw.to_vec()` and double allocations on uncompressed paths).
//! - Persistent `StagedFileWriter` on a dedicated disk I/O thread with double-buffered recycling and
//!   periodic atomic journal checkpoints (every 16 chunks / 500 ms + unconditionally on error/cancel).
//! - 100% wire-compatible with `RSLK` v1.0 frames and strict bounded memory regardless of file size.

use crate::{
    chunk_count_for_file, send_file_striped_tcp_with_progress, ApprovedBatches, StripedTarget,
    TransferState, MIN_STRIPE_FILE_BYTES,
};
use rustlink_compression::{
    decide_compression, zstd_compress_if_smaller, zstd_decompress_bounded, DecompressionLimits,
};
use rustlink_core::{
    CapabilityFlags, ConflictPolicy, DeviceId, ErrorCode, FileKind, RustLinkError, RustLinkResult,
    SafeRelativePath, TransferId,
};
use rustlink_protocol::{
    BatchAcceptMsg, BatchOfferItem, BatchOfferMsg, ChunkAckMsg, Frame, FrameFlags, FrameHeader,
    FrameType, TransferAcceptMsg, TransferCompleteMsg, TransferOfferMsg, FRAME_HEADER_LEN,
    MAX_BATCH_ITEMS,
};
use rustlink_storage::{BatchSourceItem, ChunkBitmap, LocalDiskStorage};
use rustlink_transport::{read_frame, read_frame_into, write_frame, write_raw_frame};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Instant, UNIX_EPOCH};
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use tokio::sync::{mpsc, Semaphore};

/// Fixed byte prefix of a `ChunkData` payload before raw/compressed data bytes.
const CHUNK_MSG_PREFIX_LEN: usize = 68;
/// Total header bytes ahead of chunk payload in a contiguous wire frame (`20 + 68`).
const WIRE_CHUNK_OFFSET: usize = FRAME_HEADER_LEN + CHUNK_MSG_PREFIX_LEN;
/// Maximum unacknowledged chunks in flight (caps RAM while keeping high-BDP Wi-Fi/LAN saturated).
const IN_FLIGHT_WINDOW: usize = 8;
/// Atomic journal checkpoint cadence (chunks) — eliminates per-chunk fsync barrier stalls while
/// preserving crash resumability.
const JOURNAL_CHECKPOINT_CHUNKS: u32 = 16;

/// Real-time progress snapshot emitted during live transfers.
#[derive(Debug, Clone)]
pub struct TransferProgress {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Relative path / display name.
    pub relative_path: String,
    /// Total file size in bytes.
    pub total_bytes: u64,
    /// Verified bytes transferred so far.
    pub transferred_bytes: u64,
    /// Average bytes/sec across this session.
    pub avg_speed_bps: u64,
    /// Current state.
    pub state: TransferState,
}

/// Summary returned after a completed transfer.
#[derive(Debug, Clone)]
pub struct TransferOutcome {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Total verified bytes.
    pub total_bytes: u64,
    /// Verified full-file BLAKE3 hex digest.
    pub blake3_hex: String,
    /// Final destination path (receiver only).
    pub saved_path: Option<PathBuf>,
    /// Elapsed transfer duration in milliseconds.
    pub elapsed_ms: u64,
    /// Bytes saved by adaptive Zstd compression.
    pub bytes_saved_by_compression: u64,
}

/// Real-time aggregate progress snapshot emitted during a batch transfer.
#[derive(Debug, Clone)]
pub struct BatchProgress {
    /// Batch identifier.
    pub batch_id: TransferId,
    /// Zero-based index of the active item inside the batch.
    pub current_index: usize,
    /// Total number of items in the batch.
    pub total_items: usize,
    /// Relative path of the currently transferring item.
    pub current_relative_path: String,
    /// Total declared bytes across all items in the batch.
    pub total_bytes: u64,
    /// Verified bytes transferred so far across the entire batch.
    pub transferred_bytes: u64,
    /// Aggregate average bytes/sec across the batch.
    pub avg_speed_bps: u64,
    /// Current transfer state.
    pub state: TransferState,
}

/// Summary returned after a batch transfer finishes, cancels, or encounters a mid-batch failure.
#[derive(Debug, Clone)]
pub struct BatchOutcome {
    /// Batch identifier.
    pub batch_id: TransferId,
    /// Count of items completed and verified cleanly.
    pub completed_items: usize,
    /// Zero-based index of the first item that failed or was cancelled, if any.
    pub failed_index: Option<usize>,
    /// Total verified bytes transferred across completed items.
    pub total_bytes_transferred: u64,
    /// Elapsed wall-clock time in milliseconds.
    pub elapsed_ms: u64,
    /// Final saved paths for completed items (populated on receiver).
    pub saved_paths: Vec<PathBuf>,
    /// Failure/cancellation error when `failed_index.is_some()`.
    pub error: Option<RustLinkError>,
}

/// Target payload cap when packing sequential `BatchOfferMsg` sub-batches (leaves safe headroom
/// below `MAX_CONTROL_FRAME_BYTES`).
const MAX_BATCH_OFFER_PACK_BYTES: usize = 900 * 1024;

fn to_hex(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        use core::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Picks a fast bounded chunk size matched to file size (minimizes overhead on large files while
/// keeping small files responsive).
const fn pick_fast_chunk_size(file_size: u64) -> usize {
    if file_size >= 32 * 1024 * 1024 {
        2 * 1024 * 1024
    } else if file_size >= 4 * 1024 * 1024 {
        1024 * 1024
    } else {
        256 * 1024
    }
}

fn calc_avg_speed_bps(bytes: u64, started: &Instant) -> u64 {
    let elapsed_ms = u64::try_from(started.elapsed().as_millis())
        .unwrap_or(1)
        .max(1);
    bytes
        .saturating_mul(1000)
        .checked_div(elapsed_ms)
        .unwrap_or(0)
}

/// Encodes `FrameHeader` + `ChunkDataMsg` fixed prefix into `buf[0..WIRE_CHUNK_OFFSET]`.
#[allow(clippy::too_many_arguments)]
fn encode_chunk_wire_header(
    buf: &mut [u8],
    stream_id: u64,
    flags: FrameFlags,
    transfer_id: TransferId,
    chunk_index: u32,
    offset: u64,
    uncompressed_len: u32,
    chunk_blake3: &[u8; 32],
    data_len: usize,
) -> RustLinkResult<()> {
    let payload_len = u32::try_from(CHUNK_MSG_PREFIX_LEN.saturating_add(data_len))
        .map_err(|_| RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk payload overflow"))?;
    let fhdr = FrameHeader {
        version: rustlink_core::PROTOCOL_VERSION_CURRENT,
        frame_type: FrameType::ChunkData,
        flags,
        stream_id,
        payload_len,
    }
    .encode();
    buf[0..FRAME_HEADER_LEN].copy_from_slice(&fhdr);
    let p = &mut buf[FRAME_HEADER_LEN..WIRE_CHUNK_OFFSET];
    p[0..16].copy_from_slice(transfer_id.as_bytes());
    p[16..20].copy_from_slice(&chunk_index.to_be_bytes());
    p[20..28].copy_from_slice(&offset.to_be_bytes());
    p[28..32].copy_from_slice(&uncompressed_len.to_be_bytes());
    p[32..64].copy_from_slice(chunk_blake3);
    let data_len_u32 = u32::try_from(data_len).map_err(|_| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk data len overflow")
    })?;
    p[64..68].copy_from_slice(&data_len_u32.to_be_bytes());
    Ok(())
}

/// Computes BLAKE3 digest of a file in bounded 1 MiB streaming reads (never loads full file into RAM).
pub async fn hash_file_streaming(path: &Path) -> RustLinkResult<(u64, Option<i64>, [u8; 32])> {
    let meta = tokio::fs::metadata(path).await?;
    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    let mut file = File::open(path).await?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok((size, mtime, *hasher.finalize().as_bytes()))
}

struct PreparedChunk {
    buf: Vec<u8>,
    wire_len: usize,
    raw_len: u64,
    saved_bytes: u64,
    is_last: bool,
}

/// Sends a single local file over an already-authenticated stream using single-pass streaming
/// BLAKE3, full-duplex pipelining (`IN_FLIGHT_WINDOW = 8`), zero-extra-copy framing, and
/// adaptive Zstd compression.
#[allow(clippy::too_many_arguments)]
pub async fn send_file_stream<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    transfer_id: TransferId,
    source_path: &Path,
    relative_path: SafeRelativePath,
    stream_id: u64,
    enable_compression: bool,
    cancel_flag: Option<&AtomicBool>,
    mut on_progress: impl FnMut(TransferProgress),
) -> RustLinkResult<TransferOutcome> {
    let started = Instant::now();
    let meta = tokio::fs::metadata(source_path).await?;
    let size_bytes = meta.len();
    let modified_unix_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());

    let chunk_size = pick_fast_chunk_size(size_bytes);
    let chunk_size_u32 = u32::try_from(chunk_size)
        .map_err(|_| RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk size exceeds u32"))?;
    let total_chunks = chunk_count_for_file(size_bytes, chunk_size)?;
    let file_kind = FileKind::from_file_name(relative_path.file_name().unwrap_or("file"));

    // Single-pass optimization: declare `has_file_blake3: false` and stream the verified full-file
    // BLAKE3 digest in `TransferCompleteMsg` so we read the disk ONCE instead of twice.
    let offer = TransferOfferMsg {
        transfer_id,
        relative_path: relative_path.clone(),
        size_bytes,
        modified_unix_secs,
        chunk_size_bytes: chunk_size_u32,
        file_blake3: [0u8; 32],
        has_file_blake3: false,
    };
    write_frame(
        stream,
        &Frame::new(
            FrameType::TransferOffer,
            FrameFlags::default(),
            stream_id,
            offer.encode()?,
        )?,
    )
    .await?;

    let accept_frame = read_frame(stream).await?;
    if accept_frame.header.frame_type == FrameType::TransferReject {
        return Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "receiver declined the transfer offer",
        ));
    }
    if accept_frame.header.frame_type != FrameType::TransferAccept {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "expected TransferAccept response",
        ));
    }
    let accept = TransferAcceptMsg::decode(&accept_frame.payload)?;
    if !accept.accepted {
        return Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            if accept.reason.is_empty() {
                "transfer rejected by peer".to_owned()
            } else {
                accept.reason
            },
        ));
    }

    let resume_bm = if accept.resume_bitmap.is_empty() {
        ChunkBitmap::new(total_chunks)?
    } else {
        ChunkBitmap::decode(&accept.resume_bitmap)?
    };
    let mut skipped_bytes = 0u64;
    let mut chunks_to_send = 0u32;
    for idx in 0..total_chunks {
        let offset = u64::from(idx).saturating_mul(u64::from(chunk_size_u32));
        let expected_len = size_bytes
            .saturating_sub(offset)
            .min(u64::from(chunk_size_u32));
        if resume_bm.is_complete(idx) {
            skipped_bytes = skipped_bytes.saturating_add(expected_len);
        } else {
            chunks_to_send = chunks_to_send.saturating_add(1);
        }
    }

    // Background synchronous disk reader + BLAKE3 + optional Zstd producer overlapping 100% with
    // network encryption & transmission using 4 recycled zero-extra-copy wire buffers.
    let (chunk_tx, mut chunk_rx) = mpsc::channel::<RustLinkResult<PreparedChunk>>(4);
    let (recycle_tx, recycle_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
    let prealloc_len = WIRE_CHUNK_OFFSET.saturating_add(chunk_size);
    for _ in 0..4 {
        let _ = recycle_tx.send(vec![0u8; prealloc_len]);
    }
    let src_owned = source_path.to_path_buf();
    let bm_clone = resume_bm;
    let recycle_tx_skip = recycle_tx.clone();
    let reader_handle = tokio::task::spawn_blocking(move || -> RustLinkResult<[u8; 32]> {
        let mut file = std::fs::File::open(&src_owned)?;
        let mut file_hasher = blake3::Hasher::new();
        let mut cursor = 0u64;
        let mut sent_idx = 0u32;
        for idx in 0..total_chunks {
            let offset = u64::from(idx).saturating_mul(u64::from(chunk_size_u32));
            let expected_len = size_bytes
                .saturating_sub(offset)
                .min(u64::from(chunk_size_u32));
            let read_len = usize::try_from(expected_len).map_err(|_| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk len overflow")
            })?;
            let mut buf = recycle_rx
                .try_recv()
                .unwrap_or_else(|_| vec![0u8; prealloc_len]);
            let needed = WIRE_CHUNK_OFFSET.saturating_add(read_len);
            if buf.len() < needed {
                buf.resize(needed, 0);
            }
            if offset != cursor {
                file.seek(SeekFrom::Start(offset))?;
            }
            file.read_exact(&mut buf[WIRE_CHUNK_OFFSET..needed])?;
            cursor = offset.saturating_add(expected_len);

            // Feed every chunk (even skipped resumed ones) into full-file BLAKE3 sequentially.
            let chunk_hash = *blake3::hash(&buf[WIRE_CHUNK_OFFSET..needed]).as_bytes();
            file_hasher.update(&buf[WIRE_CHUNK_OFFSET..needed]);

            if bm_clone.is_complete(idx) {
                let _ = recycle_tx_skip.try_send(buf);
                continue;
            }
            sent_idx = sent_idx.saturating_add(1);
            let is_last = sent_idx == chunks_to_send;

            let (flags, wire_len, saved_bytes) = if enable_compression {
                let decision = decide_compression(file_kind, read_len, 25, 100);
                if decision.enable {
                    if let Some(comp) =
                        zstd_compress_if_smaller(&buf[WIRE_CHUNK_OFFSET..needed], decision.level)
                    {
                        let saved = u64::try_from(read_len.saturating_sub(comp.len())).unwrap_or(0);
                        let clen = comp.len();
                        let total_w = WIRE_CHUNK_OFFSET.saturating_add(clen);
                        if buf.len() < total_w {
                            buf.resize(total_w, 0);
                        }
                        buf[WIRE_CHUNK_OFFSET..total_w].copy_from_slice(&comp);
                        encode_chunk_wire_header(
                            &mut buf,
                            stream_id,
                            FrameFlags(FrameFlags::COMPRESSED),
                            transfer_id,
                            idx,
                            offset,
                            u32::try_from(read_len).unwrap_or(0),
                            &chunk_hash,
                            clen,
                        )?;
                        (FrameFlags(FrameFlags::COMPRESSED), total_w, saved)
                    } else {
                        encode_chunk_wire_header(
                            &mut buf,
                            stream_id,
                            FrameFlags::default(),
                            transfer_id,
                            idx,
                            offset,
                            u32::try_from(read_len).unwrap_or(0),
                            &chunk_hash,
                            read_len,
                        )?;
                        (FrameFlags::default(), needed, 0)
                    }
                } else {
                    encode_chunk_wire_header(
                        &mut buf,
                        stream_id,
                        FrameFlags::default(),
                        transfer_id,
                        idx,
                        offset,
                        u32::try_from(read_len).unwrap_or(0),
                        &chunk_hash,
                        read_len,
                    )?;
                    (FrameFlags::default(), needed, 0)
                }
            } else {
                encode_chunk_wire_header(
                    &mut buf,
                    stream_id,
                    FrameFlags::default(),
                    transfer_id,
                    idx,
                    offset,
                    u32::try_from(read_len).unwrap_or(0),
                    &chunk_hash,
                    read_len,
                )?;
                (FrameFlags::default(), needed, 0)
            };
            let _ = flags;
            if chunk_tx
                .blocking_send(Ok(PreparedChunk {
                    buf,
                    wire_len,
                    raw_len: expected_len,
                    saved_bytes,
                    is_last,
                }))
                .is_err()
            {
                break;
            }
        }
        Ok(*file_hasher.finalize().as_bytes())
    });

    // Wait-free pipelined send/ack loop sharing a bounded window semaphore.
    let (mut reader, mut writer) = tokio::io::split(stream);
    let window = Arc::new(Semaphore::new(IN_FLIGHT_WINDOW));
    let win_send = window.clone();
    let rel_str = relative_path.as_unix_string();
    let (prog_tx, mut prog_rx) = mpsc::channel::<u64>(64);

    let send_fut = async move {
        let mut bytes_saved = 0u64;
        let mut written_count = 0u32;
        while let Some(item) = chunk_rx.recv().await {
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                return Err(RustLinkError::new(
                    ErrorCode::TransferInterrupted,
                    "transfer cancelled by sender",
                ));
            }
            let chunk = item?;
            let permit = win_send.acquire().await.map_err(|_| {
                RustLinkError::new(ErrorCode::TransferInterrupted, "pipeline window closed")
            })?;
            permit.forget();
            written_count = written_count.saturating_add(1);
            let flush = chunk.is_last || written_count.is_multiple_of(2);
            write_raw_frame(&mut writer, &chunk.buf[..chunk.wire_len], flush).await?;
            bytes_saved = bytes_saved.saturating_add(chunk.saved_bytes);
            // Return buffer to producer pool for zero-allocation reuse across the whole file.
            let _ = recycle_tx.try_send(chunk.buf);
            let _ = prog_tx.try_send(chunk.raw_len);
        }
        drop(prog_tx);
        Ok::<(tokio::io::WriteHalf<&mut S>, u64), RustLinkError>((writer, bytes_saved))
    };

    let win_ack = window;
    let ack_fut = async move {
        let mut ack_buf = Vec::with_capacity(32);
        let mut acked = 0u32;
        let mut done_bytes = skipped_bytes;
        while acked < chunks_to_send {
            let hdr = read_frame_into(&mut reader, &mut ack_buf).await?;
            if hdr.frame_type != FrameType::ChunkAck {
                return Err(RustLinkError::new(
                    ErrorCode::MalformedFrame,
                    "expected ChunkAck",
                ));
            }
            let ack = ChunkAckMsg::decode(&ack_buf)?;
            if !ack.ok {
                return Err(RustLinkError::new(
                    ErrorCode::IntegrityFailed,
                    format!("receiver rejected chunk {}", ack.chunk_index),
                ));
            }
            win_ack.add_permits(1);
            acked = acked.saturating_add(1);
            // Drain any progress ticks without blocking the ACK reader.
            while let Ok(b) = prog_rx.try_recv() {
                done_bytes = done_bytes.saturating_add(b);
            }
            if acked == chunks_to_send || acked.is_multiple_of(2) {
                let done = done_bytes.min(size_bytes);
                let avg_speed_bps = calc_avg_speed_bps(done, &started);
                on_progress(TransferProgress {
                    transfer_id,
                    relative_path: rel_str.clone(),
                    total_bytes: size_bytes,
                    transferred_bytes: done,
                    avg_speed_bps,
                    state: TransferState::Running,
                });
            }
        }
        Ok::<tokio::io::ReadHalf<&mut S>, RustLinkError>(reader)
    };

    let ((mut writer, bytes_saved), mut reader) = tokio::try_join!(send_fut, ack_fut)?;
    let file_blake3 = reader_handle.await.map_err(|e| {
        RustLinkError::new(ErrorCode::IoError, format!("reader task failed: {e}"))
    })??;

    // Check source wasn't mutated mid-transfer.
    let post_meta = tokio::fs::metadata(source_path).await?;
    let post_mtime = post_meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    if post_meta.len() != size_bytes || post_mtime != modified_unix_secs {
        return Err(RustLinkError::new(
            ErrorCode::SourceModified,
            "source file changed during transfer",
        ));
    }

    let complete = TransferCompleteMsg {
        transfer_id,
        total_bytes: size_bytes,
        file_blake3,
    };
    let f = Frame::new(
        FrameType::TransferComplete,
        FrameFlags(FrameFlags::END_OF_STREAM),
        stream_id,
        complete.encode().to_vec(),
    )?;
    write_frame(&mut writer, &f).await?;

    let final_ack = read_frame(&mut reader).await?;
    if final_ack.header.frame_type != FrameType::TransferComplete {
        return Err(RustLinkError::new(
            ErrorCode::IntegrityFailed,
            "receiver did not confirm transfer completion",
        ));
    }

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
    Ok(TransferOutcome {
        transfer_id,
        total_bytes: size_bytes,
        blake3_hex: to_hex(&file_blake3),
        saved_path: None,
        elapsed_ms,
        bytes_saved_by_compression: bytes_saved,
    })
}

struct WriteJob {
    chunk_index: u32,
    offset: u64,
    data_start: usize,
    data_len: usize,
    buf: Vec<u8>,
}

/// Parses the 68-byte fixed `ChunkData` prefix strictly without copying the payload slice.
fn parse_chunk_header(
    frame: &[u8],
) -> RustLinkResult<(TransferId, u32, u64, u32, [u8; 32], usize)> {
    if frame.len() < CHUNK_MSG_PREFIX_LEN {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "truncated ChunkData header",
        ));
    }
    let mut tid = [0u8; 16];
    tid.copy_from_slice(&frame[0..16]);
    let mut idx = [0u8; 4];
    idx.copy_from_slice(&frame[16..20]);
    let mut off = [0u8; 8];
    off.copy_from_slice(&frame[20..28]);
    let mut uncomp = [0u8; 4];
    uncomp.copy_from_slice(&frame[28..32]);
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&frame[32..64]);
    let mut dlen = [0u8; 4];
    dlen.copy_from_slice(&frame[64..68]);
    let data_len = usize::try_from(u32::from_be_bytes(dlen)).map_err(|_| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk data len overflow")
    })?;
    if CHUNK_MSG_PREFIX_LEN.saturating_add(data_len) != frame.len() {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "chunk data length mismatch",
        ));
    }
    Ok((
        TransferId::from_bytes(tid),
        u32::from_be_bytes(idx),
        u64::from_be_bytes(off),
        u32::from_be_bytes(uncomp),
        hash,
        data_len,
    ))
}

/// Receives a single file over an authenticated stream using recycled frame buffers, persistent
/// single-handle staging writes overlapped on a background disk thread, incremental full-file
/// BLAKE3 verification (skipping redundant 2nd disk re-read on sequential transfers), and safe
/// conflict resolution.
pub async fn receive_file_stream<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    storage: &LocalDiskStorage,
    conflict_policy: ConflictPolicy,
    approve: impl FnOnce(&TransferOfferMsg) -> bool,
    on_progress: impl FnMut(TransferProgress),
) -> RustLinkResult<TransferOutcome> {
    let offer_frame = read_frame(stream).await?;
    if offer_frame.header.frame_type != FrameType::TransferOffer {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "expected TransferOffer frame",
        ));
    }
    let stream_id = offer_frame.header.stream_id;
    let offer = TransferOfferMsg::decode(&offer_frame.payload)?;
    receive_file_offer_frame(
        stream,
        stream_id,
        offer,
        storage,
        conflict_policy,
        approve,
        on_progress,
    )
    .await
}

/// Receives a single file whose `TransferOffer` frame has already been read and decoded off
/// `stream` with `stream_id`.
pub async fn receive_file_offer_frame<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    stream_id: u64,
    offer: TransferOfferMsg,
    storage: &LocalDiskStorage,
    conflict_policy: ConflictPolicy,
    approve: impl FnOnce(&TransferOfferMsg) -> bool,
    mut on_progress: impl FnMut(TransferProgress),
) -> RustLinkResult<TransferOutcome> {
    let started = Instant::now();

    if !approve(&offer) {
        let rej = TransferAcceptMsg {
            transfer_id: offer.transfer_id,
            accepted: false,
            resume_bitmap: Vec::new(),
            reason: "declined by user".to_owned(),
        };
        write_frame(
            stream,
            &Frame::new(
                FrameType::TransferReject,
                FrameFlags::default(),
                stream_id,
                rej.encode()?,
            )?,
        )
        .await?;
        return Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "incoming transfer declined by user",
        ));
    }

    let total_chunks = chunk_count_for_file(offer.size_bytes, offer.chunk_size_bytes as usize)?;
    let bitmap = storage.load_journal(&offer.relative_path, &offer.transfer_id, total_chunks)?;
    let already_done = bitmap.completed_count();
    let accept = TransferAcceptMsg {
        transfer_id: offer.transfer_id,
        accepted: true,
        resume_bitmap: bitmap.encode(),
        reason: String::new(),
    };
    write_frame(
        stream,
        &Frame::new(
            FrameType::TransferAccept,
            FrameFlags::default(),
            stream_id,
            accept.encode()?,
        )?,
    )
    .await?;

    let missing_count = total_chunks.saturating_sub(already_done);
    let mut transferred_bytes = 0u64;
    for i in 0..total_chunks {
        if bitmap.is_complete(i) {
            let offset = u64::from(i).saturating_mul(u64::from(offer.chunk_size_bytes));
            let expected = offer
                .size_bytes
                .saturating_sub(offset)
                .min(u64::from(offer.chunk_size_bytes));
            transferred_bytes = transferred_bytes.saturating_add(expected);
        }
    }

    // Background disk writer thread holding ONE persistent file handle + incremental full-file
    // BLAKE3 hasher + periodic atomic journal checkpointing + 4-slot buffer recycling pool.
    let (write_tx, mut write_rx) = mpsc::channel::<WriteJob>(4);
    let (w_recycle_tx, w_recycle_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
    let recv_prealloc = CHUNK_MSG_PREFIX_LEN.saturating_add(offer.chunk_size_bytes as usize);
    for _ in 0..4 {
        let _ = w_recycle_tx.send(Vec::with_capacity(recv_prealloc));
    }
    let store_bg = storage.clone();
    let rel_bg = offer.relative_path.clone();
    let tid_bg = offer.transfer_id;
    let total_size_bg = offer.size_bytes;
    let mut bm_bg = bitmap;
    let writer_handle = tokio::task::spawn_blocking(move || -> RustLinkResult<Option<[u8; 32]>> {
        let mut writer = store_bg.open_staged_writer(&rel_bg, &tid_bg, total_size_bg)?;
        let mut file_hasher = blake3::Hasher::new();
        let mut seq_ok = already_done == 0;
        let mut next_offset = 0u64;
        let mut since_journal = 0u32;
        let mut last_journal = Instant::now();
        let mut result: RustLinkResult<()> = Ok(());

        while let Some(job) = write_rx.blocking_recv() {
            let slice = &job.buf[job.data_start..job.data_start.saturating_add(job.data_len)];
            if let Err(e) = writer.write_at(job.offset, slice) {
                result = Err(e);
                break;
            }
            if seq_ok && job.offset == next_offset {
                file_hasher.update(slice);
                next_offset = next_offset.saturating_add(u64::try_from(job.data_len).unwrap_or(0));
            } else {
                seq_ok = false;
            }
            let _ = w_recycle_tx.try_send(job.buf);
            let _ = bm_bg.mark_complete(job.chunk_index);
            since_journal = since_journal.saturating_add(1);
            if since_journal >= JOURNAL_CHECKPOINT_CHUNKS
                || last_journal.elapsed() >= std::time::Duration::from_millis(500)
            {
                let _ = store_bg.save_journal(&rel_bg, &tid_bg, &bm_bg);
                since_journal = 0;
                last_journal = Instant::now();
            }
        }

        if result.is_err() {
            let _ = store_bg.save_journal(&rel_bg, &tid_bg, &bm_bg);
            result?;
        }
        writer.flush()?;
        if seq_ok && next_offset == total_size_bg && bm_bg.is_all_complete() {
            Ok(Some(*file_hasher.finalize().as_bytes()))
        } else {
            let _ = store_bg.save_journal(&rel_bg, &tid_bg, &bm_bg);
            Ok(None)
        }
    });

    let limits = DecompressionLimits::default();
    let mut frame_buf = Vec::with_capacity(recv_prealloc);
    let mut recv_err: Option<RustLinkError> = None;

    for i in 0..missing_count {
        let hdr = match read_frame_into(stream, &mut frame_buf).await {
            Ok(h) => h,
            Err(e) => {
                recv_err = Some(e);
                break;
            }
        };
        if hdr.frame_type != FrameType::ChunkData {
            recv_err = Some(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "expected ChunkData frame",
            ));
            break;
        }
        let (msg_tid, chunk_index, msg_offset, uncompressed_len, chunk_blake3, data_len) =
            match parse_chunk_header(&frame_buf) {
                Ok(parsed) => parsed,
                Err(e) => {
                    recv_err = Some(e);
                    break;
                }
            };
        if msg_tid != offer.transfer_id {
            recv_err = Some(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "chunk transfer_id mismatch",
            ));
            break;
        }
        let job = if hdr.flags.contains(FrameFlags::COMPRESSED) {
            let raw_bytes = match zstd_decompress_bounded(
                &frame_buf[CHUNK_MSG_PREFIX_LEN..],
                uncompressed_len as usize,
                limits,
            ) {
                Ok(b) => b,
                Err(e) => {
                    recv_err = Some(e);
                    break;
                }
            };
            let actual_chunk_hash = *blake3::hash(&raw_bytes).as_bytes();
            if actual_chunk_hash != chunk_blake3 {
                let nack = ChunkAckMsg {
                    transfer_id: offer.transfer_id,
                    chunk_index,
                    ok: false,
                };
                let _ = write_frame(
                    stream,
                    &Frame::new(
                        FrameType::ChunkAck,
                        FrameFlags::default(),
                        stream_id,
                        nack.encode().to_vec(),
                    )?,
                )
                .await;
                recv_err = Some(RustLinkError::new(
                    ErrorCode::IntegrityFailed,
                    format!("chunk {chunk_index} BLAKE3 mismatch"),
                ));
                break;
            }
            let rlen = raw_bytes.len();
            WriteJob {
                chunk_index,
                offset: msg_offset,
                data_start: 0,
                data_len: rlen,
                buf: raw_bytes,
            }
        } else {
            if data_len != uncompressed_len as usize {
                recv_err = Some(RustLinkError::new(
                    ErrorCode::MalformedFrame,
                    "uncompressed chunk length mismatch",
                ));
                break;
            }
            let actual_chunk_hash = *blake3::hash(&frame_buf[CHUNK_MSG_PREFIX_LEN..]).as_bytes();
            if actual_chunk_hash != chunk_blake3 {
                let nack = ChunkAckMsg {
                    transfer_id: offer.transfer_id,
                    chunk_index,
                    ok: false,
                };
                let _ = write_frame(
                    stream,
                    &Frame::new(
                        FrameType::ChunkAck,
                        FrameFlags::default(),
                        stream_id,
                        nack.encode().to_vec(),
                    )?,
                )
                .await;
                recv_err = Some(RustLinkError::new(
                    ErrorCode::IntegrityFailed,
                    format!("chunk {chunk_index} BLAKE3 mismatch"),
                ));
                break;
            }
            // True zero-copy swap: hand `frame_buf` directly to the disk writer thread and grab a
            // warm recycled buffer for the next socket read!
            let next_buf = w_recycle_rx
                .try_recv()
                .unwrap_or_else(|_| Vec::with_capacity(recv_prealloc));
            let owned = core::mem::replace(&mut frame_buf, next_buf);
            WriteJob {
                chunk_index,
                offset: msg_offset,
                data_start: CHUNK_MSG_PREFIX_LEN,
                data_len,
                buf: owned,
            }
        };

        let raw_len = u64::try_from(job.data_len).unwrap_or(0);
        if write_tx.send(job).await.is_err() {
            recv_err = Some(RustLinkError::new(
                ErrorCode::IoError,
                "disk writer terminated unexpectedly",
            ));
            break;
        }

        // Send ChunkAck in compact 41-byte frame; flush every 2nd ACK and on final chunk to avoid
        // starving the sender's pipeline window while cutting flush syscalls in half.
        let ack = ChunkAckMsg {
            transfer_id: offer.transfer_id,
            chunk_index,
            ok: true,
        };
        let mut ack_wire = [0u8; FRAME_HEADER_LEN + 21];
        ack_wire[0..FRAME_HEADER_LEN].copy_from_slice(
            &FrameHeader {
                version: rustlink_core::PROTOCOL_VERSION_CURRENT,
                frame_type: FrameType::ChunkAck,
                flags: FrameFlags::default(),
                stream_id,
                payload_len: 21,
            }
            .encode(),
        );
        ack_wire[FRAME_HEADER_LEN..].copy_from_slice(&ack.encode());
        let sent_num = i.saturating_add(1);
        let flush = sent_num == missing_count || sent_num.is_multiple_of(2);
        write_raw_frame(stream, &ack_wire, flush).await?;

        transferred_bytes = transferred_bytes.saturating_add(raw_len);
        if sent_num == missing_count || sent_num.is_multiple_of(2) {
            let avg_speed_bps = calc_avg_speed_bps(transferred_bytes, &started);
            on_progress(TransferProgress {
                transfer_id: offer.transfer_id,
                relative_path: offer.relative_path.as_unix_string(),
                total_bytes: offer.size_bytes,
                transferred_bytes,
                avg_speed_bps,
                state: TransferState::Running,
            });
        }
    }

    drop(write_tx);
    let bg_hash = writer_handle.await.map_err(|e| {
        RustLinkError::new(ErrorCode::IoError, format!("disk writer join failed: {e}"))
    })??;
    if let Some(e) = recv_err {
        return Err(e);
    }

    let complete_frame = read_frame(stream).await?;
    if complete_frame.header.frame_type != FrameType::TransferComplete {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "expected TransferComplete frame",
        ));
    }
    let complete = TransferCompleteMsg::decode(&complete_frame.payload)?;
    if complete.total_bytes != offer.size_bytes {
        return Err(RustLinkError::new(
            ErrorCode::IntegrityFailed,
            "final byte count mismatch",
        ));
    }

    // Fast path: when all chunks arrived sequentially and the incremental BLAKE3 digest matches,
    // skip the redundant full-file disk re-read completely!
    let saved = if let Some(actual_hash) = bg_hash {
        if actual_hash != complete.file_blake3 {
            return Err(RustLinkError::new(
                ErrorCode::IntegrityFailed,
                "final BLAKE3 verification failed; partial file preserved for recovery",
            ));
        }
        storage.finalize_already_verified(
            &offer.relative_path,
            &offer.transfer_id,
            conflict_policy,
            None,
        )?
    } else {
        storage.finalize_with_policy(
            &offer.relative_path,
            &offer.transfer_id,
            &complete.file_blake3,
            conflict_policy,
            None,
        )?
    };

    write_frame(
        stream,
        &Frame::new(
            FrameType::TransferComplete,
            FrameFlags(FrameFlags::END_OF_STREAM),
            stream_id,
            complete.encode().to_vec(),
        )?,
    )
    .await?;

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
    Ok(TransferOutcome {
        transfer_id: offer.transfer_id,
        total_bytes: offer.size_bytes,
        blake3_hex: to_hex(&complete.file_blake3),
        saved_path: saved,
        elapsed_ms,
        bytes_saved_by_compression: 0,
    })
}

fn derive_sub_id(batch_id: TransferId, tag: &[u8], index: u64) -> TransferId {
    let mut h = blake3::Hasher::new();
    h.update(tag);
    h.update(batch_id.as_bytes());
    h.update(&index.to_be_bytes());
    let digest = h.finalize();
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest.as_bytes()[..16]);
    TransferId::from_bytes(id)
}

const fn item_wire_len(path_bytes_len: usize, has_mtime: bool) -> usize {
    let mtime_len = if has_mtime { 8usize } else { 0usize };
    // 16 (transfer_id) + 8 (size_bytes) + 1 (has_mtime) + mtime_len + 4 (path_len_u32) + path
    29usize
        .saturating_add(mtime_len)
        .saturating_add(path_bytes_len)
}

/// Sends a batch of collected files/folders over an authenticated control stream.
///
/// - When `peer_caps` advertises `CapabilityFlags::BATCH`, packs items into sequential
///   `BatchOfferMsg` sub-batches (bounded by `MAX_BATCH_ITEMS` and `<= 900 KiB` encoded) so the
///   receiver prompts at most once per `BatchOffer`.
/// - When `peer_caps` lacks `CapabilityFlags::BATCH` (legacy v1.0 peer), falls back cleanly to
///   sequential `send_file_stream` / `send_file_striped_tcp_with_progress` without sending
///   unrecognized frames.
/// - Items `>= MIN_STRIPE_FILE_BYTES` are routed over parallel TCP+TLS 1.3 lanes when `striped`
///   is `Some`, while smaller items stream sequentially over `stream`.
/// - Honors `cancel_flag`, emits aggregate [`BatchProgress`], and returns [`BatchOutcome`] with
///   `completed_items` and `failed_index` so callers can retry only remaining items.
#[allow(clippy::too_many_arguments)]
pub async fn send_batch_stream<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    batch_id: TransferId,
    items: &[BatchSourceItem],
    peer_caps: CapabilityFlags,
    striped: Option<StripedTarget>,
    enable_compression: bool,
    cancel_flag: Option<&AtomicBool>,
    mut on_progress: impl FnMut(BatchProgress),
) -> RustLinkResult<BatchOutcome> {
    let started = Instant::now();
    if items.is_empty() {
        return Ok(BatchOutcome {
            batch_id,
            completed_items: 0,
            failed_index: None,
            total_bytes_transferred: 0,
            elapsed_ms: 0,
            saved_paths: Vec::new(),
            error: None,
        });
    }

    let mut grand_total_bytes = 0u64;
    for item in items {
        grand_total_bytes = grand_total_bytes
            .checked_add(item.size_bytes)
            .ok_or_else(|| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "batch total bytes overflow")
            })?;
    }

    let total_items = items.len();
    let mut completed_items = 0usize;
    let mut total_bytes_transferred = 0u64;

    if !peer_caps.contains(CapabilityFlags::BATCH) {
        for (idx, item) in items.iter().enumerate() {
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                return Ok(BatchOutcome {
                    batch_id,
                    completed_items,
                    failed_index: Some(idx),
                    total_bytes_transferred,
                    elapsed_ms,
                    saved_paths: Vec::new(),
                    error: Some(RustLinkError::new(
                        ErrorCode::TransferInterrupted,
                        "batch cancelled by sender",
                    )),
                });
            }
            let item_tid = derive_sub_id(
                batch_id,
                b"rustlink-batch-item-v1",
                u64::try_from(idx).unwrap_or(u64::MAX),
            );
            let rel_str = item.relative_path.as_unix_string();
            let base_done = total_bytes_transferred;
            let res = if let Some(st) = striped
                .as_ref()
                .filter(|_| item.size_bytes >= MIN_STRIPE_FILE_BYTES)
            {
                send_file_striped_tcp_with_progress(
                    st.addr,
                    &st.identity,
                    st.pin_policy.clone(),
                    item_tid,
                    &item.disk_path,
                    item.relative_path.clone(),
                    st.lane_count,
                    cancel_flag,
                    |tp| {
                        let done = base_done
                            .saturating_add(tp.transferred_bytes)
                            .min(grand_total_bytes);
                        let avg_speed_bps = calc_avg_speed_bps(done, &started);
                        on_progress(BatchProgress {
                            batch_id,
                            current_index: idx,
                            total_items,
                            current_relative_path: rel_str.clone(),
                            total_bytes: grand_total_bytes,
                            transferred_bytes: done,
                            avg_speed_bps,
                            state: TransferState::Running,
                        });
                    },
                )
                .await
            } else {
                send_file_stream(
                    stream,
                    item_tid,
                    &item.disk_path,
                    item.relative_path.clone(),
                    1,
                    enable_compression,
                    cancel_flag,
                    |tp| {
                        let done = base_done
                            .saturating_add(tp.transferred_bytes)
                            .min(grand_total_bytes);
                        let avg_speed_bps = calc_avg_speed_bps(done, &started);
                        on_progress(BatchProgress {
                            batch_id,
                            current_index: idx,
                            total_items,
                            current_relative_path: rel_str.clone(),
                            total_bytes: grand_total_bytes,
                            transferred_bytes: done,
                            avg_speed_bps,
                            state: TransferState::Running,
                        });
                    },
                )
                .await
            };
            match res {
                Ok(out) => {
                    completed_items = completed_items.saturating_add(1);
                    total_bytes_transferred =
                        total_bytes_transferred.saturating_add(out.total_bytes);
                }
                Err(e) => {
                    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                    return Ok(BatchOutcome {
                        batch_id,
                        completed_items,
                        failed_index: Some(idx),
                        total_bytes_transferred,
                        elapsed_ms,
                        saved_paths: Vec::new(),
                        error: Some(e),
                    });
                }
            }
        }
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
        return Ok(BatchOutcome {
            batch_id,
            completed_items,
            failed_index: None,
            total_bytes_transferred,
            elapsed_ms,
            saved_paths: Vec::new(),
            error: None,
        });
    }

    let mut cursor = 0usize;
    let mut sub_batch_idx = 0u64;
    let mut sent_any_batch_frame = false;

    while cursor < total_items {
        if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
            if sent_any_batch_frame {
                let _ = write_frame(
                    stream,
                    &Frame::new(
                        FrameType::Close,
                        FrameFlags(FrameFlags::END_OF_STREAM),
                        1,
                        Vec::new(),
                    )?,
                )
                .await;
            }
            let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
            return Ok(BatchOutcome {
                batch_id,
                completed_items,
                failed_index: Some(cursor),
                total_bytes_transferred,
                elapsed_ms,
                saved_paths: Vec::new(),
                error: Some(RustLinkError::new(
                    ErrorCode::TransferInterrupted,
                    "batch cancelled by sender",
                )),
            });
        }

        let sub_batch_id = if sub_batch_idx == 0 {
            batch_id
        } else {
            derive_sub_id(batch_id, b"rustlink-subbatch-v1", sub_batch_idx)
        };
        sub_batch_idx = sub_batch_idx.saturating_add(1);

        let sub_start = cursor;
        let mut sub_items: Vec<BatchOfferItem> = Vec::new();
        let mut sub_total_bytes = 0u64;
        let mut encoded_bytes = 28usize;
        let mut pending_stat_err: Option<(usize, RustLinkError)> = None;

        while cursor < total_items && sub_items.len() < MAX_BATCH_ITEMS {
            let item = &items[cursor];
            let meta = match tokio::fs::metadata(&item.disk_path).await {
                Ok(m) => m,
                Err(e) => {
                    pending_stat_err = Some((cursor, RustLinkError::from(e)));
                    break;
                }
            };
            let actual_size = meta.len();
            let modified_unix_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .and_then(|d| i64::try_from(d.as_secs()).ok());
            let path_len = item.relative_path.as_unix_string().len();
            let entry_len = item_wire_len(path_len, modified_unix_secs.is_some());
            if !sub_items.is_empty()
                && encoded_bytes.saturating_add(entry_len) > MAX_BATCH_OFFER_PACK_BYTES
            {
                break;
            }
            let item_tid = derive_sub_id(
                batch_id,
                b"rustlink-batch-item-v1",
                u64::try_from(cursor).unwrap_or(u64::MAX),
            );
            sub_total_bytes = sub_total_bytes.checked_add(actual_size).ok_or_else(|| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "sub-batch byte sum overflow")
            })?;
            encoded_bytes = encoded_bytes.saturating_add(entry_len);
            sub_items.push(BatchOfferItem {
                transfer_id: item_tid,
                relative_path: item.relative_path.clone(),
                size_bytes: actual_size,
                modified_unix_secs,
            });
            cursor = cursor.saturating_add(1);
        }

        if sub_items.is_empty() {
            if let Some((err_idx, err)) = pending_stat_err {
                if sent_any_batch_frame {
                    let _ = write_frame(
                        stream,
                        &Frame::new(
                            FrameType::Close,
                            FrameFlags(FrameFlags::END_OF_STREAM),
                            1,
                            Vec::new(),
                        )?,
                    )
                    .await;
                }
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                return Ok(BatchOutcome {
                    batch_id,
                    completed_items,
                    failed_index: Some(err_idx),
                    total_bytes_transferred,
                    elapsed_ms,
                    saved_paths: Vec::new(),
                    error: Some(err),
                });
            }
            break;
        }

        let sub_offer = BatchOfferMsg {
            batch_id: sub_batch_id,
            total_bytes: sub_total_bytes,
            items: sub_items,
        };
        write_frame(
            stream,
            &Frame::new(
                FrameType::BatchOffer,
                FrameFlags::default(),
                1,
                sub_offer.encode()?,
            )?,
        )
        .await?;
        sent_any_batch_frame = true;

        let accept_frame = read_frame(stream).await?;
        if accept_frame.header.frame_type == FrameType::TransferReject {
            let err = RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                "receiver declined the batch transfer offer",
            );
            if completed_items == 0 {
                return Err(err);
            }
            let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
            return Ok(BatchOutcome {
                batch_id,
                completed_items,
                failed_index: Some(sub_start),
                total_bytes_transferred,
                elapsed_ms,
                saved_paths: Vec::new(),
                error: Some(err),
            });
        }
        if accept_frame.header.frame_type != FrameType::BatchAccept {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "expected BatchAccept response",
            ));
        }
        let accept = BatchAcceptMsg::decode(&accept_frame.payload)?;
        if accept.batch_id != sub_batch_id || !accept.accepted {
            let reason = if accept.reason.is_empty() {
                "batch transfer rejected by peer".to_owned()
            } else {
                accept.reason
            };
            let err = RustLinkError::new(ErrorCode::UnauthorizedPeer, reason);
            if completed_items == 0 {
                return Err(err);
            }
            let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
            return Ok(BatchOutcome {
                batch_id,
                completed_items,
                failed_index: Some(sub_start),
                total_bytes_transferred,
                elapsed_ms,
                saved_paths: Vec::new(),
                error: Some(err),
            });
        }

        for (local_idx, item_offer) in sub_offer.items.iter().enumerate() {
            let global_idx = sub_start.saturating_add(local_idx);
            let source_item = &items[global_idx];
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                let _ = write_frame(
                    stream,
                    &Frame::new(
                        FrameType::Close,
                        FrameFlags(FrameFlags::END_OF_STREAM),
                        1,
                        Vec::new(),
                    )?,
                )
                .await;
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                return Ok(BatchOutcome {
                    batch_id,
                    completed_items,
                    failed_index: Some(global_idx),
                    total_bytes_transferred,
                    elapsed_ms,
                    saved_paths: Vec::new(),
                    error: Some(RustLinkError::new(
                        ErrorCode::TransferInterrupted,
                        "batch cancelled by sender",
                    )),
                });
            }

            let rel_str = source_item.relative_path.as_unix_string();
            let base_done = total_bytes_transferred;
            let use_striped = striped
                .as_ref()
                .filter(|_| item_offer.size_bytes >= MIN_STRIPE_FILE_BYTES);

            let res = if let Some(st) = use_striped {
                let r = send_file_striped_tcp_with_progress(
                    st.addr,
                    &st.identity,
                    st.pin_policy.clone(),
                    item_offer.transfer_id,
                    &source_item.disk_path,
                    source_item.relative_path.clone(),
                    st.lane_count,
                    cancel_flag,
                    |tp| {
                        let done = base_done
                            .saturating_add(tp.transferred_bytes)
                            .min(grand_total_bytes);
                        let avg_speed_bps = calc_avg_speed_bps(done, &started);
                        on_progress(BatchProgress {
                            batch_id,
                            current_index: global_idx,
                            total_items,
                            current_relative_path: rel_str.clone(),
                            total_bytes: grand_total_bytes,
                            transferred_bytes: done,
                            avg_speed_bps,
                            state: TransferState::Running,
                        });
                    },
                )
                .await;
                if r.is_err() {
                    let _ = write_frame(
                        stream,
                        &Frame::new(
                            FrameType::Close,
                            FrameFlags(FrameFlags::END_OF_STREAM),
                            1,
                            Vec::new(),
                        )?,
                    )
                    .await;
                }
                r
            } else {
                send_file_stream(
                    stream,
                    item_offer.transfer_id,
                    &source_item.disk_path,
                    source_item.relative_path.clone(),
                    1,
                    enable_compression,
                    cancel_flag,
                    |tp| {
                        let done = base_done
                            .saturating_add(tp.transferred_bytes)
                            .min(grand_total_bytes);
                        let avg_speed_bps = calc_avg_speed_bps(done, &started);
                        on_progress(BatchProgress {
                            batch_id,
                            current_index: global_idx,
                            total_items,
                            current_relative_path: rel_str.clone(),
                            total_bytes: grand_total_bytes,
                            transferred_bytes: done,
                            avg_speed_bps,
                            state: TransferState::Running,
                        });
                    },
                )
                .await
            };

            match res {
                Ok(out) => {
                    completed_items = completed_items.saturating_add(1);
                    total_bytes_transferred =
                        total_bytes_transferred.saturating_add(out.total_bytes);
                    let avg_speed_bps = calc_avg_speed_bps(total_bytes_transferred, &started);
                    on_progress(BatchProgress {
                        batch_id,
                        current_index: global_idx,
                        total_items,
                        current_relative_path: rel_str,
                        total_bytes: grand_total_bytes,
                        transferred_bytes: total_bytes_transferred.min(grand_total_bytes),
                        avg_speed_bps,
                        state: TransferState::Running,
                    });
                }
                Err(e) => {
                    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                    return Ok(BatchOutcome {
                        batch_id,
                        completed_items,
                        failed_index: Some(global_idx),
                        total_bytes_transferred,
                        elapsed_ms,
                        saved_paths: Vec::new(),
                        error: Some(e),
                    });
                }
            }
        }

        if let Some((err_idx, err)) = pending_stat_err {
            let _ = write_frame(
                stream,
                &Frame::new(
                    FrameType::Close,
                    FrameFlags(FrameFlags::END_OF_STREAM),
                    1,
                    Vec::new(),
                )?,
            )
            .await;
            let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
            return Ok(BatchOutcome {
                batch_id,
                completed_items,
                failed_index: Some(err_idx),
                total_bytes_transferred,
                elapsed_ms,
                saved_paths: Vec::new(),
                error: Some(err),
            });
        }
    }

    if sent_any_batch_frame {
        write_frame(
            stream,
            &Frame::new(
                FrameType::Close,
                FrameFlags(FrameFlags::END_OF_STREAM),
                1,
                Vec::new(),
            )?,
        )
        .await?;
    }

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
    Ok(BatchOutcome {
        batch_id,
        completed_items,
        failed_index: None,
        total_bytes_transferred,
        elapsed_ms,
        saved_paths: Vec::new(),
        error: None,
    })
}

/// Receives a multi-file/folder batch over `stream` starting from an already-read `initial_offer`.
///
/// - Invokes `approve` once per `BatchOfferMsg` (single approval prompt for the whole batch).
/// - Registers every approved item in `approved_batches` scoped to
///   `(peer_id, transfer_id, relative_path, size_bytes)` so parallel `StripeLane` transfers for
///   large files are automatically authorized without re-prompting.
/// - Handles sequential `TransferOffer` frames on `stream` (verifying each matches the approved
///   manifest) as well as sequential sub-batch `BatchOffer` frames, terminating cleanly on
///   `FrameType::Close`.
#[allow(clippy::too_many_arguments)]
pub async fn receive_batch_stream<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    stream_id: u64,
    initial_offer: BatchOfferMsg,
    peer_id: DeviceId,
    storage: &LocalDiskStorage,
    approved_batches: &ApprovedBatches,
    conflict_policy: ConflictPolicy,
    mut approve: impl FnMut(&BatchOfferMsg) -> bool,
    mut on_progress: impl FnMut(BatchProgress),
) -> RustLinkResult<BatchOutcome> {
    let started = Instant::now();
    let batch_id = initial_offer.batch_id;
    let mut total_items = initial_offer.items.len();
    let mut total_bytes = initial_offer.total_bytes;
    let mut active_batch_ids = Vec::new();

    if !approve(&initial_offer) {
        let rej = BatchAcceptMsg {
            batch_id: initial_offer.batch_id,
            accepted: false,
            reason: "declined by user".to_owned(),
        };
        write_frame(
            stream,
            &Frame::new(
                FrameType::BatchAccept,
                FrameFlags::default(),
                stream_id,
                rej.encode()?,
            )?,
        )
        .await?;
        return Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "incoming batch declined by user",
        ));
    }

    approved_batches.register_offer(peer_id, &initial_offer)?;
    active_batch_ids.push(initial_offer.batch_id);
    let accept = BatchAcceptMsg {
        batch_id: initial_offer.batch_id,
        accepted: true,
        reason: String::new(),
    };
    write_frame(
        stream,
        &Frame::new(
            FrameType::BatchAccept,
            FrameFlags::default(),
            stream_id,
            accept.encode()?,
        )?,
    )
    .await?;

    let mut completed_items = 0usize;
    let mut total_bytes_transferred = 0u64;
    let mut saved_paths = Vec::new();

    let loop_res: RustLinkResult<()> = loop {
        let frame = match read_frame(stream).await {
            Ok(f) => f,
            Err(e) => break Err(e),
        };
        match frame.header.frame_type {
            FrameType::Close => break Ok(()),
            FrameType::Ping => {
                if let Err(e) = write_frame(
                    stream,
                    &Frame::new(
                        FrameType::Pong,
                        FrameFlags::default(),
                        frame.header.stream_id,
                        frame.payload,
                    )?,
                )
                .await
                {
                    break Err(e);
                }
            }
            FrameType::BatchOffer => {
                let sub_offer = match BatchOfferMsg::decode(&frame.payload) {
                    Ok(o) => o,
                    Err(e) => break Err(e),
                };
                if !approve(&sub_offer) {
                    let rej = BatchAcceptMsg {
                        batch_id: sub_offer.batch_id,
                        accepted: false,
                        reason: "declined by user".to_owned(),
                    };
                    let _ = write_frame(
                        stream,
                        &Frame::new(
                            FrameType::BatchAccept,
                            FrameFlags::default(),
                            frame.header.stream_id,
                            rej.encode()?,
                        )?,
                    )
                    .await;
                    break Err(RustLinkError::new(
                        ErrorCode::UnauthorizedPeer,
                        "incoming batch declined by user",
                    ));
                }
                if let Err(e) = approved_batches.register_offer(peer_id, &sub_offer) {
                    break Err(e);
                }
                active_batch_ids.push(sub_offer.batch_id);
                total_items = total_items.saturating_add(sub_offer.items.len());
                total_bytes = total_bytes.saturating_add(sub_offer.total_bytes);
                let sub_accept = BatchAcceptMsg {
                    batch_id: sub_offer.batch_id,
                    accepted: true,
                    reason: String::new(),
                };
                if let Err(e) = write_frame(
                    stream,
                    &Frame::new(
                        FrameType::BatchAccept,
                        FrameFlags::default(),
                        frame.header.stream_id,
                        sub_accept.encode()?,
                    )?,
                )
                .await
                {
                    break Err(e);
                }
            }
            FrameType::TransferOffer => {
                let offer = match TransferOfferMsg::decode(&frame.payload) {
                    Ok(o) => o,
                    Err(e) => break Err(e),
                };
                if approved_batches
                    .consume_if_matches(
                        &peer_id,
                        &offer.transfer_id,
                        &offer.relative_path,
                        offer.size_bytes,
                    )
                    .is_none()
                {
                    let rej = TransferAcceptMsg {
                        transfer_id: offer.transfer_id,
                        accepted: false,
                        resume_bitmap: Vec::new(),
                        reason: "transfer offer not authorized by active batch".to_owned(),
                    };
                    let _ = write_frame(
                        stream,
                        &Frame::new(
                            FrameType::TransferReject,
                            FrameFlags::default(),
                            frame.header.stream_id,
                            rej.encode()?,
                        )?,
                    )
                    .await;
                    break Err(RustLinkError::new(
                        ErrorCode::UnauthorizedPeer,
                        "incoming transfer offer does not match approved batch manifest",
                    ));
                }

                let cur_idx = completed_items;
                let base_done = total_bytes_transferred;
                let rel_str = offer.relative_path.as_unix_string();
                let outcome = match receive_file_offer_frame(
                    stream,
                    frame.header.stream_id,
                    offer,
                    storage,
                    conflict_policy,
                    |_| true,
                    |tp| {
                        let done = base_done
                            .saturating_add(tp.transferred_bytes)
                            .min(total_bytes);
                        let avg_speed_bps = calc_avg_speed_bps(done, &started);
                        on_progress(BatchProgress {
                            batch_id,
                            current_index: cur_idx,
                            total_items,
                            current_relative_path: rel_str.clone(),
                            total_bytes,
                            transferred_bytes: done,
                            avg_speed_bps,
                            state: TransferState::Running,
                        });
                    },
                )
                .await
                {
                    Ok(o) => o,
                    Err(e) => break Err(e),
                };
                completed_items = completed_items.saturating_add(1);
                total_bytes_transferred =
                    total_bytes_transferred.saturating_add(outcome.total_bytes);
                if let Some(p) = outcome.saved_path {
                    saved_paths.push(p);
                }
            }
            _ => {
                break Err(RustLinkError::new(
                    ErrorCode::MalformedFrame,
                    "unexpected frame inside batch stream",
                ));
            }
        }
    };

    for bid in &active_batch_ids {
        approved_batches.remove_batch(bid);
    }

    loop_res?;
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
    Ok(BatchOutcome {
        batch_id,
        completed_items,
        failed_index: None,
        total_bytes_transferred,
        elapsed_ms,
        saved_paths,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustlink_storage::collect_batch_items;
    use std::sync::atomic::AtomicUsize;

    #[tokio::test]
    async fn send_and_receive_batch_stream_single_approval_and_collision_safe() -> RustLinkResult<()>
    {
        let root =
            std::env::temp_dir().join(format!("rustlink-engine-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("src").join("Bundle");
        let dst_dir = root.join("dst");
        std::fs::create_dir_all(src_dir.join("sub"))?;
        std::fs::create_dir_all(dst_dir.join("Bundle"))?;
        std::fs::write(src_dir.join("a.txt"), b"alpha-payload")?;
        std::fs::write(src_dir.join("sub").join("b.bin"), vec![0x55u8; 4096])?;
        // Pre-create colliding file to verify KeepBoth never overwrites.
        std::fs::write(dst_dir.join("Bundle").join("a.txt"), b"keep-original")?;

        let items = collect_batch_items(&[src_dir])?;
        assert_eq!(items.len(), 2);

        let (mut cli, mut srv) = tokio::io::duplex(256 * 1024);
        let storage = LocalDiskStorage::open(&dst_dir)?;
        let approved_batches = ApprovedBatches::new();
        let peer_id = DeviceId::from_bytes([4u8; 32]);
        let batch_id = TransferId::from_bytes([8u8; 16]);
        let approvals = Arc::new(AtomicUsize::new(0));
        let approvals_srv = approvals.clone();

        let recv_task = tokio::spawn(async move {
            let f = read_frame(&mut srv).await?;
            assert_eq!(f.header.frame_type, FrameType::BatchOffer);
            let offer = BatchOfferMsg::decode(&f.payload)?;
            receive_batch_stream(
                &mut srv,
                f.header.stream_id,
                offer,
                peer_id,
                &storage,
                &approved_batches,
                ConflictPolicy::KeepBoth,
                |_| {
                    approvals_srv.fetch_add(1, Ordering::SeqCst);
                    true
                },
                |_| {},
            )
            .await
        });

        let send_out = send_batch_stream(
            &mut cli,
            batch_id,
            &items,
            CapabilityFlags::default_caps(),
            None,
            true,
            None,
            |_| {},
        )
        .await?;
        let recv_out = recv_task
            .await
            .map_err(|e| RustLinkError::new(ErrorCode::IoError, e.to_string()))??;

        assert_eq!(approvals.load(Ordering::SeqCst), 1);
        assert_eq!(send_out.completed_items, 2);
        assert_eq!(send_out.failed_index, None);
        assert_eq!(recv_out.completed_items, 2);
        assert_eq!(
            std::fs::read(dst_dir.join("Bundle").join("a.txt"))?,
            b"keep-original"
        );
        assert_eq!(
            std::fs::read(dst_dir.join("Bundle").join("a (1).txt"))?,
            b"alpha-payload"
        );
        assert_eq!(
            std::fs::read(dst_dir.join("Bundle").join("sub").join("b.bin"))?,
            vec![0x55u8; 4096]
        );

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[tokio::test]
    async fn send_batch_stream_cancels_cleanly_with_partial_outcome() -> RustLinkResult<()> {
        let root =
            std::env::temp_dir().join(format!("rustlink-engine-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let f1 = root.join("one.txt");
        let f2 = root.join("two.txt");
        std::fs::write(&f1, b"first-item")?;
        std::fs::write(&f2, b"second-item")?;
        let items = collect_batch_items(&[f1, f2])?;

        let (mut cli, mut srv) = tokio::io::duplex(256 * 1024);
        let storage = LocalDiskStorage::open(root.join("dst"))?;
        let approved_batches = ApprovedBatches::new();
        let peer_id = DeviceId::from_bytes([5u8; 32]);
        let batch_id = TransferId::from_bytes([6u8; 16]);
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_prog = cancel.clone();

        let recv_task = tokio::spawn(async move {
            let f = read_frame(&mut srv).await?;
            let offer = BatchOfferMsg::decode(&f.payload)?;
            receive_batch_stream(
                &mut srv,
                f.header.stream_id,
                offer,
                peer_id,
                &storage,
                &approved_batches,
                ConflictPolicy::KeepBoth,
                |_| true,
                |_| {},
            )
            .await
        });

        let send_out = send_batch_stream(
            &mut cli,
            batch_id,
            &items,
            CapabilityFlags::default_caps(),
            None,
            false,
            Some(&cancel),
            |p| {
                if p.current_index == 0 {
                    cancel_prog.store(true, Ordering::Relaxed);
                }
            },
        )
        .await?;
        let recv_out = recv_task
            .await
            .map_err(|e| RustLinkError::new(ErrorCode::IoError, e.to_string()))??;

        assert_eq!(send_out.completed_items, 1);
        assert_eq!(send_out.failed_index, Some(1));
        assert_eq!(
            send_out.error.as_ref().map(|e| e.code),
            Some(ErrorCode::TransferInterrupted)
        );
        assert_eq!(recv_out.completed_items, 1);

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
