# RustLink — Security & Threat Model

> **Updated:** 2026-12-26 (`v0.6.0`)

## 1. Security Posture

- **Zero-trust local network:** Every LAN, hotspot, Wi-Fi Direct, Ethernet, USB tethering, and Bluetooth neighbor is treated as untrusted until mutually authenticated.
- **No custom cryptography:** RustLink uses audited cryptographic libraries (`rustls 0.23`, `quinn 0.11`, `tokio-rustls 0.26`, `ring 0.17`, `rcgen 0.14`, `blake3 1.8`, `zstd 0.14`, and OS CSPRNG).
- **No silent auto-accept:** Unknown peers cannot write files or inject clipboard content. `auto_accept_paired` defaults to `false`, and batch transfers require explicit single-prompt approval.
- **No auto-execution:** Received files (`.exe`, `.apk`, `.ps1`, `.bat`, `.sh`, etc.) are never executed or installed automatically.
- **Offline-first & zero telemetry:** No cloud relays, no accounts, no ads, no analytics, no remote fonts, and no runtime internet calls.

## 2. Threat Matrix & Implemented Mitigations

| Threat | Mitigation | Location |
| --- | --- | --- |
| **Eavesdropping / MITM** | End-to-end **TLS 1.3** (`TLS13_AES_128_GCM_SHA256`) on QUIC (`45317`), TCP/TLS (`45317`), and Android `RLP2`/`RLP3` (`45319`) with SHA-256 certificate pinning. | `crates/transport`, `apps/windows/src/phone.rs`, `apps/android` |
| **Path traversal / directory escape** | Rejects `..`, leading `/` or `\`, Windows drive prefixes (`C:`), UNC paths, NUL/control chars, reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), and trailing dots/spaces. | `crates/core/src/path.rs`, `crates/storage` |
| **Symlink / reparse point escape** | Storage abstraction flags symlink/reparse entries and refuses to follow them outside the destination root. | `crates/storage` |
| **Silent overwrite** | Default conflict resolution policy is `KeepBoth`; existing files are never silently overwritten. | `crates/core/src/conflict.rs`, `crates/storage` |
| **Integer overflow / OOM frames** | Strict checked arithmetic (`checked_add`, `checked_mul`, `saturating_*`), bounded frame caps (`MAX_CONTROL_FRAME = 1 MiB`, `MAX_DATA_FRAME = 16 MiB`), and bounded `1 MiB` streaming buffers. | `crates/protocol`, `apps/windows/src/zip_stream.rs` |
| **Replay attacks (packets & pairing)** | 64-bit sliding replay window rejecting duplicates and stale sequence numbers; short-lived single-use pairing sessions (default 120s, max 180s) with cryptographic nonces. | `crates/security`, `crates/pairing` |
| **Brute-force / DoS flooding** | Per-peer token-bucket rate limiter and bounded transfer queues with per-device limits. | `crates/security`, `crates/transfer` |
| **Decompression bombs** | Strict max output cap, max expansion ratio guard (default `16x`), and per-chunk bounded Zstd decompression. | `crates/compression` |
| **Unauthorized Browser Share uploads** | Optional Browser Share (`:45320`) is **OFF by default**, uses a 128-bit CSPRNG URL token, peer-IP binding, item/byte quota, 15-minute TTL, and single batch approval. | `apps/windows/src/webshare.rs` |
| **Clipboard loop / untrusted injection** | Origin `DeviceId`, event ID dedup window, content hash suppression, size caps, trusted-device-only enforcement, and best-effort sensitive-content heuristic guard. | `crates/clipboard` |
| **Secret leakage in logs** | Diagnostic redaction scrubber strips keys, tokens, nonces, passwords, and clipboard payloads before storing in the rotating ring buffer or exporting reports. | `crates/diagnostics` |
| **Pairing QR key leakage** | QR payload has NO field for private keys — only public-key fingerprint, ephemeral session ID, nonce, expiry, endpoints, and capability flags. | `crates/pairing` |
| **Unauthenticated discovery leakage** | Discovery broadcasts expose only minimal metadata (version, name, IP, port, kind/flags) — no file lists, credentials, or clipboard data. | `crates/discovery` |

## 3. Platform Key Storage

- **Windows:** Persistent Ed25519 identity private keys are wrapped with Windows **DPAPI** (`CryptProtectData`) scoped to the current user (no administrator rights required).
- **Android:** `RLP2`/`RLP3` enforces SHA-256 certificate pinning against the paired Windows host and declares `android:usesCleartextTraffic="false"` in `AndroidManifest.xml`.

## 4. Known Security Limitations & Caveats

- **Browser Share uses plain local HTTP (token-protected):** Because browsers block or warn on self-signed TLS certificates for raw LAN IP addresses, optional Browser Share (`:45320`, OFF by default) serves plain HTTP over local Wi-Fi protected by a 128-bit random URL token. Use the **RustLink Android app** for TLS 1.3 encryption and SHA-256 pinning on shared or untrusted Wi-Fi.
- **Unsigned development builds:** Local `v0.6.0` releases use an Android debug keystore and unsigned Windows PE binaries. Always verify downloaded files against `SHA256SUMS.txt` on GitHub Releases.
- **Heuristic password/OTP clipboard filtering** is best-effort only and never guaranteed perfect.
- **Physical Android hardware audit pending:** Interoperability tests currently run against JVM `SSLSocket` on loopback; physical device Wi-Fi/hotspot tests are pending.

## 5. Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities.

- Use GitHub Private Vulnerability Reporting: <https://github.com/Jack026/rustlink/security/advisories/new>
- Or email **souravjyotisahariah@gmail.com** with reproduction details (omit private keys, real tokens, or personal files).
