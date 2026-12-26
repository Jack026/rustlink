//! QR-code pairing payload codec, short-lived single-use session tracking, and SAS formatting.
//!
//! Security guarantee: [`QrPairingPayload`] has **no field for private keys**.

#![forbid(unsafe_code)]

use core::net::SocketAddr;
use rustlink_core::{
    CapabilityFlags, DeviceId, Endpoint, EndpointKind, ErrorCode, PairingSessionId,
    ProtocolVersion, RustLinkError, RustLinkResult, PROTOCOL_VERSION_CURRENT,
};
use std::collections::BTreeSet;

/// Scheme prefix for RustLink QR pairing strings.
pub const QR_SCHEME_PREFIX: &str = "rustlink://pair?";

/// Maximum permitted pairing session lifetime (3 minutes).
pub const MAX_PAIRING_TTL_SECS: u64 = 180;

/// Maximum serialized QR payload length to prevent resource exhaustion.
pub const MAX_QR_PAYLOAD_BYTES: usize = 2048;

/// Pairing payload encoded into a QR code (never contains long-term private keys).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrPairingPayload {
    /// Wire protocol version.
    pub version: ProtocolVersion,
    /// Ephemeral pairing session identifier.
    pub session_id: PairingSessionId,
    /// Public-key fingerprint / device identity.
    pub device_id: DeviceId,
    /// Cryptographically random pairing nonce (16 bytes, hex-encoded in QR).
    pub nonce: [u8; 16],
    /// Unix expiration timestamp (seconds).
    pub expires_at_unix_secs: u64,
    /// Supported capability flags.
    pub capabilities: CapabilityFlags,
    /// Available local connection endpoints (`host:port`).
    pub endpoints: Vec<Endpoint>,
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for b in bytes {
        use core::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn decode_nonce(hex: &str) -> RustLinkResult<[u8; 16]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 32 {
        return Err(RustLinkError::new(
            ErrorCode::InvalidQrCode,
            "pairing nonce must be 32 hex chars",
        ));
    }
    let val = |b: u8| -> RustLinkResult<u8> {
        match b {
            b'0'..=b'9' => Ok(b.saturating_sub(b'0')),
            b'a'..=b'f' => Ok(b.saturating_sub(b'a').saturating_add(10)),
            b'A'..=b'F' => Ok(b.saturating_sub(b'A').saturating_add(10)),
            _ => Err(RustLinkError::new(
                ErrorCode::InvalidQrCode,
                "invalid hex byte in pairing nonce",
            )),
        }
    };
    let mut out = [0u8; 16];
    for (i, dst) in out.iter_mut().enumerate() {
        let hi_i = i.checked_mul(2).ok_or_else(|| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "nonce index overflow")
        })?;
        let lo_i = hi_i.checked_add(1).ok_or_else(|| {
            RustLinkError::new(ErrorCode::ArithmeticOverflow, "nonce index overflow")
        })?;
        *dst = (val(bytes[hi_i])? << 4) | val(bytes[lo_i])?;
    }
    Ok(out)
}

