# RustLink — Architecture

## 1. Competitive Architecture Analysis

| Application | Strengths | Weaknesses / Gaps RustLink Targets |
| --- | --- | --- |
| **LocalSend** | Simple cross-platform LAN sharing, open source, no cloud. | HTTP/1.1+REST over TCP overhead; Flutter runtime memory footprint; limited multi-transport switching, resumability, and adaptive chunking. |
| **AirDrop** | Seamless BLE discovery + AWDL peer-to-peer Wi-Fi handoff; strong UX. | Proprietary Apple ecosystem only; no Windows or Android interoperability. |
| **Quick Share** | Good Android↔Windows Wi-Fi/BLE handoff when supported. | Proprietary, tied to Google/OEM services, telemetry/account integrations, inconsistent hotspot fallback across hardware. |
| **KDE Connect** | Rich features (clipboard, notifications, file share, remote input), open source. | Qt/KDE dependency weight on Windows; TCP single-stream transfer bottlenecks; less focus on near-link-saturation resumable transfers. |
| **Syncthing** | Battle-tested block-level sync, mutual TLS, NAT traversal, open source. | Designed for continuous folder sync rather than instant ad-hoc sharing + clipboard + QR pairing; heavier indexing overhead for one-shot drops. |
| **SHAREit** | Fast Wi-Fi hotspot transfers between phones. | Aggressive ads, bloat, questionable privacy history, poor desktop ergonomics. |
| **Snapdrop / PairDrop** | Zero-install browser UX. | WebRTC signaling/STUN server dependency (often breaks offline), browser sandbox throughput/file-size limits, no native clipboard/tray. |
| **Windows Phone Link** | Deep OS integration on Windows. | Requires Microsoft account & cloud pairing; OEM-restricted Android features; not offline-first or open source. |

**RustLink's Target Design:** Combine AirDrop-style instant offline pairing, Syncthing-grade cryptographic identity and integrity, QUIC/Quinn multiplexed streaming throughput, minimal native Rust+Slint resource footprint, zero accounts/cloud/telemetry, and strict platform-respecting Android/Windows integration. (No superiority is claimed until reproducible benchmarks are recorded in [BENCHMARKS.md](BENCHMARKS.md).)

## 2. Layered Workspace Architecture

```mermaid
flowchart TD
    UI["rustlink-ui (ViewModel + Slint UI)"] --> CLI["apps/cli"]
    UI --> WIN["apps/windows"]
    UI --> AND["apps/android"]
    WIN --> PWIN["rustlink-platform-windows"]
    AND --> PAND["rustlink-platform-android"]
    WIN --> TR["rustlink-transfer"]
    AND --> TR
    CLI --> TR
    TR --> TP["rustlink-transport (SmartConnect + Quinn/TLS)"]
    TR --> ST["rustlink-storage (Path Jail + Partial Journal)"]
    TR --> CP["rustlink-compression (Adaptive Policy + Zstd)"]
    TR --> PR["rustlink-protocol (Versioned Binary Framing)"]
    TP --> SC["rustlink-security (Identity, Auth, Replay, Rate Limit)"]
    PA["rustlink-pairing (QR Payload + SAS + Session)"] --> SC
    DI["rustlink-discovery (mDNS/UDP/BLE/QR/Manual + Dedup)"] --> SC
    CB["rustlink-clipboard (Loop-Free Policy + Sync)"] --> PR
    CB --> SC
    ALL["All Crates"] --> CORE["rustlink-core (Types, Errors, Paths, Policy)"]
    ALL --> DIAG["rustlink-diagnostics (Redacted Ring Log + Bottlenecks)"]
```

## 3. Core Design Principles

