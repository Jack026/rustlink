//! Typed binary payload codecs for all RustLink v1.0 wire messages.
//!
//! Uses explicit big-endian encoding with strict length caps and checked cursor reads so malformed
//! packets from untrusted peers can never panic or trigger unbounded allocations.

use rustlink_core::{
    CapabilityFlags, DeviceId, DeviceKind, ErrorCode, EventId, RustLinkError, RustLinkResult,
    SafeRelativePath, TransferId,
};

/// Maximum UTF-8 string length for display aliases inside `HelloMsg`.
pub const MAX_ALIAS_BYTES: usize = 128;

/// Maximum bitmap bytes accepted in `TransferAcceptMsg` (covers >100 GiB files easily).
pub const MAX_BITMAP_BYTES: usize = 256 * 1024;

/// Maximum clipboard wire payload bytes (4 MiB).
pub const MAX_CLIPBOARD_WIRE_BYTES: usize = 4 * 1024 * 1024;

/// Maximum number of items permitted in a single [`BatchOfferMsg`].
pub const MAX_BATCH_ITEMS: usize = 8192;

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, n: usize) -> RustLinkResult<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "cursor overflow"))?;
        if end > self.buf.len() {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "truncated wire message payload",
            ));
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> RustLinkResult<u8> {
        Ok(self.take(1)?[0])
    }

    fn read_bool(&mut self) -> RustLinkResult<bool> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "invalid boolean byte in wire message",
            )),
        }
    }

    fn read_u16(&mut self) -> RustLinkResult<u16> {
        let mut b = [0u8; 2];
        b.copy_from_slice(self.take(2)?);
        Ok(u16::from_be_bytes(b))
    }

    fn read_u32(&mut self) -> RustLinkResult<u32> {
        let mut b = [0u8; 4];
        b.copy_from_slice(self.take(4)?);
        Ok(u32::from_be_bytes(b))
    }

    fn read_u64(&mut self) -> RustLinkResult<u64> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(u64::from_be_bytes(b))
    }

    fn read_i64(&mut self) -> RustLinkResult<i64> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(i64::from_be_bytes(b))
    }

    fn read_array<const N: usize>(&mut self) -> RustLinkResult<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn read_bytes(&mut self, max_len: usize) -> RustLinkResult<Vec<u8>> {
        let len_u32 = self.read_u32()?;
        let len = usize::try_from(len_u32).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "wire length exceeds usize")
        })?;
        if len > max_len {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "wire field exceeds maximum permitted length",
            ));
        }
        Ok(self.take(len)?.to_vec())
    }

    fn read_string(&mut self, max_len: usize) -> RustLinkResult<String> {
        let bytes = self.read_bytes(max_len)?;
        String::from_utf8(bytes).map_err(|_| {
            RustLinkError::new(ErrorCode::MalformedFrame, "invalid UTF-8 in wire message")
        })
    }

    fn finish(self) -> RustLinkResult<()> {
        if self.pos != self.buf.len() {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "unexpected trailing bytes in wire message",
            ));
        }
        Ok(())
    }
}

fn push_bytes(out: &mut Vec<u8>, data: &[u8], max_len: usize) -> RustLinkResult<()> {
    if data.len() > max_len {
        return Err(RustLinkError::new(
            ErrorCode::MalformedFrame,
            "wire field exceeds maximum allowed length",
        ));
    }
    let len = u32::try_from(data.len()).map_err(|_| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "wire length exceeds u32")
    })?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(data);
    Ok(())
}

fn device_kind_to_u8(k: DeviceKind) -> u8 {
    match k {
        DeviceKind::Windows => 1,
        DeviceKind::Android => 2,
        DeviceKind::Cli => 3,
        DeviceKind::Unknown => 0,
    }
}

fn u8_to_device_kind(v: u8) -> DeviceKind {
    match v {
        1 => DeviceKind::Windows,
        2 => DeviceKind::Android,
        3 => DeviceKind::Cli,
        _ => DeviceKind::Unknown,
    }
}

