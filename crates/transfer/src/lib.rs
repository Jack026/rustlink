//! Adaptive chunk sizing, transfer state machine, manifests, and fair priority scheduler.

#![forbid(unsafe_code)]

pub mod engine;
pub mod parallel;

pub use engine::{
    hash_file_streaming, receive_batch_stream, receive_file_offer_frame, receive_file_stream,
    send_batch_stream, send_file_stream, BatchOutcome, BatchProgress, TransferOutcome,
    TransferProgress,
};
pub use parallel::{
    combine_lane_hashes, partition_ranges, receive_stripe_lane, receive_stripe_lane_with_batch,
    send_file_striped_tcp, send_file_striped_tcp_with_progress, ApprovedBatches, StripeCoordinator,
    StripeLaneHeader, StripedTarget, DEFAULT_STRIPE_LANES, MAX_STRIPE_LANES, MIN_STRIPE_FILE_BYTES,
};

use rustlink_core::{
    DeviceId, ErrorCode, RustLinkError, RustLinkResult, TransferDirection, TransferId,
    TransferPriority,
};
use rustlink_storage::ChunkBitmap;
use std::collections::VecDeque;

/// Minimum chunk size (64 KiB).
pub const MIN_CHUNK_BYTES: usize = 64 * 1024;

/// Default initial chunk size (512 KiB).
pub const DEFAULT_CHUNK_BYTES: usize = 512 * 1024;

/// Maximum chunk size (8 MiB — keeps per-frame memory bounded even for 100+ GiB files).
pub const MAX_CHUNK_BYTES: usize = 8 * 1024 * 1024;

/// Selects an adaptive chunk size from observed link throughput, RTT, and storage speed.
#[must_use]
pub fn choose_chunk_size(
    observed_link_bps: u64,
    rtt_ms: u32,
    storage_bps: u64,
    loss_bps: u16,
) -> usize {
    if observed_link_bps == 0 {
        return DEFAULT_CHUNK_BYTES;
    }
    let effective_bps = if storage_bps > 0 {
        observed_link_bps.min(storage_bps)
    } else {
        observed_link_bps
    };
    // Target roughly 1/8th of a second of data or 2x RTT, clamped to power-of-two friendly bounds.
    let target_ms = u64::from(rtt_ms.saturating_mul(2)).clamp(20, 150);
    let raw = effective_bps.saturating_mul(target_ms) / 1000;
    let adjusted = if loss_bps >= 200 {
        raw / 2 // Shrink chunks under elevated packet loss to minimize retransmission cost.
    } else {
        raw
    };
    let clamped = usize::try_from(adjusted).unwrap_or(MAX_CHUNK_BYTES);
    clamped.clamp(MIN_CHUNK_BYTES, MAX_CHUNK_BYTES)
}

/// Computes total chunk count safely for files including 0-byte, 1-byte, and >100 GiB sizes.
pub fn chunk_count_for_file(file_size_bytes: u64, chunk_size_bytes: usize) -> RustLinkResult<u32> {
    if chunk_size_bytes == 0 {
        return Err(RustLinkError::new(
            ErrorCode::InvalidConfig,
            "chunk size must be positive",
        ));
    }
    if file_size_bytes == 0 {
        return Ok(0);
    }
    let cs = u64::try_from(chunk_size_bytes)
        .map_err(|_| RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk size exceeds u64"))?;
    let count = file_size_bytes
        .checked_add(cs.saturating_sub(1))
        .and_then(|n| n.checked_div(cs))
        .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "chunk count overflow"))?;
    u32::try_from(count).map_err(|_| {
        RustLinkError::new(
            ErrorCode::ArithmeticOverflow,
            "chunk count exceeds u32; increase chunk size",
        )
    })
}

/// Lifecycle state of an individual transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferState {
    /// Queued waiting for scheduler slot.
    Queued,
    /// Awaiting receiver acceptance or conflict resolution.
    AwaitingApproval,
    /// Actively streaming chunks.
    Running,
    /// Paused by user or policy (partial state preserved).
    Paused,
    /// Interrupted by network/app issue (eligible for resume).
    Interrupted,
    /// Verifying final integrity digest.
    Verifying,
    /// Completed and atomically finalized.
    Completed,
    /// Cancelled by user.
    Cancelled,
    /// Failed with a non-retryable or exhausted error.
    Failed,
}

