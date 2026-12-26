//! Production cryptography backed exclusively by `ring`, `blake3`, `rcgen`, and `rustls`.
//!
//! Zero custom cryptographic algorithms are defined here.

use crate::{CryptoProvider, Digest32, StreamingHasher};
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ED25519};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair as RingKeyPair, UnparsedPublicKey, ED25519};
use rustlink_core::{DeviceId, ErrorCode, RustLinkError, RustLinkResult};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    verify_tls12_signature, verify_tls13_signature, CryptoProvider as RustlsCryptoProvider,
};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, Error as TlsError, SignatureScheme};
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use std::sync::Arc;

/// ALPN identifier negotiated by both QUIC and TCP/TLS 1.3 transports.
pub const RUSTLINK_ALPN: &[u8] = b"rustlink/1";

/// Computes a BLAKE3 32-byte digest of `data`.
#[must_use]
pub fn blake3_hash(data: &[u8]) -> Digest32 {
    *blake3::hash(data).as_bytes()
}

/// Computes the deterministic [`DeviceId`] fingerprint from an Ed25519 certificate's public key.
///
/// Extracts the raw 32-byte Ed25519 public key from a SubjectPublicKeyInfo (DER) inside an X.509
/// certificate using the OID `1.3.101.112` (`06 03 2b 65 70 03 21 00 <32-byte-pubkey>`).
pub fn extract_ed25519_pubkey_from_cert_der(cert_der: &[u8]) -> RustLinkResult<[u8; 32]> {
    const ED25519_SPKI_PREFIX: [u8; 8] = [0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
    let pos = cert_der
        .windows(ED25519_SPKI_PREFIX.len())
        .position(|w| w == ED25519_SPKI_PREFIX)
        .ok_or_else(|| {
            RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                "peer certificate does not carry an Ed25519 public key",
            )
        })?;
    let key_start = pos
        .checked_add(ED25519_SPKI_PREFIX.len())
        .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "spki offset overflow"))?;
    let key_end = key_start.checked_add(32).ok_or_else(|| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "spki end offset overflow")
    })?;
    if key_end > cert_der.len() {
        return Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "truncated Ed25519 public key in peer certificate",
        ));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&cert_der[key_start..key_end]);
    Ok(out)
}

/// Derives a peer [`DeviceId`] from an Ed25519 or ECDSA P-256 X.509 certificate DER buffer.
///
/// Supports Ed25519 (Rust nodes / Android 13+) and ECDSA P-256 (Android 10–12 hardware Keystore).
pub fn device_id_from_cert_der(cert_der: &[u8]) -> RustLinkResult<DeviceId> {
    if let Ok(ed_pk) = extract_ed25519_pubkey_from_cert_der(cert_der) {
        return Ok(device_id_from_ed25519_pubkey(&ed_pk));
    }
    const P256_SPKI_PREFIX: [u8; 13] = [
        0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    let pos = cert_der
        .windows(P256_SPKI_PREFIX.len())
        .position(|w| w == P256_SPKI_PREFIX)
        .ok_or_else(|| {
            RustLinkError::new(
                ErrorCode::UnauthorizedPeer,
                "peer certificate does not carry a supported Ed25519 or P-256 public key",
            )
        })?;
    let start = pos.checked_add(P256_SPKI_PREFIX.len()).ok_or_else(|| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "p256 spki offset overflow")
    })?;
    let end = start.checked_add(65).ok_or_else(|| {
        RustLinkError::new(ErrorCode::ArithmeticOverflow, "p256 spki end overflow")
    })?;
    if end > cert_der.len() || cert_der[start] != 0x04 {
        return Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "invalid uncompressed ECDSA P-256 point in peer certificate",
        ));
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"rustlink-device-id-p256-v1");
    hasher.update(&cert_der[start..end]);
    Ok(DeviceId::from_bytes(*hasher.finalize().as_bytes()))
}

/// Derives the persistent [`DeviceId`] from a raw 32-byte Ed25519 public key using BLAKE3.
#[must_use]
pub fn device_id_from_ed25519_pubkey(pubkey: &[u8; 32]) -> DeviceId {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"rustlink-device-id-v1");
    hasher.update(pubkey);
    DeviceId::from_bytes(*hasher.finalize().as_bytes())
}