impl QrPairingPayload {
    /// Serializes this pairing payload into a bounded URI string for QR encoding.
    pub fn encode_uri(&self) -> RustLinkResult<String> {
        if self.endpoints.is_empty() {
            return Err(RustLinkError::new(
                ErrorCode::InvalidQrCode,
                "pairing QR must include at least one endpoint",
            ));
        }
        let eps = self
            .endpoints
            .iter()
            .map(|e| e.addr.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let uri = format!(
            "{QR_SCHEME_PREFIX}v={}.{}&sid={}&id={}&n={}&exp={}&cap={}&ep={}",
            self.version.major,
            self.version.minor,
            self.session_id.to_hex(),
            self.device_id.to_hex(),
            encode_hex(&self.nonce),
            self.expires_at_unix_secs,
            self.capabilities.0,
            eps
        );
        if uri.len() > MAX_QR_PAYLOAD_BYTES {
            return Err(RustLinkError::new(
                ErrorCode::InvalidQrCode,
                "serialized QR payload exceeds maximum size",
            ));
        }
        Ok(uri)
    }

    /// Parses and strictly validates an untrusted QR URI at `now_unix_secs`.
    pub fn decode_uri(uri: &str, now_unix_secs: u64) -> RustLinkResult<Self> {
        if uri.len() > MAX_QR_PAYLOAD_BYTES {
            return Err(RustLinkError::new(
                ErrorCode::InvalidQrCode,
                "QR payload too large",
            ));
        }
        let query = uri.strip_prefix(QR_SCHEME_PREFIX).ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidQrCode, "unrecognized QR scheme")
        })?;

        let mut version: Option<ProtocolVersion> = None;
        let mut session_id: Option<PairingSessionId> = None;
        let mut device_id: Option<DeviceId> = None;
        let mut nonce: Option<[u8; 16]> = None;
        let mut exp: Option<u64> = None;
        let mut cap = CapabilityFlags::default();
        let mut endpoints = Vec::new();

        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').ok_or_else(|| {
                RustLinkError::new(ErrorCode::InvalidQrCode, "malformed QR parameter")
            })?;
            match k {
                "v" => {
                    let (maj, min) = v.split_once('.').ok_or_else(|| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "malformed version")
                    })?;
                    let major = maj.parse::<u8>().map_err(|_| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "invalid major version")
                    })?;
                    let minor = min.parse::<u8>().map_err(|_| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "invalid minor version")
                    })?;
                    version = Some(ProtocolVersion { major, minor });
                }
                "sid" => {
                    session_id = Some(PairingSessionId::from_hex(v).map_err(|_| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "invalid session id")
                    })?);
                }
                "id" => {
                    device_id = Some(DeviceId::from_hex(v).map_err(|_| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "invalid device id")
                    })?);
                }
                "n" => nonce = Some(decode_nonce(v)?),
                "exp" => {
                    exp = Some(v.parse::<u64>().map_err(|_| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "invalid expiry")
                    })?);
                }
                "cap" => {
                    cap = CapabilityFlags(v.parse::<u32>().map_err(|_| {
                        RustLinkError::new(ErrorCode::InvalidQrCode, "invalid capabilities")
                    })?);
                }
                "ep" => {
                    for ep_str in v.split(',') {
                        let addr: SocketAddr = ep_str.parse().map_err(|_| {
                            RustLinkError::new(ErrorCode::InvalidQrCode, "invalid endpoint address")
                        })?;
                        endpoints.push(Endpoint {
                            addr,
                            kind: EndpointKind::ManualIp,
                            supports_quic: cap.contains(CapabilityFlags::QUIC),
                            supports_tcp_tls: cap.contains(CapabilityFlags::TCP_TLS),
                        });
                    }
                }
                "priv" | "private_key" | "secret" => {
                    return Err(RustLinkError::new(
                        ErrorCode::InvalidQrCode,
                        "QR payload must never contain private keys or secrets",
                    ));
                }
                _ => {
                    // Reject unknown fields to stay fail-closed.
                    return Err(RustLinkError::new(
                        ErrorCode::InvalidQrCode,
                        "unexpected QR parameter",
                    ));
                }
            }
        }

        let version = version.ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidQrCode, "missing version in QR payload")
        })?;
        if !version.is_compatible_with(PROTOCOL_VERSION_CURRENT) {
            return Err(RustLinkError::new(
                ErrorCode::IncompatibleProtocol,
                "QR protocol major version incompatible",
            ));
        }
        let session_id = session_id.ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidQrCode, "missing session id in QR payload")
        })?;
        let device_id = device_id.ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidQrCode, "missing device id in QR payload")
        })?;
        let nonce = nonce.ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidQrCode, "missing nonce in QR payload")
        })?;
        let expires_at_unix_secs = exp.ok_or_else(|| {
            RustLinkError::new(ErrorCode::InvalidQrCode, "missing expiration in QR payload")
        })?;
        if now_unix_secs >= expires_at_unix_secs {
            return Err(RustLinkError::new(
                ErrorCode::PairingExpired,
                "pairing QR code has expired",
            ));
        }
        if endpoints.is_empty() {
            return Err(RustLinkError::new(
                ErrorCode::InvalidQrCode,
                "QR payload contained no endpoints",
            ));
        }
        Ok(Self {
            version,
            session_id,
            device_id,
            nonce,
            expires_at_unix_secs,
            capabilities: cap,
            endpoints,
        })
    }
}

