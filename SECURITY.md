# RustLink — Security & Threat Model

## 1. Security Posture

- **Zero-trust local network:** Every LAN, hotspot, Wi-Fi Direct, Ethernet, USB tethering, and Bluetooth neighbor is treated as untrusted until mutually authenticated.
- **No custom cryptography:** `rustlink-security` intentionally refuses to implement custom hashes, ciphers, signatures, or RNGs. Only established, audited crates (`rustls`, `quinn`, `ed25519-dalek`, `x25519-dalek`, `blake3`, `chacha20poly1305`, OS CSPRNG) may fulfill its traits for production use.
- **No silent auto-accept:** Unknown peers cannot write files or inject clipboard content. Explicit user approval or an explicit trusted-device rule is required.
- **No auto-execution:** Received files (`.exe`, `.apk`, `.ps1`, `.bat`, `.sh`, etc.) are never executed or installed automatically.

## 2. Threat Matrix & Implemented Mitigations

| Threat | Mitigation | Location |
| --- | --- | --- |
| **Path traversal / directory escape** | Reject `..`, leading `/` or `\`, Windows drive prefixes (`C:`), UNC paths, NUL/control chars, reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), trailing dots/spaces. | `crates/core/src/path.rs`, `crates/storage` |
| **Symlink / reparse point escape** | Storage abstraction explicitly flags symlink/reparse entries and refuses to follow them outside the destination root. | `crates/storage` |
| **Silent overwrite** | Conflict resolution policy defaults to `KeepBoth` / prompt; never silently overwrites existing files. | `crates/core/src/conflict.rs`, `crates/storage` |
| **Integer overflow / OOM frames** | Strict checked arithmetic (`checked_add`, `checked_mul`, `saturating_*`), explicit frame caps (`MAX_CONTROL_FRAME = 1 MiB`, `MAX_DATA_FRAME = 16 MiB`). | `crates/protocol` |
| **Replay attacks (packets & pairing)** | 64-bit sliding replay window rejecting duplicates and stale sequence numbers; single-use short-lived pairing sessions (default 120s, max 180s) with cryptographic nonce. | `crates/security`, `crates/pairing` |
| **Brute-force / DoS flooding** | Per-peer token-bucket rate limiter and bounded transfer queues with per-device limits. | `crates/security`, `crates/transfer` |
| **Decompression bombs** | Strict max output cap, max expansion ratio guard (default `16x`), and per-chunk bounded decompression. | `crates/compression` |
| **Clipboard loop / untrusted injection** | Origin `DeviceId`, event ID dedup window, content hash suppression, size caps, trusted-device-only enforcement, and sensitive-content heuristic guard. | `crates/clipboard` |
| **Secret leakage in logs** | Diagnostic redaction scrubber strips keys, tokens, nonces, passwords, and clipboard payloads before storing in rotating ring buffer or exporting reports. | `crates/diagnostics` |
| **Pairing QR key leakage** | QR payload format explicitly has NO field for private keys — only public-key fingerprint, ephemeral session ID, nonce, expiry, endpoints, and capability flags. | `crates/pairing` |
| **Unauthenticated discovery leakage** | Discovery beacon model broadcasts only minimal metadata (protocol version, rotating/truncated hint or ephemeral token, port, capability flags) — no usernames, file lists, or clipboard data. | `crates/discovery` |

## 3. Production Key Storage (Planned upon Platform Integration)

- **Windows:** Protect persistent Ed25519 identity private key with Windows DPAPI (`CryptProtectData`) scoped to the current user (no admin required).
- **Android:** Store wrapping key inside hardware-backed Android Keystore (StrongBox / TEE when available) with `KeyGenParameterSpec`.
- **Fallback rule:** If secure OS storage is unavailable, warn explicitly rather than silently claiming hardware-backed protection.

## 4. Current Security Limitations

- Production TLS 1.3 (`rustls`), QUIC (`quinn`), Ed25519 signing, BLAKE3 streaming hashing, and Zstd compression are **NOT yet linked** due to the host disk-space blocker (`~247 MB` free on `C:\`). Do NOT deploy the pure-`std` Phase 2 workspace as a live network transport — it provides verified domain logic, protocol codecs, and security policy enforcement ready to be bound to audited crypto crates once disk space is available.
- Password/OTP clipboard detection is strictly **best-effort heuristic** (never guaranteed perfect); users should treat sensitive clipboard content with platform "sensitive" flags where supported.