/// Derives a mutual Short Authentication String digest from both device IDs and a pairing nonce.
#[must_use]
pub fn pairing_sas_digest(a: &DeviceId, b: &DeviceId, nonce: &[u8; 16]) -> [u8; 32] {
    let (first, second) = if a <= b { (a, b) } else { (b, a) };
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"rustlink-sas-v1");
    hasher.update(first.as_bytes());
    hasher.update(second.as_bytes());
    hasher.update(nonce);
    *hasher.finalize().as_bytes()
}

/// Streaming BLAKE3 hasher implementing [`StreamingHasher`].
pub struct Blake3StreamingHasher {
    inner: blake3::Hasher,
}

impl Blake3StreamingHasher {
    /// Creates a new BLAKE3 hasher.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: blake3::Hasher::new(),
        }
    }
}

impl Default for Blake3StreamingHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingHasher for Blake3StreamingHasher {
    fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }

    fn finalize(self: Box<Self>) -> Digest32 {
        *self.inner.finalize().as_bytes()
    }
}

/// Persistent Ed25519 cryptographic device identity + self-signed X.509 certificate for TLS 1.3.
pub struct DeviceIdentity {
    pkcs8_der: Vec<u8>,
    cert_der: Vec<u8>,
    pubkey: [u8; 32],
    device_id: DeviceId,
    alias: String,
    rng: SystemRandom,
}

/// Builds a `rustls::CryptoProvider` preferring hardware-accelerated `TLS13_AES_128_GCM_SHA256`
/// (10 AES rounds + SHA-256) ahead of AES-256-GCM while keeping ChaCha20-Poly1305 fallback.
#[must_use]
pub fn fast_tls_provider() -> Arc<RustlsCryptoProvider> {
    // `ring` is intentionally selected for portable MinGW64/Android builds without `nasm`.
    #[allow(deprecated)]
    let mut provider = rustls::crypto::ring::default_provider();
    provider.cipher_suites.sort_by_key(|cs| match cs.suite() {
        rustls::CipherSuite::TLS13_AES_128_GCM_SHA256 => 0u8,
        rustls::CipherSuite::TLS13_CHACHA20_POLY1305_SHA256 => 1u8,
        rustls::CipherSuite::TLS13_AES_256_GCM_SHA384 => 2u8,
        _ => 3u8,
    });
    Arc::new(provider)
}

impl DeviceIdentity {
    /// Generates a brand-new Ed25519 device identity using the OS CSPRNG.
    pub fn generate(alias: &str) -> RustLinkResult<Self> {
        let kp = KeyPair::generate_for(&PKCS_ED25519).map_err(|e| {
            RustLinkError::new(
                ErrorCode::InvalidConfig,
                format!("Ed25519 key generation failed: {e}"),
            )
        })?;
        let pkcs8_der = kp.serialize_der();
        Self::from_pkcs8_der(pkcs8_der, alias)
    }

    /// Reconstructs a persistent [`DeviceIdentity`] from stored PKCS#8 DER bytes.
    pub fn from_pkcs8_der(pkcs8_der: Vec<u8>, alias: &str) -> RustLinkResult<Self> {
        let ring_kp = Ed25519KeyPair::from_pkcs8(&pkcs8_der).map_err(|_| {
            RustLinkError::new(ErrorCode::CorruptedState, "invalid Ed25519 PKCS#8 key")
        })?;
        let mut pubkey = [0u8; 32];
        pubkey.copy_from_slice(ring_kp.public_key().as_ref());
        let device_id = device_id_from_ed25519_pubkey(&pubkey);

        let rc_kp = KeyPair::try_from(pkcs8_der.as_slice()).map_err(|e| {
            RustLinkError::new(
                ErrorCode::CorruptedState,
                format!("failed to parse identity key for certificate: {e}"),
            )
        })?;
        let mut params = CertificateParams::new(vec!["rustlink.local".to_owned()])
            .map_err(|e| RustLinkError::new(ErrorCode::InvalidConfig, e.to_string()))?;
        let mut dn = DistinguishedName::new();
        dn.push(
            DnType::CommonName,
            format!("rustlink-{}", device_id.short_hex()),
        );
        params.distinguished_name = dn;
        let cert = params.self_signed(&rc_kp).map_err(|e| {
            RustLinkError::new(
                ErrorCode::InvalidConfig,
                format!("self-signed certificate creation failed: {e}"),
            )
        })?;

        Ok(Self {
            pkcs8_der,
            cert_der: cert.der().to_vec(),
            pubkey,
            device_id,
            alias: alias.to_owned(),
            rng: SystemRandom::new(),
        })
    }