impl TransferState {
    /// Validates whether transitioning from `self` to `next` is legal.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Queued,
                Self::AwaitingApproval
                    | Self::Running
                    | Self::Paused
                    | Self::Cancelled
                    | Self::Failed,
            ) | (
                Self::AwaitingApproval,
                Self::Running | Self::Cancelled | Self::Failed
            ) | (
                Self::Running,
                Self::Paused | Self::Interrupted | Self::Verifying | Self::Cancelled | Self::Failed,
            ) | (Self::Paused, Self::Queued | Self::Running | Self::Cancelled)
                | (
                    Self::Interrupted,
                    Self::Queued | Self::Running | Self::Paused | Self::Cancelled | Self::Failed,
                )
                | (
                    Self::Verifying,
                    Self::Completed | Self::Failed | Self::Interrupted
                )
        )
    }
}

/// Persistent metadata manifest supporting pause/resume and source-change invalidation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferManifest {
    /// Unique transfer identifier.
    pub transfer_id: TransferId,
    /// Remote peer identity.
    pub peer_id: DeviceId,
    /// Send or receive.
    pub direction: TransferDirection,
    /// Total file size in bytes.
    pub file_size_bytes: u64,
    /// Source modification timestamp used to detect mid-transfer file mutation.
    pub source_modified_unix_secs: Option<i64>,
    /// Fixed chunk size chosen for this manifest.
    pub chunk_size_bytes: usize,
    /// Chunk completion bitmap.
    pub bitmap: ChunkBitmap,
    /// Current state.
    pub state: TransferState,
}

impl TransferManifest {
    /// Creates a new manifest validating chunk count bounds.
    pub fn new(
        transfer_id: TransferId,
        peer_id: DeviceId,
        direction: TransferDirection,
        file_size_bytes: u64,
        source_modified_unix_secs: Option<i64>,
        chunk_size_bytes: usize,
    ) -> RustLinkResult<Self> {
        let total = chunk_count_for_file(file_size_bytes, chunk_size_bytes)?;
        let bitmap = ChunkBitmap::new(total)?;
        Ok(Self {
            transfer_id,
            peer_id,
            direction,
            file_size_bytes,
            source_modified_unix_secs,
            chunk_size_bytes,
            bitmap,
            state: TransferState::Queued,
        })
    }

    /// Transitions the manifest to `next` if valid.
    pub fn transition(&mut self, next: TransferState) -> RustLinkResult<()> {
        if !self.state.can_transition_to(next) {
            return Err(RustLinkError::new(
                ErrorCode::CorruptedState,
                format!(
                    "illegal transfer state transition: {:?} -> {:?}",
                    self.state, next
                ),
            ));
        }
        self.state = next;
        Ok(())
    }

    /// Checks whether the source file changed since transfer creation.
    pub fn verify_source_unchanged(
        &self,
        current_size: u64,
        current_mtime: Option<i64>,
    ) -> RustLinkResult<()> {
        if current_size != self.file_size_bytes || current_mtime != self.source_modified_unix_secs {
            return Err(RustLinkError::new(
                ErrorCode::SourceModified,
                "source file changed while transfer was active or paused",
            ));
        }
        Ok(())
    }
}

/// Item scheduled in the fair priority transfer queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledTask {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Target peer device ID.
    pub peer_id: DeviceId,
    /// Priority tier.
    pub priority: TransferPriority,
    /// Whether this task is paused.
    pub paused: bool,
}

/// Priority-aware scheduler guaranteeing clipboard/control traffic is never starved by bulk transfers.
#[derive(Debug, Default)]
pub struct TransferScheduler {
    clipboard_queue: VecDeque<ScheduledTask>,
    interactive_queue: VecDeque<ScheduledTask>,
    normal_queue: VecDeque<ScheduledTask>,
    bulk_queue: VecDeque<ScheduledTask>,
    max_concurrent_files: usize,
    bandwidth_limit_bps: Option<u64>,
}