1. **Zero Custom Cryptography:** `rustlink-security` defines strict traits (`IdentityKeyPair`, `Hasher`, `AeadCipher`, `KeyStore`) and pure-Rust security policy engines (replay sliding window, per-peer token bucket rate limiter, trust store state). Concrete crypto primitives MUST come from audited crates (`ed25519-dalek`, `x25519-dalek`, `rustls`, `quinn`, `blake3`, `rand_core`).
2. **Transport Independence:** One logical authenticated session (`SessionId` + peer `DeviceId`) survives IP/interface transitions across LAN Wi-Fi, Ethernet, Windows/Android mobile hotspot, Wi-Fi Direct, USB tethering, and Bluetooth fallback.
3. **SmartConnect Ranking:** Candidate links are scored deterministically on measured throughput, RTT latency, packet loss, reliability history, power/battery cost, and platform compatibility. Large payloads prefer high-bandwidth Wi-Fi/Ethernet/hotspot/USB links; BLE/Bluetooth Classic handle discovery, pairing metadata, and tiny control/clipboard payloads only when high-bandwidth links are unavailable.
4. **Bounded Memory Regardless of File Size:** Transfers stream chunk-by-chunk with adaptive chunk sizing (`64 KiB`–`8 MiB`) driven by observed link throughput, RTT, and storage latency, keeping peak RAM bounded even for 100+ GiB files.
5. **Fail-Closed Filesystem Safety:** Every remote relative path passes through `rustlink_core::path::sanitize_relative_path` rejecting traversal (`..`), absolute paths, drive prefixes, UNC paths, NUL/control characters, Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`), trailing dots/spaces, and symlink escape checks at storage commit time.
6. **Crash-Safe Resumability:** Transfers write to `.rustlink-part` staging files accompanied by a durable chunk-bitmap journal. Only after full integrity verification (`BLAKE3`) does storage perform an atomic rename using an explicit conflict policy (`Overwrite`, `Skip`, `Rename`, `KeepBoth`). Never silently overwrite.
7. **Privacy-Safe Diagnostics:** Structured events pass through a redaction filter that strips secrets, private keys, pairing nonces, tokens, and clipboard content before entering the rotating log ring buffer or exported report.
8. **Platform Permission Honesty:** Never bypass Android 10+ scoped storage or clipboard restrictions, never misuse accessibility services, never silently disable Windows Firewall, never require root or permanent admin rights.

## 4. Wire Protocol Framing

Every frame on the logical stream uses a fixed 20-byte big-endian header:

| Offset | Size | Field | Description |
| --- | --- | --- | --- |
| `0` | 4 | `magic` | ASCII `b"RSLK"` (`0x52534C4B`) |
| `4` | 1 | `version_major` | Current: `1` (mismatch fails closed with `ERR_PROTO_VERSION`) |
| `5` | 1 | `version_minor` | Current: `0` (negotiated) |
| `6` | 1 | `frame_type` | `Hello`, `AuthChallenge`, `AuthResponse`, `Ping`, `Pong`, `TransferOffer`, `TransferAccept`, `TransferReject`, `ChunkData`, `ChunkAck`, `TransferComplete`, `TransferControl`, `ClipboardEvent`, `Error`, `Close` |
| `7` | 1 | `flags` | Bitfield (`COMPRESSED`, `PRIORITY_HIGH`, `END_OF_STREAM`, `ENCRYPTED_APP`) |
| `8` | 8 | `stream_id` | Logical multiplexed stream ID (`0` = control/clipboard) |
| `16` | 4 | `payload_len` | Byte length, strictly bounded (`MAX_CONTROL_FRAME = 1 MiB`, `MAX_DATA_FRAME = 16 MiB`) |

All arithmetic uses checked math to prevent integer overflow and unbounded allocation attacks.

## 5. Pairing Protocol Flow

```mermaid
sequenceDiagram
    participant Win as Windows (Initiator/Host)
    participant And as Android (Scanner/Client)
    Win->>Win: Generate ephemeral pairing session_id, nonce, expiry (<=180s)
    Win->>Win: Render QR payload (version, session_id, endpoints, pubkey_fp, nonce, exp, caps)
    And->>Win: Scan QR (contains NO private keys)
    And->>And: Validate version, expiry, endpoint safety
    And->>Win: Connect over SmartConnect (QUIC/TLS 1.3 or TCP/TLS 1.3)
    Win-->>And: Mutual TLS 1.3 + signed challenge using persistent DeviceId key
    And-->>Win: Mutual auth response + nonce binding + optional 6-digit SAS confirm
    Win->>Win: Mark pairing session consumed (single-use, replay-proof)
    And->>And: Persist trusted DeviceId + fingerprint in KeyStore
```