    /// Returns the raw PKCS#8 DER private key (persist ONLY inside OS KeyStore / DPAPI).
    #[must_use]
    pub fn pkcs8_der(&self) -> &[u8] {
        &self.pkcs8_der
    }

    /// Returns the X.509 certificate chain DER bytes.
    #[must_use]
    pub fn cert_der(&self) -> CertificateDer<'static> {
        CertificateDer::from(self.cert_der.clone())
    }

    /// Returns the private key DER handle for `rustls`.
    #[must_use]
    pub fn private_key_der(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.pkcs8_der.clone()))
    }

    /// Returns the local Ed25519 public key bytes.
    #[must_use]
    pub const fn public_key(&self) -> &[u8; 32] {
        &self.pubkey
    }

    /// Returns the local device alias.
    #[must_use]
    pub fn alias(&self) -> &str {
        &self.alias
    }

    /// Generates `N` OS-CSPRNG bytes.
    pub fn random_bytes<const N: usize>(&self) -> RustLinkResult<[u8; N]> {
        let mut out = [0u8; N];
        self.rng.fill(&mut out).map_err(|_| {
            RustLinkError::new(ErrorCode::IoError, "OS CSPRNG failed to generate entropy")
        })?;
        Ok(out)
    }

    /// Builds a `rustls::ClientConfig` enforcing TLS 1.3 + mutual client cert + fingerprint pinning.
    pub fn build_tls_client_config(
        &self,
        policy: Arc<PeerPinPolicy>,
    ) -> RustLinkResult<rustls::ClientConfig> {
        let provider = fast_tls_provider();
        let verifier = Arc::new(RustLinkCertVerifier {
            policy,
            crypto_provider: provider.clone(),
        });
        let mut cfg = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| RustLinkError::new(ErrorCode::InvalidConfig, e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_client_auth_cert(vec![self.cert_der()], self.private_key_der())
            .map_err(|e| RustLinkError::new(ErrorCode::InvalidConfig, e.to_string()))?;
        cfg.alpn_protocols = vec![RUSTLINK_ALPN.to_vec()];
        Ok(cfg)
    }

    /// Builds a `rustls::ServerConfig` enforcing TLS 1.3 + mutual client cert verification.
    pub fn build_tls_server_config(
        &self,
        policy: Arc<PeerPinPolicy>,
    ) -> RustLinkResult<rustls::ServerConfig> {
        let provider = fast_tls_provider();
        let verifier = Arc::new(RustLinkCertVerifier {
            policy,
            crypto_provider: provider.clone(),
        });
        let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| RustLinkError::new(ErrorCode::InvalidConfig, e.to_string()))?
            .with_client_cert_verifier(verifier)
            .with_single_cert(vec![self.cert_der()], self.private_key_der())
            .map_err(|e| RustLinkError::new(ErrorCode::InvalidConfig, e.to_string()))?;
        cfg.alpn_protocols = vec![RUSTLINK_ALPN.to_vec()];
        Ok(cfg)
    }
}

impl CryptoProvider for DeviceIdentity {
    fn fill_csprng(&self, out: &mut [u8]) -> RustLinkResult<()> {
        self.rng
            .fill(out)
            .map_err(|_| RustLinkError::new(ErrorCode::IoError, "OS CSPRNG fill failed"))
    }

    fn local_device_id(&self) -> DeviceId {
        self.device_id
    }

    fn sign_identity(&self, message: &[u8]) -> RustLinkResult<Vec<u8>> {
        let kp = Ed25519KeyPair::from_pkcs8(&self.pkcs8_der).map_err(|_| {
            RustLinkError::new(ErrorCode::CorruptedState, "invalid Ed25519 identity key")
        })?;
        Ok(kp.sign(message).as_ref().to_vec())
    }