/// Handshake metadata exchanged right after authenticated TLS/QUIC connection establishment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloMsg {
    /// Persistent cryptographic identity.
    pub device_id: DeviceId,
    /// Human-readable device alias.
    pub alias: String,
    /// Device class.
    pub kind: DeviceKind,
    /// Advertised capability flags.
    pub capabilities: CapabilityFlags,
    /// Peer listening port.
    pub listen_port: u16,
}

impl HelloMsg {
    /// Encodes `HelloMsg` into wire bytes.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let mut out = Vec::with_capacity(64);
        out.extend_from_slice(self.device_id.as_bytes());
        out.push(device_kind_to_u8(self.kind));
        out.extend_from_slice(&self.capabilities.0.to_be_bytes());
        out.extend_from_slice(&self.listen_port.to_be_bytes());
        push_bytes(&mut out, self.alias.as_bytes(), MAX_ALIAS_BYTES)?;
        Ok(out)
    }

    /// Decodes `HelloMsg` from wire bytes.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let device_id = DeviceId::from_bytes(c.read_array::<32>()?);
        let kind = u8_to_device_kind(c.read_u8()?);
        let capabilities = CapabilityFlags(c.read_u32()?);
        let listen_port = c.read_u16()?;
        let alias = c.read_string(MAX_ALIAS_BYTES)?;
        c.finish()?;
        Ok(Self {
            device_id,
            alias,
            kind,
            capabilities,
            listen_port,
        })
    }
}

/// Metadata sent when offering a file for transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferOfferMsg {
    /// Unique transfer identifier.
    pub transfer_id: TransferId,
    /// Strictly validated safe relative path.
    pub relative_path: SafeRelativePath,
    /// Total file size in bytes (supports >100 GiB).
    pub size_bytes: u64,
    /// Optional Unix modification timestamp in seconds.
    pub modified_unix_secs: Option<i64>,
    /// Fixed chunk size chosen by sender.
    pub chunk_size_bytes: u32,
    /// BLAKE3 digest of the full file (when pre-hashed; all zeroes if streaming hash only).
    pub file_blake3: [u8; 32],
    /// True if sender knows the full file digest upfront.
    pub has_file_blake3: bool,
}

impl TransferOfferMsg {
    /// Encodes `TransferOfferMsg` into wire bytes.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let mut out = Vec::with_capacity(128);
        out.extend_from_slice(self.transfer_id.as_bytes());
        out.extend_from_slice(&self.size_bytes.to_be_bytes());
        match self.modified_unix_secs {
            Some(ts) => {
                out.push(1);
                out.extend_from_slice(&ts.to_be_bytes());
            }
            None => out.push(0),
        }
        out.extend_from_slice(&self.chunk_size_bytes.to_be_bytes());
        out.push(u8::from(self.has_file_blake3));
        out.extend_from_slice(&self.file_blake3);
        let path_str = self.relative_path.as_unix_string();
        push_bytes(&mut out, path_str.as_bytes(), 4096)?;
        Ok(out)
    }

    /// Decodes and strictly validates `TransferOfferMsg` (rejecting unsafe paths).
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
        let size_bytes = c.read_u64()?;
        let has_mtime = c.read_bool()?;
        let modified_unix_secs = if has_mtime { Some(c.read_i64()?) } else { None };
        let chunk_size_bytes = c.read_u32()?;
        let has_file_blake3 = c.read_bool()?;
        let file_blake3 = c.read_array::<32>()?;
        let raw_path = c.read_string(4096)?;
        c.finish()?;
        let relative_path = SafeRelativePath::parse(&raw_path)?;
        if chunk_size_bytes == 0 || chunk_size_bytes > 16 * 1024 * 1024 {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "invalid chunk size in transfer offer",
            ));
        }
        Ok(Self {
            transfer_id,
            relative_path,
            size_bytes,
            modified_unix_secs,
            chunk_size_bytes,
            file_blake3,
            has_file_blake3,
        })
    }
}

