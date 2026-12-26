//! Strongly typed identifiers used across RustLink.

use core::fmt;

/// Error returned when decoding a fixed-size hexadecimal identifier fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexDecodeError {
    /// Input length did not match expected hex length.
    InvalidLength {
        /// Expected number of hex characters.
        expected: usize,
        /// Actual number of hex characters.
        actual: usize,
    },
    /// Input contained a non-hex ASCII byte.
    InvalidByte(u8),
}

impl fmt::Display for HexDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { expected, actual } => {
                write!(f, "invalid hex length: expected {expected}, got {actual}")
            }
            Self::InvalidByte(b) => write!(f, "invalid hex byte: 0x{b:02x}"),
        }
    }
}

impl std::error::Error for HexDecodeError {}

fn hex_val(b: u8) -> Result<u8, HexDecodeError> {
    match b {
        b'0'..=b'9' => Ok(b.saturating_sub(b'0')),
        b'a'..=b'f' => Ok(b.saturating_sub(b'a').saturating_add(10)),
        b'A'..=b'F' => Ok(b.saturating_sub(b'A').saturating_add(10)),
        _ => Err(HexDecodeError::InvalidByte(b)),
    }
}

fn decode_hex<const N: usize>(s: &str) -> Result<[u8; N], HexDecodeError> {
    let expected = N.checked_mul(2).ok_or(HexDecodeError::InvalidLength {
        expected: usize::MAX,
        actual: s.len(),
    })?;
    let bytes = s.as_bytes();
    if bytes.len() != expected {
        return Err(HexDecodeError::InvalidLength {
            expected,
            actual: bytes.len(),
        });
    }
    let mut out = [0u8; N];
    for (idx, dst) in out.iter_mut().enumerate() {
        let hi_i = idx.checked_mul(2).ok_or(HexDecodeError::InvalidLength {
            expected,
            actual: bytes.len(),
        })?;
        let lo_i = hi_i.checked_add(1).ok_or(HexDecodeError::InvalidLength {
            expected,
            actual: bytes.len(),
        })?;
        let hi = hex_val(bytes[hi_i])?;
        let lo = hex_val(bytes[lo_i])?;
        *dst = (hi << 4) | lo;
    }
    Ok(out)
}

fn write_hex(bytes: &[u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for b in bytes {
        write!(f, "{b:02x}")?;
    }
    Ok(())
}

macro_rules! define_id {
    ($(#[$doc:meta])* $name:ident, $len:expr) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; $len]);

        impl $name {
            /// Byte length of this identifier.
            pub const LEN: usize = $len;

            /// Constructs an identifier from raw bytes.
            #[must_use]
            pub const fn from_bytes(bytes: [u8; $len]) -> Self {
                Self(bytes)
            }

            /// Returns the underlying bytes.
            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; $len] {
                &self.0
            }

            /// Returns true if all bytes are zero.
            #[must_use]
            pub fn is_zero(&self) -> bool {
                self.0.iter().all(|b| *b == 0)
            }

            /// Parses an identifier from a lowercase or uppercase hex string.
            pub fn from_hex(s: &str) -> Result<Self, HexDecodeError> {
                decode_hex::<$len>(s).map(Self)
            }

            /// Encodes the identifier as lowercase hexadecimal.
            #[must_use]
            pub fn to_hex(&self) -> String {
                let mut out = String::with_capacity(Self::LEN.saturating_mul(2));
                for b in &self.0 {
                    use core::fmt::Write;
                    let _ = write!(&mut out, "{b:02x}");
                }
                out
            }

            /// Returns a shortened display fingerprint (first 4 bytes, 8 hex chars).
            #[must_use]
            pub fn short_hex(&self) -> String {
                let slice = &self.0[..self.0.len().min(4)];
                let mut out = String::with_capacity(slice.len().saturating_mul(2));
                for b in slice {
                    use core::fmt::Write;
                    let _ = write!(&mut out, "{b:02x}");
                }
                out
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write_hex(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.short_hex())
            }
        }
    };
}

define_id!(
    /// Persistent cryptographic device identity (32-byte public key digest / fingerprint).
    DeviceId,
    32
);

define_id!(
    /// Unique identifier for an authenticated logical session across transport switches.
    SessionId,
    16
);

define_id!(
    /// Ephemeral identifier for a single-use pairing session.
    PairingSessionId,
    16
);

define_id!(
    /// Unique identifier for a file or folder transfer.
    TransferId,
    16
);

define_id!(
    /// Unique identifier for a clipboard synchronization event.
    EventId,
    16
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_device_id_hex() {
        let mut bytes = [0u8; 32];
        bytes[0] = 0xab;
        bytes[31] = 0xcd;
        let id = DeviceId::from_bytes(bytes);
        let hex = id.to_hex();
        let parsed = DeviceId::from_hex(&hex);
        assert_eq!(parsed, Ok(id));
        assert_eq!(id.short_hex(), "ab000000");
        assert!(!id.is_zero());
    }

    #[test]
    fn reject_invalid_hex() {
        assert_eq!(
            TransferId::from_hex("1234"),
            Err(HexDecodeError::InvalidLength {
                expected: 32,
                actual: 4
            })
        );
        let bad = "zz".repeat(16);
        assert_eq!(
            TransferId::from_hex(&bad),
            Err(HexDecodeError::InvalidByte(b'z'))
        );
    }
}
