//! Security policies and cryptographic trait boundaries for RustLink.
//!
//! **Important:** This crate intentionally contains **no custom cryptographic algorithms**.
//! Concrete implementations of [`CryptoProvider`], [`StreamingHasher`], and [`KeyStore`] must
//! delegate to established, audited crates (`ed25519-dalek`, `rustls`, `quinn`, `blake3`,
//! OS CSPRNG, Windows DPAPI, Android Keystore).

#![forbid(unsafe_code)]

pub mod identity;

pub use identity::{
    blake3_hash, device_id_from_cert_der, device_id_from_ed25519_pubkey,
    extract_ed25519_pubkey_from_cert_der, fast_tls_provider, pairing_sas_digest,
    verify_ed25519_signature, Blake3StreamingHasher, DeviceIdentity, PeerPinPolicy, RUSTLINK_ALPN,
};

use rustlink_core::{DeviceId, ErrorCode, RustLinkError, RustLinkResult};
use std::collections::BTreeMap;

/// 32-byte digest output (e.g., BLAKE3).
pub type Digest32 = [u8; 32];

/// Streaming cryptographic hasher contract (bound to `blake3` in production builds).
pub trait StreamingHasher {
    /// Feeds additional bytes into the running hash.
    fn update(&mut self, data: &[u8]);
    /// Finalizes and returns the 32-byte digest.
    fn finalize(self: Box<Self>) -> Digest32;
}

/// Cryptographic provider contract backed by established libraries only.
pub trait CryptoProvider: Send + Sync {
    /// Fills `out` from an OS cryptographically secure random number generator.
    fn fill_csprng(&self, out: &mut [u8]) -> RustLinkResult<()>;
    /// Returns the local persistent device identity fingerprint.
    fn local_device_id(&self) -> DeviceId;
    /// Signs a protocol transcript with the persistent identity key.
    fn sign_identity(&self, message: &[u8]) -> RustLinkResult<Vec<u8>>;
    /// Verifies a peer's signature over a protocol transcript.
    fn verify_peer_signature(
        &self,
        peer_id: &DeviceId,
        message: &[u8],
        signature: &[u8],
    ) -> RustLinkResult<()>;
    /// Constructs a new streaming BLAKE3 hasher.
    fn new_hasher(&self) -> Box<dyn StreamingHasher>;
}

/// OS-protected key storage contract (Windows DPAPI / Android Keystore).
pub trait KeyStore: Send + Sync {
    /// Stores an encrypted/protected secret blob under `slot`.
    fn store_secret(&self, slot: &str, bytes: &[u8]) -> RustLinkResult<()>;
    /// Loads a protected secret blob from `slot`.
    fn load_secret(&self, slot: &str) -> RustLinkResult<Option<Vec<u8>>>;
    /// Deletes a protected secret blob from `slot`.
    fn delete_secret(&self, slot: &str) -> RustLinkResult<()>;
    /// Returns true if the backend is hardware-backed or OS-key-protected.
    fn is_os_protected(&self) -> bool;
}

/// 64-entry sliding window preventing replayed sequence numbers.
#[derive(Debug, Clone, Default)]
pub struct ReplayWindow {
    highest_seq: u64,
    bitmap: u64,
    initialized: bool,
}

impl ReplayWindow {
    /// Creates an empty replay window.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest_seq: 0,
            bitmap: 0,
            initialized: false,
        }
    }

    /// Checks and records `seq`, returning `true` if fresh and `false` if replayed or too old.
    pub fn check_and_record(&mut self, seq: u64) -> bool {
        if !self.initialized {
            self.initialized = true;
            self.highest_seq = seq;
            self.bitmap = 1;
            return true;
        }
        if seq > self.highest_seq {
            let shift = seq.saturating_sub(self.highest_seq);
            self.bitmap = if shift >= 64 {
                1
            } else {
                (self.bitmap << shift) | 1
            };
            self.highest_seq = seq;
            true
        } else {
            let diff = self.highest_seq.saturating_sub(seq);
            if diff >= 64 {
                return false;
            }
            let mask = 1u64 << diff;
            if (self.bitmap & mask) != 0 {
                return false;
            }
            self.bitmap |= mask;
            true
        }
    }
}

/// Token-bucket rate limiter protecting against flooding and brute-force pairing attempts.
#[derive(Debug, Clone)]
pub struct TokenBucket {
    capacity: u32,
    tokens: u32,
    refill_per_sec: u32,
    last_refill_ms: u64,
}