/// Receiver response accepting (with optional resume bitmap) or rejecting a transfer offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferAcceptMsg {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// True if accepted.
    pub accepted: bool,
    /// Encoded `ChunkBitmap` bytes for resumable skip of already-verified chunks.
    pub resume_bitmap: Vec<u8>,
    /// Optional rejection reason or status label.
    pub reason: String,
}

impl TransferAcceptMsg {
    /// Encodes `TransferAcceptMsg`.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let mut out = Vec::with_capacity(64usize.saturating_add(self.resume_bitmap.len()));
        out.extend_from_slice(self.transfer_id.as_bytes());
        out.push(u8::from(self.accepted));
        push_bytes(&mut out, &self.resume_bitmap, MAX_BITMAP_BYTES)?;
        push_bytes(&mut out, self.reason.as_bytes(), 256)?;
        Ok(out)
    }

    /// Decodes `TransferAcceptMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
        let accepted = c.read_bool()?;
        let resume_bitmap = c.read_bytes(MAX_BITMAP_BYTES)?;
        let reason = c.read_string(256)?;
        c.finish()?;
        Ok(Self {
            transfer_id,
            accepted,
            resume_bitmap,
            reason,
        })
    }
}

/// Binary file chunk frame payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkDataMsg {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Zero-based chunk index.
    pub chunk_index: u32,
    /// Byte offset inside the uncompressed target file.
    pub offset: u64,
    /// Uncompressed chunk length (checked against decompression bomb limits).
    pub uncompressed_len: u32,
    /// BLAKE3 digest of the **uncompressed** chunk bytes.
    pub chunk_blake3: [u8; 32],
    /// Raw or Zstd-compressed bytes (indicated by `FrameFlags::COMPRESSED`).
    pub data: Vec<u8>,
}

impl ChunkDataMsg {
    /// Encodes `ChunkDataMsg`.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let mut out = Vec::with_capacity(68usize.saturating_add(self.data.len()));
        out.extend_from_slice(self.transfer_id.as_bytes());
        out.extend_from_slice(&self.chunk_index.to_be_bytes());
        out.extend_from_slice(&self.offset.to_be_bytes());
        out.extend_from_slice(&self.uncompressed_len.to_be_bytes());
        out.extend_from_slice(&self.chunk_blake3);
        push_bytes(&mut out, &self.data, crate::MAX_DATA_FRAME_BYTES)?;
        Ok(out)
    }

    /// Decodes `ChunkDataMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
        let chunk_index = c.read_u32()?;
        let offset = c.read_u64()?;
        let uncompressed_len = c.read_u32()?;
        let chunk_blake3 = c.read_array::<32>()?;
        let data = c.read_bytes(crate::MAX_DATA_FRAME_BYTES)?;
        c.finish()?;
        Ok(Self {
            transfer_id,
            chunk_index,
            offset,
            uncompressed_len,
            chunk_blake3,
            data,
        })
    }
}

/// Chunk receipt confirmation supporting selective retransmission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkAckMsg {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Chunk index being acknowledged.
    pub chunk_index: u32,
    /// True if written & BLAKE3-verified.
    pub ok: bool,
}

impl ChunkAckMsg {
    /// Encodes `ChunkAckMsg` into a fixed 21-byte payload.
    #[must_use]
    pub fn encode(&self) -> [u8; 21] {
        let mut out = [0u8; 21];
        out[0..16].copy_from_slice(self.transfer_id.as_bytes());
        out[16..20].copy_from_slice(&self.chunk_index.to_be_bytes());
        out[20] = u8::from(self.ok);
        out
    }

    /// Decodes `ChunkAckMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
        let chunk_index = c.read_u32()?;
        let ok = c.read_bool()?;
        c.finish()?;
        Ok(Self {
            transfer_id,
            chunk_index,
            ok,
        })
    }
}

/// Final completion frame carrying full-file BLAKE3 digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferCompleteMsg {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Final verified byte count.
    pub total_bytes: u64,
    /// Full-file BLAKE3 digest.
    pub file_blake3: [u8; 32],
}

