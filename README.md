<div align="center">

<img src="website/assets/rustlink-logo.svg" alt="RustLink Logo" width="84" height="84" />

# RustLink

### **Share. Transfer. Connect.**

**Ultra-fast, offline-first file & folder sharing between Windows and Android.**  
No cloud · No accounts · No ads · No telemetry · Free & open source forever.

[![Version](https://img.shields.io/badge/version-v0.6.0-8855FF?style=for-the-badge)](https://github.com/Jack026/rustlink/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Jack026/rustlink/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/Jack026/rustlink/actions)
[![License](https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-22c55e?style=for-the-badge)](LICENSE-MIT)
[![Platforms](https://img.shields.io/badge/platforms-Windows%2010%2F11%20%7C%20Android%2010%2B-3b82f6?style=for-the-badge)](#downloads--sha-256-verification)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-Optional%20Support-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=080810)](https://buymeacoffee.com/SouravJSDev)

[Download Latest Release](https://github.com/Jack026/rustlink/releases/latest) · [Website](https://jack026.github.io/rustlink/) · [Report a Bug](https://github.com/Jack026/rustlink/issues) · [Discussions](https://github.com/Jack026/rustlink/discussions) · [Security](SECURITY.md)

<br />

<img src="website/assets/hero-devices.png" alt="RustLink running on Windows and Android" width="100%" />

</div>

---

## Why RustLink?

Most cross-platform sharing tools either rely on cloud relays, force account logins, ship heavy browser runtimes, bundle ads, or make multi-file folder transfers frustrating. **RustLink** keeps everything local, encrypted, lightweight, and direct:

| Feature | Details |
| --- | --- |
| **Offline-First** | Works over home Wi-Fi, Ethernet, mobile hotspot, or USB tethering — zero internet or cloud required |
| **Encrypted & Verified** | End-to-end **TLS 1.3** (`TLS13_AES_128_GCM_SHA256`) on QUIC (`quinn`), TCP, and Android `RLP3` with SHA-256 cert pinning & **BLAKE3** integrity |
| **Multi-File & Nested Folders** | Queue dozens of files and nested folder trees with a **single batch approval prompt**, aggregate + per-item progress, cancel & retry |
| **Zero-Install Browser Share** | Optional offline QR link (OFF by default) for any phone camera — batch uploads + streaming **PKZIP / ZIP64 "Download All"** in bounded `1 MiB` RAM |
| **Smart Compression** | Adaptive **Zstandard (`zstd`)** compresses text/logs/code while skipping already-compressed images, video, and archives |
| **Safe by Default** | Strict path-traversal & symlink rejection, non-overwriting **`KeepBoth`** conflict policy, `auto_accept_paired: false`, never auto-executes received files |
| **Ultra-Lightweight** | Native Win32 Rust GUI (`5.47 MB` binary, **`~20.1 MB`** idle RAM) · Signed Android APK (**`45.5 KB`**) · No admin or root required |
| **Free & Open Source** | Dual-licensed `MIT OR Apache-2.0` — zero subscriptions, zero ads, zero telemetry |

---

## Two Easy Ways to Share

### Option A — Any Phone, No App Required (Fastest)
1. Launch **`rustlink-windows.exe`** (or install via **`rustlink-windows-installer.exe`** — no administrator rights needed).
2. Enable **Browser Share (No App)** on the right (disabled by default; uses a 128-bit CSPRNG token URL bound to your local Wi-Fi).
3. Scan the QR code with any Android or iPhone camera to upload batches of files/photos, download individual files, or tap **Download All** (streaming ZIP/ZIP64).

> **Security note:** Because browsers reject self-signed TLS certificates for raw LAN IP addresses, optional Browser Share uses plain local HTTP protected by a temporary 128-bit URL token (15-min TTL + peer-IP binding). Use **Option B** for TLS 1.3 encryption on shared or untrusted Wi-Fi.

### Option B — RustLink Android App (TLS 1.3 + SHA-256 Pinning)
1. Install **`rustlink-android.apk`** (`v0.6.0`, `versionCode=7`, Android 10+ / API 29–34).
2. Open RustLink on Windows and pair using the **QR code**, **Copy Link / Paste Link**, or the **manual code** — or tap **Find PC on Wi-Fi** on Android (UDP `45318` auto-discovery).
3. Queue multiple files or folders in either direction. Confirm once per batch when **Auto-accept** is OFF (default).

---

## Measured Performance (`v0.6.0`)

Measured with `rustc 1.100.1` (`--release`, `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`) on Windows 11 x64 (`AMD Ryzen 7 6800H`, `15.3 GB RAM`, incompressible loopback payload, end-to-end **TLS 1.3 + BLAKE3**):

| Workload | Transport | Time | Throughput |
| --- | --- | --- | --- |
| `256 MiB` disk → disk | **TCP 4-Stream Striped** (`FrameType::StripeLane`) | `342–364 ms` | **`703.3–748.5 MiB/s`** |
| `256 MiB` disk → disk | **TCP 1-Stream** (`TLS 1.3` + `8 MiB` `socket2`) | `347 ms` | **`737.8 MiB/s`** |
| `256 MiB` disk → disk | **QUIC** (`quinn` + tuned `Cubic`) | `1,333 ms` | **`192.0 MiB/s`** |
| `128 MiB` RAM ceiling | **TCP+TLS 1.3 (4-stream parallel)** | `62 ms` | **`2,064.5 MiB/s` (`17.34 Gbps`)** |
| `128 MiB` RAM ceiling | Raw **BLAKE3** (1-thread) | `45 ms` | **`2,844.4 MiB/s` (`23.86 Gbps`)** |
| `16 MiB` JVM ↔ Rust | Android `RLP3` (`1 MiB` blocks + `sync_all()`) | `372–708 ms` | **`22.6–43.0 MiB/s`** (debug) |
| Idle Windows GUI | `rustlink-windows.exe` WorkingSet | — | **`~20.1 MB` RAM** (`5.47 MB` exe) |

> **Honest caveats:** These figures are reproducible Windows **loopback** benchmarks — real-world LAN/Wi-Fi throughput depends on your router, spectrum congestion, and phone storage. No physical Android phone was connected during verification (`adb devices` = 0), and no superiority claim over LocalSend, AirDrop, Quick Share, KDE Connect, or Syncthing is made without head-to-head physical LAN tests. Full details in [BENCHMARKS.md](BENCHMARKS.md).

```powershell
# Reproduce on your own machine
dist\rustlink-cli.exe bench-loopback --mb 256
dist\rustlink-cli.exe bench-profile --mb 128
```

---

## Downloads & SHA-256 Verification

Official binaries are published on **[GitHub Releases](https://github.com/Jack026/rustlink/releases/latest)**. Always verify downloads against `SHA256SUMS.txt`:

| Artifact | Platform | Size | SHA-256 (`v0.6.0`) |
| --- | --- | --- | --- |
| `rustlink-windows.exe` | Windows 10/11 (x64) portable | `5.47 MB` | `95016b8e5e755e7a40a58e29c0ef2230940877112914b544bcdfd4a79e36c8dd` |
| `rustlink-windows-installer.exe` | Windows 10/11 (x64) per-user installer | `3.99 MB` | `f22abae6d9b1b644da6516b062c5651192d182fbfae0129176b035f1f772334d` |
| `rustlink-android.apk` | Android 10+ (API 29–34, signed debug APK) | `45.5 KB` | `0eadd3836f54e36b3a4bbacc72122294a59471623304aa39f5d6f63908be198e` |
| `rustlink-cli.exe` | Windows (x64) CLI | `5.47 MB` | `a80bc6747bd5a568d5c96bf6fffa51510564a10106daf176d72913bc07378577` |

Verify on Windows PowerShell:

```powershell
Get-FileHash .\rustlink-windows.exe -Algorithm SHA256
```

---

## CLI Usage (`rustlink-cli`)

```text
rustlink-cli serve [--port P] [--dir PATH] [--auto-accept]
rustlink-cli send <ip:port> <path1> [path2 ...] [--tcp]
rustlink-cli discover [--timeout SECS]
rustlink-cli qr [--port P]
rustlink-cli bench-loopback [--mb N]
rustlink-cli bench-profile [--mb N]
rustlink-cli self-check
rustlink-cli check-path <relative>
rustlink-cli check-qr <uri>
rustlink-cli firewall-rules [port]
```

Example — send a photo and an entire folder over encrypted TCP/TLS 1.3:

```powershell
rustlink-cli.exe send 192.168.1.25:45317 photo.jpg TripFolder --tcp
```

---

## Default Local Ports

All defaults sit safely below the Windows Hyper-V/WSL2 excluded port range (`53233–53332`) and automatically fall back if busy:

| Purpose | Protocol | Default Port | Fallback |
| --- | --- | --- | --- |
| PC-to-PC QUIC / TCP TLS 1.3 / 4-Stream Striped | UDP / TCP | `45317` | `45327`, `45337`, OS free |
| Unified Discovery (`RLD1?` + PC beacons) | UDP | `45318` | — |
| Android App (`RLP2` / `RLP3` TLS 1.3) | TCP | `45319` | `45329`, `45339`, OS free |
| Optional Browser Share (HTTP token, OFF by default) | TCP | `45320` | `45321–45323`, OS free |

---

## Architecture & Repository Layout

```text
rustlink/
├── crates/
│   ├── core/               # Domain types, errors, path sanitization, conflict policy
│   ├── protocol/           # Versioned binary frame codec (RSLK) + batch messages
│   ├── security/           # TLS 1.3 / ring / DPAPI traits, replay window, rate limiter
│   ├── discovery/          # mDNS/DNS-SD + UDP beacon discovery + deduplication
│   ├── pairing/            # Ephemeral QR payload (no private keys) + SAS code
│   ├── transport/          # SmartConnect ranking, Quinn QUIC, TCP/TLS 1.3
│   ├── storage/            # Path-jailed disk I/O, partial files, batch collection
│   ├── compression/        # Adaptive Zstandard policy + decompression-bomb limits
│   ├── transfer/           # Pipelined engine, 4-stream striped TCP, BLAKE3, batches
│   ├── clipboard/          # Loop-free bidirectional clipboard sync policy
│   ├── diagnostics/        # Rotating privacy-redacted diagnostic log buffer
│   ├── platform-windows/   # DPAPI key store, clipboard, pickers, firewall specs
│   ├── platform-android/   # Android scoped storage / clipboard strategy helpers
│   └── ui/                 # Shared formatting & view-model helpers
├── apps/
│   ├── windows/            # Native Win32 obsidian-violet GUI + phone bridge + webshare + zip_stream
│   ├── android/            # Signed Android 10+ app (RLP2/RLP3 TLS 1.3 + batch queue)
│   └── cli/                # Full live CLI & reproducible benchmark harness
├── web/                    # Flagship 3D SaaS website (React 19 + TS + R3F + Tailwind + Framer Motion)
├── website/                # Zero-dependency offline static HTML fallback site
├── scripts/                # Windows installer, Android APK, install/uninstall, verify scripts
└── .github/                # CI (Windows + Linux + web), GitHub Pages deploy, templates, Dependabot
```

```mermaid
flowchart LR
    WIN["Windows App\n(Win32 Rust GUI)"] <-->|QUIC / TCP TLS 1.3\n4-Stream Striped :45317| PC["Another PC\n(GUI or CLI)"]
    WIN <-->|RLP2 / RLP3 TLS 1.3\nSHA-256 Pinned :45319| AND["Android App\n(API 29-34)"]
    WIN <-.->|Optional Browser Share\n128-bit Token HTTP :45320| BR["Any Phone Browser\n(Zero Install)"]
    WIN <-.->|UDP Beacon / RLD1?\n:45318 + mDNS| DISC["LAN Auto-Discovery"]
```

---

## Build from Source

### 1. Rust Workspace (Windows & Linux core/CLI)

```powershell
# Format, lint & test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Build optimized release binaries
cargo build --release -p rustlink-windows -p rustlink-cli
```

### 2. Windows Installer & Android APK (Optional)

```powershell
# Per-user Windows installer (iexpress.exe, no admin required)
.\scripts\build-windows-installer.ps1

# Android APK (requires Android SDK build-tools 36.0.0, platforms/android-34 & JDK)
.\scripts\build-android-apk.ps1
```

### 3. SaaS Website (`web/`) & GitHub Pages

The flagship website in [web/](web/README.md) uses React 19, TypeScript, Tailwind CSS, Framer Motion, and Three.js / React Three Fiber with zero external CDNs or fonts.

```powershell
Set-Location web
npm ci
npm run build
npm run preview
```

To enable free hosting on **GitHub Pages**, open **Settings → Pages → Build and deployment → Source** and choose **GitHub Actions**. [.github/workflows/deploy-web.yml](.github/workflows/deploy-web.yml) builds and publishes `web/dist/` automatically on pushes to `main` touching `web/**`.

A zero-dependency offline HTML fallback also lives in [website/index.html](website/index.html).

---

## Verification & Quality Status

- `cargo test --workspace`: **66 passed, 0 failed, 1 ignored**
- `phone::tests::android_interop` (ignored JVM ↔ Rust test): **PASS** (`RLP2`, `RLP3`, multi-file batch, `16 MiB` SHA-256)
- Cross-process CLI E2E: **PASS** (QUIC, TCP/TLS `KeepBoth`, 4-stream striped `12 MiB`, multi-file nested folder batch)
- Live Windows GUI smoke test: **PASS** (`~20.1 MB` RAM, ports `45317/45318/45319` active, Browser Share `45320` OFF)
- Website `web/` production build & live browser QA (`1440×900` + `375×812`): **PASS** (`0` console errors, real-time WebGL 3D hero verified)

See [TEST_REPORT.md](TEST_REPORT.md), [BENCHMARKS.md](BENCHMARKS.md), and [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) for full details.

---

## Documentation

[ARCHITECTURE.md](ARCHITECTURE.md) · [SECURITY.md](SECURITY.md) · [BENCHMARKS.md](BENCHMARKS.md) · [TEST_REPORT.md](TEST_REPORT.md) · [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) · [CONTRIBUTING.md](CONTRIBUTING.md) · [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) · [PLAN.md](PLAN.md) · [PROGRESS.md](PROGRESS.md) · [web/README.md](web/README.md)

---

## Support RustLink (100% Optional)

**RustLink is free. Your files move freely. Support is always optional.**

If RustLink saves you time, you can star this repository, report bugs, contribute a pull request, or optionally buy the developer a coffee:

[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-SouravJSDev-8855FF?style=for-the-badge&logo=buymeacoffee&logoColor=white)](https://buymeacoffee.com/SouravJSDev)

---

## License

Dual-licensed under either of:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))

at your option.