impl TokenBucket {
    /// Creates a new token bucket starting full at `capacity`.
    #[must_use]
    pub const fn new(capacity: u32, refill_per_sec: u32, now_ms: u64) -> Self {
        Self {
            capacity,
            tokens: capacity,
            refill_per_sec,
            last_refill_ms: now_ms,
        }
    }

    /// Attempts to consume `cost` tokens at timestamp `now_ms`.
    pub fn allow(&mut self, cost: u32, now_ms: u64) -> bool {
        if now_ms > self.last_refill_ms {
            let elapsed_ms = now_ms.saturating_sub(self.last_refill_ms);
            let refill_u64 = u64::from(self.refill_per_sec)
                .saturating_mul(elapsed_ms)
                .saturating_div(1000);
            if refill_u64 > 0 {
                let add = u32::try_from(refill_u64).unwrap_or(u32::MAX);
                self.tokens = self.tokens.saturating_add(add).min(self.capacity);
                self.last_refill_ms = now_ms;
            }
        }
        if self.tokens >= cost {
            self.tokens = self.tokens.saturating_sub(cost);
            true
        } else {
            false
        }
    }
}

/// Trust state of a known peer device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedPeer {
    /// Persistent cryptographic device identity.
    pub device_id: DeviceId,
    /// User-visible device label.
    pub display_name: String,
    /// Whether this peer may auto-send files without per-transfer prompts.
    pub allow_quick_send: bool,
    /// Whether clipboard sync is enabled for this peer.
    pub allow_clipboard: bool,
    /// Unix timestamp (seconds) when paired.
    pub paired_at_unix_secs: u64,
    /// Whether the user has revoked this device.
    pub revoked: bool,
}

/// In-memory trust store enforcing explicit pairing and revocation.
#[derive(Debug, Clone, Default)]
pub struct TrustStore {
    peers: BTreeMap<DeviceId, TrustedPeer>,
}

impl TrustStore {
    /// Creates an empty trust store.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            peers: BTreeMap::new(),
        }
    }

    /// Adds or updates a trusted peer.
    pub fn trust(&mut self, peer: TrustedPeer) {
        self.peers.insert(peer.device_id, peer);
    }

    /// Revokes a previously trusted peer (blocks transfers and clipboard immediately).
    pub fn revoke(&mut self, id: &DeviceId) -> RustLinkResult<()> {
        let entry = self
            .peers
            .get_mut(id)
            .ok_or_else(|| RustLinkError::new(ErrorCode::UnauthorizedPeer, "unknown peer"))?;
        entry.revoked = true;
        entry.allow_quick_send = false;
        entry.allow_clipboard = false;
        Ok(())
    }

    /// Returns true if `id` is trusted and not revoked.
    #[must_use]
    pub fn is_trusted(&self, id: &DeviceId) -> bool {
        self.peers.get(id).is_some_and(|p| !p.revoked)
    }

    /// Checks whether clipboard events from `id` are permitted.
    #[must_use]
    pub fn can_sync_clipboard(&self, id: &DeviceId) -> bool {
        self.peers
            .get(id)
            .is_some_and(|p| !p.revoked && p.allow_clipboard)
    }

    /// Lists all peers (including revoked for audit UI).
    #[must_use]
    pub fn peers(&self) -> Vec<&TrustedPeer> {
        self.peers.values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_window_blocks_duplicates_and_stale_seqs() {
        let mut w = ReplayWindow::new();
        assert!(w.check_and_record(10));
        assert!(!w.check_and_record(10));
        assert!(w.check_and_record(8));
        assert!(!w.check_and_record(8));
        assert!(w.check_and_record(100));
        assert!(!w.check_and_record(10));
        assert!(w.check_and_record(99));
    }

    #[test]
    fn token_bucket_limits_and_refills() {
        let mut tb = TokenBucket::new(3, 1, 0);
        assert!(tb.allow(1, 0));
        assert!(tb.allow(1, 0));
        assert!(tb.allow(1, 0));
        assert!(!tb.allow(1, 500));
        assert!(tb.allow(1, 1000));
    }

    #[test]
    fn revoked_peer_loses_trust_and_clipboard() {
        let id = DeviceId::from_bytes([7u8; 32]);
        let mut store = TrustStore::new();
        store.trust(TrustedPeer {
            device_id: id,
            display_name: "Pixel".to_owned(),
            allow_quick_send: true,
            allow_clipboard: true,
            paired_at_unix_secs: 100,
            revoked: false,
        });
        assert!(store.is_trusted(&id));
        assert!(store.can_sync_clipboard(&id));
        assert!(store.revoke(&id).is_ok());
        assert!(!store.is_trusted(&id));
        assert!(!store.can_sync_clipboard(&id));
    }
}