impl TransferCompleteMsg {
    /// Encodes `TransferCompleteMsg`.
    #[must_use]
    pub fn encode(&self) -> [u8; 56] {
        let mut out = [0u8; 56];
        out[0..16].copy_from_slice(self.transfer_id.as_bytes());
        out[16..24].copy_from_slice(&self.total_bytes.to_be_bytes());
        out[24..56].copy_from_slice(&self.file_blake3);
        out
    }

    /// Decodes `TransferCompleteMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
        let total_bytes = c.read_u64()?;
        let file_blake3 = c.read_array::<32>()?;
        c.finish()?;
        Ok(Self {
            transfer_id,
            total_bytes,
            file_blake3,
        })
    }
}

/// Control command targeting an active transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TransferControlAction {
    /// Pause transfer and preserve partial state.
    Pause = 1,
    /// Resume transfer from bitmap.
    Resume = 2,
    /// Cancel transfer.
    Cancel = 3,
}

/// Control frame payload for pause/resume/cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferControlMsg {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// Requested action.
    pub action: TransferControlAction,
}

impl TransferControlMsg {
    /// Encodes `TransferControlMsg`.
    #[must_use]
    pub fn encode(&self) -> [u8; 17] {
        let mut out = [0u8; 17];
        out[0..16].copy_from_slice(self.transfer_id.as_bytes());
        out[16] = self.action as u8;
        out
    }

    /// Decodes `TransferControlMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
        let action = match c.read_u8()? {
            1 => TransferControlAction::Pause,
            2 => TransferControlAction::Resume,
            3 => TransferControlAction::Cancel,
            _ => {
                return Err(RustLinkError::new(
                    ErrorCode::MalformedFrame,
                    "unknown transfer control action",
                ));
            }
        };
        c.finish()?;
        Ok(Self {
            transfer_id,
            action,
        })
    }
}

/// Clipboard content kind byte on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ClipboardWireKind {
    /// UTF-8 plain text / URL.
    PlainText = 1,
    /// HTML markup.
    Html = 2,
    /// PNG/JPEG image bytes.
    Image = 3,
}

/// Wire encoding for clipboard events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardWireMsg {
    /// Unique event ID.
    pub event_id: EventId,
    /// Originating device ID.
    pub origin_device: DeviceId,
    /// Timestamp in Unix milliseconds.
    pub timestamp_ms: u64,
    /// BLAKE3 digest of payload bytes.
    pub content_hash: [u8; 32],
    /// OS privacy/sensitivity flag.
    pub marked_sensitive: bool,
    /// Payload kind.
    pub kind: ClipboardWireKind,
    /// MIME type string (empty for plain text).
    pub mime: String,
    /// Raw payload bytes.
    pub payload: Vec<u8>,
}

impl ClipboardWireMsg {
    /// Encodes `ClipboardWireMsg`.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let mut out = Vec::with_capacity(96usize.saturating_add(self.payload.len()));
        out.extend_from_slice(self.event_id.as_bytes());
        out.extend_from_slice(self.origin_device.as_bytes());
        out.extend_from_slice(&self.timestamp_ms.to_be_bytes());
        out.extend_from_slice(&self.content_hash);
        out.push(u8::from(self.marked_sensitive));
        out.push(self.kind as u8);
        push_bytes(&mut out, self.mime.as_bytes(), 64)?;
        push_bytes(&mut out, &self.payload, MAX_CLIPBOARD_WIRE_BYTES)?;
        Ok(out)
    }

    /// Decodes `ClipboardWireMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let event_id = EventId::from_bytes(c.read_array::<16>()?);
        let origin_device = DeviceId::from_bytes(c.read_array::<32>()?);
        let timestamp_ms = c.read_u64()?;
        let content_hash = c.read_array::<32>()?;
        let marked_sensitive = c.read_bool()?;
        let kind = match c.read_u8()? {
            1 => ClipboardWireKind::PlainText,
            2 => ClipboardWireKind::Html,
            3 => ClipboardWireKind::Image,
            _ => {
                return Err(RustLinkError::new(
                    ErrorCode::MalformedFrame,
                    "unknown clipboard wire kind",
                ));
            }
        };
        let mime = c.read_string(64)?;
        let payload = c.read_bytes(MAX_CLIPBOARD_WIRE_BYTES)?;
        c.finish()?;
        Ok(Self {
            event_id,
            origin_device,
            timestamp_ms,
            content_hash,
            marked_sensitive,
            kind,
            mime,
            payload,
        })
    }
}

