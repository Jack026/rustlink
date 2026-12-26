# RustLink

Ultra-fast, offline-first multi-file and folder sharing and clipboard sync between **Windows** and **Android** — no cloud, no accounts, no ads, no telemetry, no admin/root required.

## What's New in `v0.6.0` (Complete Multi-File & Folder Batching)
- **Windows desktop app ([dist/rustlink-windows.exe](dist/rustlink-windows.exe)):** Quick Share-inspired double-buffered rounded-card UI with Dark/Light mode, multi-file & nested folder queue (picker + drag-and-drop, inspect items/sizes, remove individual items, clear queue), **single batch approval prompt** (showing count, total size, and sender), aggregate + per-item progress, cancel/retry, pulsing **Nearby Devices** radar (unified UDP `45318`), Phone QR card + optional Browser Share toggle, sleek Settings sheet, and one-click folder access.
- **Android app ([dist/rustlink-android.apk](dist/rustlink-android.apk), `v0.6.0`, `versionCode=7`):** Additive multi-file & nested folder queue (`RLP3 op=11 / op=13`), single batch approval, aggregate + per-item progress, cancel/retry, automatic Wi-Fi PC discovery (`RLD1?`), saved PC pairing across restarts, **Paste Link** / **Enter Code**, **Receive from PC**, **Downloads** shortcut, and clipboard sync — while preserving backward-compatible `RLP2` and `RLP3` single-file interoperability.
- **Optional Browser Share (off by default):** Zero-install offline mobile page using a 128-bit CSPRNG token URL (`http://<pc-ip>:45320/<token>/`), batch-scoped upload tokens with peer-IP binding + item/byte quota + 15-min TTL, single batch approval, nested folder path sanitization, and streaming **PKZIP / ZIP64 ("Download All")** over HTTP/1.1 chunked encoding in bounded `1 MiB` RAM (zero external fonts or CDNs).
- **CLI ([dist/rustlink-cli.exe](dist/rustlink-cli.exe)):** Multi-path and nested-folder batch send (`rustlink-cli send <ip:port> <path1> [path2 ...] [--tcp]`) plus `serve`, `discover`, `qr`, `bench-loopback`, `bench-profile`, `self-check`, `check-path`, `check-qr`, and `firewall-rules`.

## Easiest Ways to Share

### Option A — Any Phone, NO App Needed (Fastest!)
1. Open [dist/rustlink-windows.exe](dist/rustlink-windows.exe) (or install via [dist/rustlink-windows-installer.exe](dist/rustlink-windows-installer.exe), no admin needed).
2. Click **Use Phone Camera (No App)** on the right (disabled by default; uses a temporary 128-bit token URL on your local Wi-Fi).
3. Point your Android or iPhone camera at the QR code to upload batches of photos/files, download any selected file, or tap **Download All** (streaming ZIP/ZIP64).

### Option B — RustLink Android App (TLS 1.3 + SHA-256 Pinning + `RLP3` Batch)
1. Install [dist/rustlink-android.apk](dist/rustlink-android.apk) (`v0.6.0`, Android 10+ / API 29–34).
2. Open RustLink on Windows, click **Copy Link** (or scan the QR code / click **Manual Code**).
3. On Android, tap **Find PC on Wi-Fi** (auto-fills PC IP) or **Paste Link** / **Enter Code** — your phone remembers the paired PC across restarts.
4. Queue multiple files or folders on either side; confirm once per batch when **Auto-accept** is OFF (default).

## Default Ports (Safe Below Windows Hyper-V/WSL2 Exclusion Range)
- PC-to-PC QUIC / TCP TLS 1.3 / 4-Stream Striped: **`45317`** (auto-falls back to `45327`, `45337`, or OS free port)
- Unified UDP Discovery (`RLD1?` responder + PC `WireBeacon` listener): **`45318`**
- Android App (`RLP2`/`RLP3` TLS 1.3): **`45319`** (auto-falls back to `45329`, `45339`, or OS free port)
- Optional Browser Share (HTTP token, off by default): **`45320`** (auto-falls back to `45321–45323`, or OS free port)

## Speed & Benchmarks (`rustc 1.100.1`, `--release`, Real Loopback `256 MiB`)
- **TCP 1-Stream (`TLS 1.3 AES-128-GCM` + `BLAKE3`):** **`737.8 MiB/s`** (`347 ms`)
- **TCP 4-Stream Striped (`FrameType::StripeLane`):** **`703.3–748.5 MiB/s`** (`342–364 ms`) disk-to-disk; **`2,064.5 MiB/s`** (`17.34 Gbps`) RAM ceiling (`128 MiB`)
- **QUIC (`quinn` + tuned `Cubic`):** **`192.0 MiB/s`** (`1,333 ms`)
- Full methodology & caveats in [BENCHMARKS.md](BENCHMARKS.md).

## Release Artifacts (`dist/`)
- `dist/rustlink-windows.exe` (`5,455,872` bytes) — Portable native Win32 Rust GUI (`23.0 MB` idle RAM)
- `dist/rustlink-windows-installer.exe` (`3,985,408` bytes) — Per-user Windows installer (no admin rights)
- `dist/rustlink-cli.exe` (`5,469,184` bytes) — Live CLI with multi-file & nested-folder batching
- `dist/rustlink-android.apk` (`45,533` bytes) — Signed Android 10+ APK (`io.rustlink.app` v0.6.0, `versionCode=7`, `RLP3` batch)
- `dist/SHA256SUMS.txt` — Release SHA-256 checksums

## Docs
[ARCHITECTURE.md](ARCHITECTURE.md) · [PLAN.md](PLAN.md) · [SECURITY.md](SECURITY.md) · [BENCHMARKS.md](BENCHMARKS.md) · [TEST_REPORT.md](TEST_REPORT.md) · [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) · [PROGRESS.md](PROGRESS.md)