/// Formats a 6-digit human-comparable Short Authentication String (SAS) from a verified
/// cryptographic transcript digest (computed by `blake3` or TLS exporter in production).
#[must_use]
pub fn format_sas_code(verified_digest: &[u8; 32]) -> String {
    let val = u32::from_be_bytes([
        verified_digest[0],
        verified_digest[1],
        verified_digest[2],
        verified_digest[3],
    ]);
    let six = val % 1_000_000;
    let hi = six / 1000;
    let lo = six % 1000;
    format!("{hi:03}-{lo:03}")
}

/// Tracks consumed ephemeral pairing session IDs to stop replay attacks.
#[derive(Debug, Default)]
pub struct PairingReplayGuard {
    consumed: BTreeSet<PairingSessionId>,
}

impl PairingReplayGuard {
    /// Creates an empty guard.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            consumed: BTreeSet::new(),
        }
    }

    /// Validates expiry and consumes `session_id` exactly once.
    pub fn consume(
        &mut self,
        session_id: PairingSessionId,
        expires_at_unix_secs: u64,
        now_unix_secs: u64,
    ) -> RustLinkResult<()> {
        if now_unix_secs >= expires_at_unix_secs {
            return Err(RustLinkError::new(
                ErrorCode::PairingExpired,
                "pairing session expired",
            ));
        }
        if !self.consumed.insert(session_id) {
            return Err(RustLinkError::new(
                ErrorCode::PairingReplayed,
                "pairing session already consumed",
            ));
        }
        Ok(())
    }
}

/// Rendered QR code module matrix (row-major `dark[y * width + x]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    /// Width and height in modules (including quiet zone).
    pub width: usize,
    /// Row-major module bits (`true` = dark foreground module).
    pub dark: Vec<bool>,
}