/// Single file entry advertised inside a [`BatchOfferMsg`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchOfferItem {
    /// Unique transfer identifier assigned to this item.
    pub transfer_id: TransferId,
    /// Strictly validated safe relative path.
    pub relative_path: SafeRelativePath,
    /// File length in bytes.
    pub size_bytes: u64,
    /// Optional Unix modification timestamp in seconds.
    pub modified_unix_secs: Option<i64>,
}

/// Multi-file and folder batch offer sent over a control stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchOfferMsg {
    /// Unique batch identifier.
    pub batch_id: TransferId,
    /// Checked sum of `size_bytes` across all items in this offer.
    pub total_bytes: u64,
    /// Ordered list of items (`<= MAX_BATCH_ITEMS`).
    pub items: Vec<BatchOfferItem>,
}

impl BatchOfferMsg {
    /// Encodes `BatchOfferMsg` into bounded wire bytes (`<= MAX_CONTROL_FRAME_BYTES`).
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        if self.items.len() > MAX_BATCH_ITEMS {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "batch offer exceeds MAX_BATCH_ITEMS",
            ));
        }
        let count = u32::try_from(self.items.len()).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "batch item count overflow")
        })?;
        let mut computed_total = 0u64;
        for item in &self.items {
            computed_total = computed_total.checked_add(item.size_bytes).ok_or_else(|| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "batch total_bytes overflow")
            })?;
        }
        if computed_total != self.total_bytes {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "batch offer total_bytes does not match sum of item sizes",
            ));
        }
        let cap = 28usize.saturating_add(self.items.len().saturating_mul(64));
        let mut out = Vec::with_capacity(cap.min(crate::MAX_CONTROL_FRAME_BYTES));
        out.extend_from_slice(self.batch_id.as_bytes());
        out.extend_from_slice(&self.total_bytes.to_be_bytes());
        out.extend_from_slice(&count.to_be_bytes());
        for item in &self.items {
            out.extend_from_slice(item.transfer_id.as_bytes());
            out.extend_from_slice(&item.size_bytes.to_be_bytes());
            match item.modified_unix_secs {
                Some(ts) => {
                    out.push(1);
                    out.extend_from_slice(&ts.to_be_bytes());
                }
                None => out.push(0),
            }
            let path_str = item.relative_path.as_unix_string();
            push_bytes(&mut out, path_str.as_bytes(), 4096)?;
            if out.len() > crate::MAX_CONTROL_FRAME_BYTES {
                return Err(RustLinkError::new(
                    ErrorCode::MalformedFrame,
                    "encoded batch offer exceeds MAX_CONTROL_FRAME_BYTES",
                ));
            }
        }
        Ok(out)
    }

    /// Decodes and strictly validates `BatchOfferMsg` (enforcing item cap, frame cap, sum check,
    /// and [`SafeRelativePath`] validation on every item).
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        if bytes.len() > crate::MAX_CONTROL_FRAME_BYTES {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "batch offer payload exceeds MAX_CONTROL_FRAME_BYTES",
            ));
        }
        let mut c = Cursor::new(bytes);
        let batch_id = TransferId::from_bytes(c.read_array::<16>()?);
        let total_bytes = c.read_u64()?;
        let count_u32 = c.read_u32()?;
        let count = usize::try_from(count_u32).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "batch count exceeds usize")
        })?;
        if count > MAX_BATCH_ITEMS {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "batch offer item count exceeds MAX_BATCH_ITEMS",
            ));
        }
        let mut items = Vec::with_capacity(count.min(256));
        let mut computed_total = 0u64;
        for _ in 0..count {
            let transfer_id = TransferId::from_bytes(c.read_array::<16>()?);
            let size_bytes = c.read_u64()?;
            let has_mtime = c.read_bool()?;
            let modified_unix_secs = if has_mtime { Some(c.read_i64()?) } else { None };
            let raw_path = c.read_string(4096)?;
            let relative_path = SafeRelativePath::parse(&raw_path)?;
            computed_total = computed_total.checked_add(size_bytes).ok_or_else(|| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "batch total_bytes overflow")
            })?;
            items.push(BatchOfferItem {
                transfer_id,
                relative_path,
                size_bytes,
                modified_unix_secs,
            });
        }
        c.finish()?;
        if computed_total != total_bytes {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "batch offer total_bytes mismatch",
            ));
        }
        Ok(Self {
            batch_id,
            total_bytes,
            items,
        })
    }
}