    fn verify_peer_signature(
        &self,
        peer_id: &DeviceId,
        message: &[u8],
        signature: &[u8],
    ) -> RustLinkResult<()> {
        let _ = (peer_id, message, signature);
        Err(RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "use verify_ed25519_signature with peer's pinned public key from TLS certificate",
        ))
    }

    fn new_hasher(&self) -> Box<dyn StreamingHasher> {
        Box::new(Blake3StreamingHasher::new())
    }
}

/// Verifies an Ed25519 signature against a raw 32-byte public key via `ring`.
pub fn verify_ed25519_signature(
    pubkey: &[u8; 32],
    message: &[u8],
    signature: &[u8],
) -> RustLinkResult<()> {
    let pk = UnparsedPublicKey::new(&ED25519, pubkey);
    pk.verify(message, signature).map_err(|_| {
        RustLinkError::new(
            ErrorCode::UnauthorizedPeer,
            "Ed25519 signature verification failed",
        )
    })
}

/// Policy controlling which peer certificate [`DeviceId`] fingerprints are accepted during TLS 1.3.
#[derive(Debug, Clone)]
pub enum PeerPinPolicy {
    /// Strict pinning: only the specified expected [`DeviceId`] is accepted (e.g., QR-paired peer).
    Exact(DeviceId),
    /// Allow-list: accepts only explicitly trusted [`DeviceId`] fingerprints.
    AllowList(Vec<DeviceId>),
    /// Pairing / interactive approval mode: still verifies Ed25519 proof-of-possession via TLS 1.3
    /// signature checks, and application layer MUST obtain explicit user/SAS confirmation before
    /// accepting any files or clipboard events.
    InteractivePairing,
}

impl PeerPinPolicy {
    fn permits(&self, peer_id: &DeviceId) -> bool {
        match self {
            Self::Exact(expected) => expected == peer_id,
            Self::AllowList(list) => list.contains(peer_id),
            Self::InteractivePairing => true,
        }
    }
}

#[derive(Debug)]
struct RustLinkCertVerifier {
    policy: Arc<PeerPinPolicy>,
    crypto_provider: Arc<RustlsCryptoProvider>,
}

impl RustLinkCertVerifier {
    fn check_end_entity(&self, cert: &CertificateDer<'_>) -> Result<(), TlsError> {
        let peer_id = device_id_from_cert_der(cert.as_ref()).map_err(|_| {
            TlsError::General("peer certificate missing supported Ed25519/P-256 key".to_owned())
        })?;
        if !self.policy.permits(&peer_id) {
            return Err(TlsError::General(
                "peer DeviceId fingerprint rejected by pin policy".to_owned(),
            ));
        }
        Ok(())
    }
}

impl ServerCertVerifier for RustLinkCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        self.check_end_entity(end_entity)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.crypto_provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.crypto_provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.crypto_provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

impl ClientCertVerifier for RustLinkCertVerifier {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, TlsError> {
        self.check_end_entity(end_entity)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.crypto_provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.crypto_provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.crypto_provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_identity_extracts_pubkey_and_builds_tls_configs() -> RustLinkResult<()> {
        let id = DeviceIdentity::generate("TestPC")?;
        let extracted = extract_ed25519_pubkey_from_cert_der(id.cert_der().as_ref())?;
        assert_eq!(&extracted, id.public_key());
        assert_eq!(
            device_id_from_ed25519_pubkey(&extracted),
            id.local_device_id()
        );
        let msg = b"rustlink-auth-transcript";
        let sig = id.sign_identity(msg)?;
        verify_ed25519_signature(&extracted, msg, &sig)?;

        let _client =
            id.build_tls_client_config(Arc::new(PeerPinPolicy::Exact(id.local_device_id())))?;
        let _server = id.build_tls_server_config(Arc::new(PeerPinPolicy::InteractivePairing))?;
        Ok(())
    }

    #[test]
    fn sas_digest_is_symmetric() -> RustLinkResult<()> {
        let a = DeviceId::from_bytes([1u8; 32]);
        let b = DeviceId::from_bytes([2u8; 32]);
        let n = [9u8; 16];
        assert_eq!(
            pairing_sas_digest(&a, &b, &n),
            pairing_sas_digest(&b, &a, &n)
        );
        Ok(())
    }
}
