//! Versioned, bounded binary wire framing for RustLink control and data streams.

#![forbid(unsafe_code)]

pub mod messages;

pub use messages::{
    BatchAcceptMsg, BatchOfferItem, BatchOfferMsg, ChunkAckMsg, ChunkDataMsg, ClipboardWireKind,
    ClipboardWireMsg, HelloMsg, TransferAcceptMsg, TransferCompleteMsg, TransferControlAction,
    TransferControlMsg, TransferOfferMsg, MAX_BATCH_ITEMS,
};

use rustlink_core::{
    ErrorCode, ProtocolVersion, RustLinkError, RustLinkResult, PROTOCOL_VERSION_CURRENT,
};

/// Four-byte protocol magic header (`"RSLK"`).
pub const FRAME_MAGIC: [u8; 4] = *b"RSLK";

/// Fixed wire header size in bytes.
pub const FRAME_HEADER_LEN: usize = 20;

/// Strict maximum payload size for control/clipboard frames (1 MiB).
pub const MAX_CONTROL_FRAME_BYTES: usize = 1024 * 1024;

/// Strict maximum payload size for chunk data frames (16 MiB).
pub const MAX_DATA_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Wire frame type discriminator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FrameType {
    /// Initial handshake & capability negotiation.
    Hello = 1,
    /// Mutual auth challenge.
    AuthChallenge = 2,
    /// Mutual auth response.
    AuthResponse = 3,
    /// Keepalive ping.
    Ping = 4,
    /// Keepalive pong.
    Pong = 5,
    /// File/folder transfer offer metadata.
    TransferOffer = 10,
    /// Receiver accepts offer (with resume bitmaps).
    TransferAccept = 11,
    /// Receiver rejects offer.
    TransferReject = 12,
    /// Binary chunk data payload.
    ChunkData = 13,
    /// Chunk acknowledgment (supports selective retransmission).
    ChunkAck = 14,
    /// Transfer completion & integrity summary.
    TransferComplete = 15,
    /// Pause, resume, or cancel control command.
    TransferControl = 16,
    /// Multi-file and folder batch transfer offer metadata.
    BatchOffer = 17,
    /// Multi-stream parallel striped TCP+TLS 1.3 lane header.
    StripeLane = 18,
    /// Receiver acceptance or rejection of a batch offer.
    BatchAccept = 19,
    /// Clipboard synchronization event.
    ClipboardEvent = 20,
    /// Structured protocol error frame.
    Error = 250,
    /// Graceful session shutdown.
    Close = 255,
}

impl FrameType {
    /// Decodes a raw byte into a [`FrameType`].
    pub fn from_u8(val: u8) -> RustLinkResult<Self> {
        match val {
            1 => Ok(Self::Hello),
            2 => Ok(Self::AuthChallenge),
            3 => Ok(Self::AuthResponse),
            4 => Ok(Self::Ping),
            5 => Ok(Self::Pong),
            10 => Ok(Self::TransferOffer),
            11 => Ok(Self::TransferAccept),
            12 => Ok(Self::TransferReject),
            13 => Ok(Self::ChunkData),
            14 => Ok(Self::ChunkAck),
            15 => Ok(Self::TransferComplete),
            16 => Ok(Self::TransferControl),
            17 => Ok(Self::BatchOffer),
            18 => Ok(Self::StripeLane),
            19 => Ok(Self::BatchAccept),
            20 => Ok(Self::ClipboardEvent),
            250 => Ok(Self::Error),
            255 => Ok(Self::Close),
            _ => Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                format!("unknown frame type byte: {val}"),
            )),
        }
    }

    /// Returns the strict upper bound on payload bytes permitted for this frame type.
    #[must_use]
    pub const fn max_payload_bytes(self) -> usize {
        match self {
            Self::ChunkData => MAX_DATA_FRAME_BYTES,
            _ => MAX_CONTROL_FRAME_BYTES,
        }
    }
}