/// Receiver response accepting or declining a [`BatchOfferMsg`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchAcceptMsg {
    /// Batch identifier matching the offer.
    pub batch_id: TransferId,
    /// True if the entire batch was approved.
    pub accepted: bool,
    /// Optional rejection reason or status label.
    pub reason: String,
}

impl BatchAcceptMsg {
    /// Encodes `BatchAcceptMsg`.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let mut out = Vec::with_capacity(32usize.saturating_add(self.reason.len()));
        out.extend_from_slice(self.batch_id.as_bytes());
        out.push(u8::from(self.accepted));
        push_bytes(&mut out, self.reason.as_bytes(), 256)?;
        Ok(out)
    }

    /// Decodes `BatchAcceptMsg`.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        let mut c = Cursor::new(bytes);
        let batch_id = TransferId::from_bytes(c.read_array::<16>()?);
        let accepted = c.read_bool()?;
        let reason = c.read_string(256)?;
        c.finish()?;
        Ok(Self {
            batch_id,
            accepted,
            reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_and_offer_and_chunk_roundtrip() -> RustLinkResult<()> {
        let hello = HelloMsg {
            device_id: DeviceId::from_bytes([3u8; 32]),
            alias: "WorkLaptop".to_owned(),
            kind: DeviceKind::Windows,
            capabilities: CapabilityFlags(CapabilityFlags::QUIC | CapabilityFlags::BLAKE3),
            listen_port: 53317,
        };
        assert_eq!(HelloMsg::decode(&hello.encode()?)?, hello);

        let offer = TransferOfferMsg {
            transfer_id: TransferId::from_bytes([9u8; 16]),
            relative_path: SafeRelativePath::parse("Docs/日本語.pdf")?,
            size_bytes: 5_000_000_000,
            modified_unix_secs: Some(1_760_000_000),
            chunk_size_bytes: 512 * 1024,
            file_blake3: [0xaa; 32],
            has_file_blake3: true,
        };
        assert_eq!(TransferOfferMsg::decode(&offer.encode()?)?, offer);

        let chunk = ChunkDataMsg {
            transfer_id: TransferId::from_bytes([9u8; 16]),
            chunk_index: 4,
            offset: 2048,
            uncompressed_len: 512,
            chunk_blake3: [0xbb; 32],
            data: vec![1, 2, 3, 4],
        };
        assert_eq!(ChunkDataMsg::decode(&chunk.encode()?)?, chunk);

        let ack = ChunkAckMsg {
            transfer_id: TransferId::from_bytes([9u8; 16]),
            chunk_index: 4,
            ok: true,
        };
        assert_eq!(ChunkAckMsg::decode(&ack.encode())?, ack);

        let clip = ClipboardWireMsg {
            event_id: EventId::from_bytes([1u8; 16]),
            origin_device: DeviceId::from_bytes([2u8; 32]),
            timestamp_ms: 42,
            content_hash: [0xcc; 32],
            marked_sensitive: false,
            kind: ClipboardWireKind::PlainText,
            mime: String::new(),
            payload: b"hello".to_vec(),
        };
        assert_eq!(ClipboardWireMsg::decode(&clip.encode()?)?, clip);
        Ok(())
    }

    #[test]
    fn reject_traversal_inside_wire_offer() -> RustLinkResult<()> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0u8; 16]); // transfer_id
        buf.extend_from_slice(&10u64.to_be_bytes()); // size
        buf.push(0); // no mtime
        buf.extend_from_slice(&65536u32.to_be_bytes()); // chunk_size
        buf.push(0); // no hash
        buf.extend_from_slice(&[0u8; 32]); // hash
        push_bytes(&mut buf, b"../evil.exe", 4096)?;
        assert_eq!(
            TransferOfferMsg::decode(&buf).map_err(|e| e.code),
            Err(ErrorCode::InvalidPath)
        );
        Ok(())
    }

    #[test]
    fn batch_offer_and_accept_roundtrip_and_limits() -> RustLinkResult<()> {
        let offer = BatchOfferMsg {
            batch_id: TransferId::from_bytes([7u8; 16]),
            total_bytes: 1250,
            items: vec![
                BatchOfferItem {
                    transfer_id: TransferId::from_bytes([1u8; 16]),
                    relative_path: SafeRelativePath::parse("Album/photo.jpg")?,
                    size_bytes: 1000,
                    modified_unix_secs: Some(1_760_000_001),
                },
                BatchOfferItem {
                    transfer_id: TransferId::from_bytes([2u8; 16]),
                    relative_path: SafeRelativePath::parse("Album/sub/notes.txt")?,
                    size_bytes: 250,
                    modified_unix_secs: None,
                },
            ],
        };
        let encoded = offer.encode()?;
        assert_eq!(BatchOfferMsg::decode(&encoded)?, offer);

        let accept = BatchAcceptMsg {
            batch_id: TransferId::from_bytes([7u8; 16]),
            accepted: true,
            reason: String::new(),
        };
        assert_eq!(BatchAcceptMsg::decode(&accept.encode()?)?, accept);

        // Reject item count > MAX_BATCH_ITEMS.
        let mut too_many = Vec::new();
        too_many.extend_from_slice(&[0u8; 16]);
        too_many.extend_from_slice(&0u64.to_be_bytes());
        let bad_count = u32::try_from(MAX_BATCH_ITEMS.saturating_add(1))
            .map_err(|_| RustLinkError::new(ErrorCode::ArithmeticOverflow, "overflow"))?;
        too_many.extend_from_slice(&bad_count.to_be_bytes());
        assert_eq!(
            BatchOfferMsg::decode(&too_many).map_err(|e| e.code),
            Err(ErrorCode::MalformedFrame)
        );

        // Reject payload > MAX_CONTROL_FRAME_BYTES.
        let oversized = vec![0u8; crate::MAX_CONTROL_FRAME_BYTES.saturating_add(1)];
        assert_eq!(
            BatchOfferMsg::decode(&oversized).map_err(|e| e.code),
            Err(ErrorCode::MalformedFrame)
        );

        // Reject traversal path inside batch item.
        let mut bad_path = Vec::new();
        bad_path.extend_from_slice(&[1u8; 16]);
        bad_path.extend_from_slice(&5u64.to_be_bytes());
        bad_path.extend_from_slice(&1u32.to_be_bytes());
        bad_path.extend_from_slice(&[2u8; 16]);
        bad_path.extend_from_slice(&5u64.to_be_bytes());
        bad_path.push(0);
        push_bytes(&mut bad_path, b"folder/../../evil.txt", 4096)?;
        assert_eq!(
            BatchOfferMsg::decode(&bad_path).map_err(|e| e.code),
            Err(ErrorCode::InvalidPath)
        );

        // Reject total_bytes mismatch.
        let mut bad_sum = Vec::new();
        bad_sum.extend_from_slice(&[1u8; 16]);
        bad_sum.extend_from_slice(&999u64.to_be_bytes());
        bad_sum.extend_from_slice(&1u32.to_be_bytes());
        bad_sum.extend_from_slice(&[2u8; 16]);
        bad_sum.extend_from_slice(&5u64.to_be_bytes());
        bad_sum.push(0);
        push_bytes(&mut bad_sum, b"folder/ok.txt", 4096)?;
        assert_eq!(
            BatchOfferMsg::decode(&bad_sum).map_err(|e| e.code),
            Err(ErrorCode::MalformedFrame)
        );

        Ok(())
    }
}