impl TransferScheduler {
    /// Creates a scheduler with bounded file concurrency.
    #[must_use]
    pub fn new(max_concurrent_files: usize, bandwidth_limit_bps: Option<u64>) -> Self {
        Self {
            clipboard_queue: VecDeque::new(),
            interactive_queue: VecDeque::new(),
            normal_queue: VecDeque::new(),
            bulk_queue: VecDeque::new(),
            max_concurrent_files: max_concurrent_files.clamp(1, 16),
            bandwidth_limit_bps,
        }
    }

    /// Returns configured max concurrent file transfers.
    #[must_use]
    pub const fn max_concurrent_files(&self) -> usize {
        self.max_concurrent_files
    }

    /// Returns optional global bandwidth cap in bytes/sec.
    #[must_use]
    pub const fn bandwidth_limit_bps(&self) -> Option<u64> {
        self.bandwidth_limit_bps
    }

    /// Enqueues a task into its priority lane.
    pub fn enqueue(&mut self, task: ScheduledTask) {
        match task.priority {
            TransferPriority::ClipboardControl => self.clipboard_queue.push_back(task),
            TransferPriority::Interactive => self.interactive_queue.push_back(task),
            TransferPriority::Normal => self.normal_queue.push_back(task),
            TransferPriority::Bulk => self.bulk_queue.push_back(task),
        }
    }

    /// Pops the next eligible unpaused task respecting strict priority for clipboard/interactive lanes.
    pub fn next_runnable(&mut self) -> Option<ScheduledTask> {
        for q in [
            &mut self.clipboard_queue,
            &mut self.interactive_queue,
            &mut self.normal_queue,
            &mut self.bulk_queue,
        ] {
            if let Some(pos) = q.iter().position(|t| !t.paused) {
                return q.remove(pos);
            }
        }
        None
    }

    /// Pauses all queued tasks.
    pub fn pause_all(&mut self) {
        for q in [
            &mut self.interactive_queue,
            &mut self.normal_queue,
            &mut self.bulk_queue,
        ] {
            for t in q.iter_mut() {
                t.paused = true;
            }
        }
    }

    /// Resumes all queued tasks.
    pub fn resume_all(&mut self) {
        for q in [
            &mut self.interactive_queue,
            &mut self.normal_queue,
            &mut self.bulk_queue,
        ] {
            for t in q.iter_mut() {
                t.paused = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_empty_and_over_4gb_and_100gb_chunk_counts() {
        assert_eq!(chunk_count_for_file(0, MIN_CHUNK_BYTES), Ok(0));
        assert_eq!(chunk_count_for_file(1, MIN_CHUNK_BYTES), Ok(1));
        let hundred_gib: u64 = 100u64 * 1024 * 1024 * 1024;
        assert_eq!(
            chunk_count_for_file(hundred_gib, MAX_CHUNK_BYTES),
            Ok(12_800)
        );
    }

    #[test]
    fn chunk_sizer_shrinks_under_loss_and_clamps() {
        let fast = choose_chunk_size(120_000_000, 5, 500_000_000, 0);
        let lossy = choose_chunk_size(120_000_000, 5, 500_000_000, 500);
        assert!((MIN_CHUNK_BYTES..=MAX_CHUNK_BYTES).contains(&fast));
        assert!(lossy <= fast);
    }

    #[test]
    fn clipboard_preempts_bulk_even_when_paused() {
        let peer = DeviceId::from_bytes([1; 32]);
        let mut sched = TransferScheduler::new(4, None);
        sched.enqueue(ScheduledTask {
            transfer_id: TransferId::from_bytes([1; 16]),
            peer_id: peer,
            priority: TransferPriority::Bulk,
            paused: false,
        });
        sched.pause_all();
        sched.enqueue(ScheduledTask {
            transfer_id: TransferId::from_bytes([2; 16]),
            peer_id: peer,
            priority: TransferPriority::ClipboardControl,
            paused: false,
        });
        let next = sched.next_runnable();
        assert_eq!(
            next.map(|t| t.priority),
            Some(TransferPriority::ClipboardControl)
        );
        assert!(sched.next_runnable().is_none());
        sched.resume_all();
        assert_eq!(
            sched.next_runnable().map(|t| t.priority),
            Some(TransferPriority::Bulk)
        );
    }
}