/// Wire header flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct FrameFlags(pub u8);

impl FrameFlags {
    /// Payload is compressed with Zstandard.
    pub const COMPRESSED: u8 = 1 << 0;
    /// High-priority interactive/clipboard frame.
    pub const PRIORITY_HIGH: u8 = 1 << 1;
    /// Final frame of a logical stream.
    pub const END_OF_STREAM: u8 = 1 << 2;
    /// Payload carries application-layer AEAD ciphertext.
    pub const ENCRYPTED_APP: u8 = 1 << 3;

    /// Checks whether all bits in `flag` are set.
    #[must_use]
    pub const fn contains(self, flag: u8) -> bool {
        (self.0 & flag) == flag
    }
}

/// Decoded 20-byte frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    /// Protocol version.
    pub version: ProtocolVersion,
    /// Frame type.
    pub frame_type: FrameType,
    /// Bit flags.
    pub flags: FrameFlags,
    /// Logical multiplexed stream ID (`0` = control/clipboard).
    pub stream_id: u64,
    /// Payload byte length.
    pub payload_len: u32,
}

impl FrameHeader {
    /// Encodes the header into a fixed 20-byte big-endian buffer.
    #[must_use]
    pub fn encode(&self) -> [u8; FRAME_HEADER_LEN] {
        let mut buf = [0u8; FRAME_HEADER_LEN];
        buf[0..4].copy_from_slice(&FRAME_MAGIC);
        buf[4] = self.version.major;
        buf[5] = self.version.minor;
        buf[6] = self.frame_type as u8;
        buf[7] = self.flags.0;
        buf[8..16].copy_from_slice(&self.stream_id.to_be_bytes());
        buf[16..20].copy_from_slice(&self.payload_len.to_be_bytes());
        buf
    }

    /// Strictly parses and validates a 20-byte frame header against version and size caps.
    pub fn decode(bytes: &[u8]) -> RustLinkResult<Self> {
        if bytes.len() < FRAME_HEADER_LEN {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "truncated frame header",
            ));
        }
        if bytes[0..4] != FRAME_MAGIC {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "invalid frame magic",
            ));
        }
        let version = ProtocolVersion {
            major: bytes[4],
            minor: bytes[5],
        };
        if !version.is_compatible_with(PROTOCOL_VERSION_CURRENT) {
            return Err(RustLinkError::new(
                ErrorCode::IncompatibleProtocol,
                format!("unsupported protocol major version {}", version.major),
            ));
        }
        let frame_type = FrameType::from_u8(bytes[6])?;
        let flags = FrameFlags(bytes[7]);
        let mut stream_bytes = [0u8; 8];
        stream_bytes.copy_from_slice(&bytes[8..16]);
        let stream_id = u64::from_be_bytes(stream_bytes);
        let mut len_bytes = [0u8; 4];
        len_bytes.copy_from_slice(&bytes[16..20]);
        let payload_len = u32::from_be_bytes(len_bytes);
        let payload_usize = usize::try_from(payload_len).map_err(|_| {
            RustLinkError::new(
                ErrorCode::ArithmeticOverflow,
                "payload length exceeds usize",
            )
        })?;
        if payload_usize > frame_type.max_payload_bytes() {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "frame payload exceeds permitted upper bound",
            ));
        }
        Ok(Self {
            version,
            frame_type,
            flags,
            stream_id,
            payload_len,
        })
    }
}

/// Complete framed message owning its bounded payload buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Header metadata.
    pub header: FrameHeader,
    /// Payload bytes.
    pub payload: Vec<u8>,
}

