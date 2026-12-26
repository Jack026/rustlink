# RustLink — Test Report

> **Updated:** 2026-12-26  
> **Host:** Windows 11 `10.0.26320` (x86_64), Wi-Fi `192.168.31.182`, `rustc 1.100.1`, `13.15 GB` free

## Release Scope Verified (`v0.6.0` Multi-File & Folder Batching)
- **Windows GUI (`apps/windows/src/main.rs`):** Batch queue with multi-file & folder picking/drop, item removal/clearing, single batch approval prompt (`ApprovedBatches`), aggregate + per-item progress (`BatchProgressModel`), cancel/retry, and one-click folder opening; Browser Share & Auto-accept strictly default to OFF.
- **Phone Bridge & Android APK (`apps/windows/src/phone.rs`, `RustLinkEngine.java`, `MainActivity.java`, `v0.6.0` / `versionCode=7`):** Preserves `RLP2` and `RLP3` single-file interoperability while adding `RLP3` batch send/receive (`op=11 / op=13`), single batch approval, nested relative path sanitization, and non-overwriting `KeepBoth` publish.
- **Browser Share (`apps/windows/src/webshare.rs`, `apps/windows/src/zip_stream.rs`):** Streaming PKZIP / ZIP64 ("Download All", CRC-32 IEEE 802.3, bounded `1 MiB` RAM), batch-scoped 128-bit upload tokens (peer-IP bound, quota, 15-min TTL), single batch approval, zero external URLs/CDNs.
- **CLI (`apps/cli/src/main.rs`):** Multi-path & nested-folder batch sending (`send <ip:port> <path1> [path2 ...] [--tcp]`) with `handle_incoming_stream` batch receiving.

## Verified Results

| Test | Result |
| --- | --- |
| `cargo test --workspace` | **66 passed, 0 failed, 1 ignored** (zero errors, zero warnings) |
| `cargo test -p rustlink-windows phone::tests::android_interop -- --ignored` (`RLP2` + `RLP3` + multi-file batch + `16 MiB` Java→Rust) | **PASS** (`3.63 s`; `16 MiB` debug `448 ms` / `35.7 MiB/s`) |
| `dist\rustlink-cli.exe bench-loopback --mb 256` (incompressible disk→disk, BLAKE3 OK) | **PASS** — QUIC **`192.0 MiB/s`**, TCP 1-Stream **`737.8 MiB/s`**, TCP 4-Stream **`703.3 MiB/s`** |
| Cross-process CLI E2E (`45437`) | **PASS** — `QUIC=True \| TCP-TLS-KeepBoth=True \| 4-Stream-Striped-12MiB=True \| MultiFile-Folder-Batch=True` (exact SHA-256 on all files & nested folders `Trip/day1/note.txt`, `Trip/day2/info.txt`) |
| Live `dist\rustlink-windows.exe` launch & RAM (redesigned obsidian-violet sidebar UI) | **PASS** — `ALIVE=True`, `TITLE='RustLink'`, **`20.09 MB`** WorkingSet RAM, TCP `45317,45319`, UDP `45317,45318`, Browser Share **OFF** (`45320` closed) |
| Live UDP `RLD1?` discovery responder (`127.0.0.1:45318`) | **PASS** — `{"v":1,"name":"SOURAVJS","ip":"192.168.31.182","port":45319,"kind":"windows"}` |
| Static offline & security audit | **PASS** — `auto_accept_paired: false`, `web_share: None`, `android:usesCleartextTraffic="false"`, zero remote URLs/fonts/CDNs/telemetry |
| `dist\rustlink-android.apk` (`io.rustlink.app` `v0.6.0`, `versionCode=7`, API 29–34, purple **R** icon & UI) | **PASS** — `aapt2 dump badging` & `apksigner verify` OK (`45,533` bytes) |
| `dist\rustlink-windows-installer.exe` | **PASS** — built cleanly with `iexpress.exe` (`3,989,504` bytes) |
| SaaS Website (`website/index.html`) | **PASS** (Evaluator Round 1: `PASS` — zero external requests, zero console errors, 375–1440px responsive, linked to `https://github.com/Jack026/rustlink`) |

## Checksums (`dist/SHA256SUMS.txt`)
- `rustlink-windows.exe` (`5,469,184` bytes): `95016b8e5e755e7a40a58e29c0ef2230940877112914b544bcdfd4a79e36c8dd`
- `rustlink-windows-installer.exe` (`3,989,504` bytes): `f22abae6d9b1b644da6516b062c5651192d182fbfae0129176b035f1f772334d`
- `rustlink-cli.exe` (`5,469,184` bytes): `a80bc6747bd5a568d5c96bf6fffa51510564a10106daf176d72913bc07378577`
- `rustlink-android.apk` (`45,533` bytes): `0eadd3836f54e36b3a4bbacc72122294a59471623304aa39f5d6f63908be198e`

## Not Yet Run / Honest Limitations
- **Physical Android phone hardware testing** (`adb devices` showed 0 attached devices); real phone-to-PC Wi-Fi batch transfers and live phone-browser camera scanning of ZIP64 "Download All" have not been executed on a physical phone.
- **Browser Share** uses plain local HTTP with a 128-bit URL token (disabled by default); use the **RustLink Android app** for TLS 1.3 + SHA-256 certificate pinning.
- Automated Win32 GUI visual click/drag tests were not executed beyond live window creation, socket binding, TCP reachability, and UDP `RLD1?` checks.