impl QrMatrix {
    /// Encodes `data` into a scannable QR code matrix with a 2-module quiet zone.
    pub fn from_payload(data: &str) -> RustLinkResult<Self> {
        use qrcode::{Color, QrCode};
        let code = QrCode::new(data.as_bytes()).map_err(|e| {
            RustLinkError::new(
                ErrorCode::InvalidQrCode,
                format!("QR matrix generation failed: {e}"),
            )
        })?;
        let raw_w = code.width();
        let quiet = 2usize;
        let width = raw_w
            .checked_add(quiet.saturating_mul(2))
            .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "QR width overflow"))?;
        let total = width
            .checked_mul(width)
            .ok_or_else(|| RustLinkError::new(ErrorCode::ArithmeticOverflow, "QR area overflow"))?;
        let mut dark = vec![false; total];
        for y in 0..raw_w {
            for x in 0..raw_w {
                if code[(x, y)] == Color::Dark {
                    let py = y.saturating_add(quiet);
                    let px = x.saturating_add(quiet);
                    if let Some(idx) = py.checked_mul(width).and_then(|r| r.checked_add(px)) {
                        dark[idx] = true;
                    }
                }
            }
        }
        Ok(Self { width, dark })
    }

    /// Renders an ASCII/Unicode terminal preview using half-block characters.
    #[must_use]
    pub fn to_terminal_string(&self) -> String {
        let mut out = String::new();
        let mut y = 0usize;
        while y < self.width {
            for x in 0..self.width {
                let top = self
                    .dark
                    .get(y.saturating_mul(self.width).saturating_add(x))
                    .copied()
                    .unwrap_or(false);
                let bot = self
                    .dark
                    .get(
                        y.saturating_add(1)
                            .saturating_mul(self.width)
                            .saturating_add(x),
                    )
                    .copied()
                    .unwrap_or(false);
                let ch = match (top, bot) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                };
                out.push(ch);
            }
            out.push('\n');
            y = y.saturating_add(2);
        }
        out
    }

    /// Renders the QR matrix into an RGBA8 pixel buffer scaled by `module_px` pixels per module.
    #[must_use]
    pub fn to_rgba8(&self, module_px: usize) -> (u32, u32, Vec<u8>) {
        let scale = module_px.max(1);
        let side = self.width.saturating_mul(scale);
        let mut buf = vec![255u8; side.saturating_mul(side).saturating_mul(4)];
        for my in 0..self.width {
            for mx in 0..self.width {
                let is_dark = self
                    .dark
                    .get(my.saturating_mul(self.width).saturating_add(mx))
                    .copied()
                    .unwrap_or(false);
                if !is_dark {
                    continue;
                }
                for dy in 0..scale {
                    let py = my.saturating_mul(scale).saturating_add(dy);
                    for dx in 0..scale {
                        let px = mx.saturating_mul(scale).saturating_add(dx);
                        let base = py.saturating_mul(side).saturating_add(px).saturating_mul(4);
                        if let Some(pixel) = buf.get_mut(base..base.saturating_add(4)) {
                            pixel.copy_from_slice(&[18, 22, 32, 255]);
                        }
                    }
                }
            }
        }
        let s = u32::try_from(side).unwrap_or(0);
        (s, s, buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::net::{IpAddr, Ipv4Addr};

    fn sample_payload(exp: u64) -> QrPairingPayload {
        QrPairingPayload {
            version: PROTOCOL_VERSION_CURRENT,
            session_id: PairingSessionId::from_bytes([0x11; 16]),
            device_id: DeviceId::from_bytes([0x22; 32]),
            nonce: [0x33; 16],
            expires_at_unix_secs: exp,
            capabilities: CapabilityFlags(CapabilityFlags::QUIC | CapabilityFlags::TCP_TLS),
            endpoints: vec![Endpoint {
                addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)), 53317),
                kind: EndpointKind::ManualIp,
                supports_quic: true,
                supports_tcp_tls: true,
            }],
        }
    }

    #[test]
    fn qr_roundtrip_and_expiry_and_replay() {
        let payload = sample_payload(200);
        let uri = payload.encode_uri();
        assert!(uri.is_ok());
        if let Ok(u) = uri {
            assert_eq!(QrPairingPayload::decode_uri(&u, 150), Ok(payload.clone()));
            assert_eq!(
                QrPairingPayload::decode_uri(&u, 200).map_err(|e| e.code),
                Err(ErrorCode::PairingExpired)
            );
        }
        let mut guard = PairingReplayGuard::new();
        assert!(guard.consume(payload.session_id, 200, 150).is_ok());
        assert_eq!(
            guard
                .consume(payload.session_id, 200, 150)
                .map_err(|e| e.code),
            Err(ErrorCode::PairingReplayed)
        );
    }

    #[test]
    fn rejects_private_key_field() {
        let bad = "rustlink://pair?v=1.0&private_key=deadbeef";
        assert_eq!(
            QrPairingPayload::decode_uri(bad, 1).map_err(|e| e.code),
            Err(ErrorCode::InvalidQrCode)
        );
    }

    #[test]
    fn sas_formatting_has_six_digits() {
        let mut d = [0u8; 32];
        d[0..4].copy_from_slice(&123_456u32.to_be_bytes());
        assert_eq!(format_sas_code(&d), "123-456");
    }
}