impl Frame {
    /// Constructs a validated frame.
    pub fn new(
        frame_type: FrameType,
        flags: FrameFlags,
        stream_id: u64,
        payload: Vec<u8>,
    ) -> RustLinkResult<Self> {
        if payload.len() > frame_type.max_payload_bytes() {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "payload exceeds maximum allowed frame size",
            ));
        }
        let payload_len = u32::try_from(payload.len()).map_err(|_| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "payload length exceeds u32")
        })?;
        Ok(Self {
            header: FrameHeader {
                version: PROTOCOL_VERSION_CURRENT,
                frame_type,
                flags,
                stream_id,
                payload_len,
            },
            payload,
        })
    }

    /// Encodes header + payload into a contiguous byte vector.
    pub fn encode(&self) -> RustLinkResult<Vec<u8>> {
        let total = FRAME_HEADER_LEN
            .checked_add(self.payload.len())
            .ok_or_else(|| {
                RustLinkError::new(ErrorCode::ArithmeticOverflow, "frame size overflow")
            })?;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&self.header.encode());
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decodes a single frame from a byte slice, returning `(frame, bytes_consumed)`.
    pub fn decode(input: &[u8]) -> RustLinkResult<(Self, usize)> {
        let header = FrameHeader::decode(input)?;
        let payload_len = usize::try_from(header.payload_len).map_err(|_| {
            RustLinkError::new(
                ErrorCode::ArithmeticOverflow,
                "payload length exceeds usize",
            )
        })?;
        let total = FRAME_HEADER_LEN.checked_add(payload_len).ok_or_else(|| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "frame length overflow")
        })?;
        if input.len() < total {
            return Err(RustLinkError::new(
                ErrorCode::MalformedFrame,
                "truncated frame payload",
            ));
        }
        let payload = input[FRAME_HEADER_LEN..total].to_vec();
        Ok((Self { header, payload }, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip() {
        let frame = Frame::new(
            FrameType::ClipboardEvent,
            FrameFlags(FrameFlags::PRIORITY_HIGH | FrameFlags::ENCRYPTED_APP),
            0,
            b"hello".to_vec(),
        );
        assert!(frame.is_ok());
        if let Ok(f) = frame {
            let encoded = f.encode();
            assert!(encoded.is_ok());
            if let Ok(bytes) = encoded {
                let decoded = Frame::decode(&bytes);
                assert_eq!(decoded, Ok((f, bytes.len())));
            }
        }
    }

    #[test]
    fn reject_bad_magic_version_and_oversized_control() {
        let mut bad_magic = [0u8; FRAME_HEADER_LEN];
        bad_magic[0..4].copy_from_slice(b"NOPE");
        assert!(FrameHeader::decode(&bad_magic).is_err());

        let bad_ver = FrameHeader {
            version: ProtocolVersion { major: 9, minor: 0 },
            frame_type: FrameType::Ping,
            flags: FrameFlags::default(),
            stream_id: 0,
            payload_len: 0,
        }
        .encode();
        assert_eq!(
            FrameHeader::decode(&bad_ver).map_err(|e| e.code),
            Err(ErrorCode::IncompatibleProtocol)
        );

        let oversized = FrameHeader {
            version: PROTOCOL_VERSION_CURRENT,
            frame_type: FrameType::Ping,
            flags: FrameFlags::default(),
            stream_id: 0,
            payload_len: (MAX_CONTROL_FRAME_BYTES as u32).saturating_add(1),
        }
        .encode();
        assert_eq!(
            FrameHeader::decode(&oversized).map_err(|e| e.code),
            Err(ErrorCode::MalformedFrame)
        );
    }

    #[test]
    fn batch_frame_types_roundtrip() -> RustLinkResult<()> {
        assert_eq!(FrameType::from_u8(17)?, FrameType::BatchOffer);
        assert_eq!(FrameType::from_u8(19)?, FrameType::BatchAccept);
        assert_eq!(
            FrameType::BatchOffer.max_payload_bytes(),
            MAX_CONTROL_FRAME_BYTES
        );
        assert_eq!(
            FrameType::BatchAccept.max_payload_bytes(),
            MAX_CONTROL_FRAME_BYTES
        );
        Ok(())
    }
}
