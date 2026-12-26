# RustLink — Progress Log

## 2026-12-25

- **Phase 1 — Audit & Design (DONE):** Audited toolchain, disk space, crate versions/features on `crates.io`; wrote architecture, plan, threat model, CI workflow, and workspace configs.
- **Phase 2 — Pure-Rust Modular Core (DONE):** Implemented all 14 library crates + 3 app crates; initial zero-dep foundation passed `fmt`, `clippy -D warnings`, 35/35 unit tests.
- **Phase 3 — Live Crypto, QUIC, TLS 1.3, Zstd, BLAKE3, mDNS, QR, Storage (DONE):**
  - Integrated `tokio 1.55.0`, `quinn 0.11.12`, `rustls 0.23.49`, `tokio-rustls 0.26.6`, `ring 0.17.14`, `rcgen 0.14.12`, `blake3 1.8.9`, `zstd 0.14.6`, `mdns-sd 0.23.1`, `qrcode 0.15.0`, `if-addrs 0.16.0`, `windows-sys 0.101.0`.
  - Added ECDSA P-256 + Ed25519 X.509 `DeviceId` derivation for cross-platform TLS 1.3 interop.
  - All **42/42 unit tests passed** (including real Windows DPAPI, Zstd roundtrip, `LocalDiskStorage` disk staging + `KeepBoth`, TLS 1.3 identity verification).
  - Caught and fixed two real issues during loopback & cross-process E2E tests:
    1. Quinn endpoint/connection drop race before peer reads final `TransferComplete` ACK (`conn.closed()` bounded wait).
    2. Zstd high-compression ratio on repetitive text exceeding initial `16:1`/`512:1` bomb guard (raised to `4096:1` while keeping hard `16 MiB` per-chunk cap + BLAKE3 verification).
- **Phase 4 — Final Release Artifacts Built & Verified (`dist/`):**
  - `dist/rustlink-cli.exe` (`4.65 MB`) — verified `self-check`, `qr`/`check-qr`, `64 MiB` loopback benchmark (`34.2 MiB/s` QUIC, `51.4 MiB/s` TCP+TLS 1.3), cross-process QUIC+Zstd & TCP+TLS+`KeepBoth` E2E transfers (exact SHA-256 match).
  - `dist/rustlink-windows.exe` (`4.56 MB`) — native Win32 Rust GUI (switched from Slint after Slint 1.19 pulled 300+ crates hitting disk-full; `apps/windows/ui/main.slint` retained). Verified visible window launch at **18.75 MB WorkingSet RAM**.
  - `dist/rustlink-windows-installer.exe` (`3.47 MB`) — per-user non-admin `iexpress.exe` installer bundling GUI + CLI + install/uninstall scripts.
  - `dist/rustlink-android.apk` (`29 KB`) — signed, zipaligned, `apksigner verify`-verified Android 10+ (API 29–34) APK (Java protocol v1.0 glue; native `librustlink_android.so` deferred until NDK + disk space available).
  - `dist/SHA256SUMS.txt` generated.
- **Disk Status:** `1,464.2 MB` free on `C:\`.

## 2026-12-26

- **Phase 5 — Connectivity & Reliability Fixes (DONE):** Moved default ports below Hyper-V exclusions (`45317–45320`), filtered virtual/VPN/APIPA adapters with Wi-Fi priority, made QUIC/TCP accept loops resilient, fixed foreground confirmation dialogs, added Android pairing persistence & parallel connect, and built optional Browser Share.
- **Phase 6 — Quick Share-Style UI Overhaul & Unified Discovery (DONE):**
  - Overhauled `apps/windows/src/main.rs` with a double-buffered rounded-card canvas (Dark/Light toggle, hero multi-file dropzone + `pick_files_dialog`, pulsing Nearby Devices radar, clickable device tiles, Phone QR card + 1-click Camera Share toggle, Settings drawer, live rounded progress bar, reverse-order hit-testing for nested pills).
  - Overhauled `apps/windows/src/webshare.rs` (pulsing avatar ring, multi-file upload progress, list of all selected Windows files, clipboard Send/Get, zero external fonts/CDNs) and `apps/android/apk-project/src/io/rustlink/app/MainActivity.java` (`v0.5.0`, `versionCode=5`, Quick Share dark cards + automatic `RLD1?` Wi-Fi PC discovery).
  - Consolidated UDP `45318` into a single listener inside `apps/windows/src/phone.rs` using `rustlink_discovery::parse_udp_beacon`, eliminating the double-bind conflict between `RLD1?` replies and PC `WireBeacon` discovery.
  - Verified: `cargo test --workspace` (**44 passed, 0 failed**), `phone::tests::android_interop` (**PASS, `2.11s`**), live Windows launch (**`20.11 MB` RAM**, TCP `45317,45319`, UDP `5353,45317,45318`, Browser Share OFF by default), live `RLD1?` JSON reply (`{"v":1,"name":"SOURAVJS","ip":"192.168.31.182","port":45319,"kind":"windows"}`), cross-process CLI E2E (**`QUIC E2E=True | TCP-TLS KeepBoth E2E=True`**), rebuilt installer + signed APK `v0.5.0` + `dist/SHA256SUMS.txt`.
- **Disk Status:** `21.85 GB` free on `C:\`.
- **Phase 7 — Maximum-Throughput Turbo Engine (`2026-12-26`, DONE):**
  - Profiled real ceilings (`bench-profile --mb 128`): BLAKE3 `2,844.4 MiB/s`, disk write `1,122.8 MiB/s`, disk read `1,391.3 MiB/s`, 1-stream TCP+TLS `474.1 MiB/s`, **4-stream TCP+TLS `2,064.5 MiB/s` (`17.34 Gbps`)**.
  - Added `fast_tls_provider()` (`TLS13_AES_128_GCM_SHA256` first), `socket2` `8 MiB` buffers + tuned `CubicConfig` QUIC, single-pass zero-copy pipelined `engine.rs` + `StagedFileWriter`, **4-stream parallel striped `TCP+TLS 1.3` (`FrameType::StripeLane = 18`)**, Android/Windows **`RLP3` (`1 MiB` blocks, `v0.5.1`)**, and `1 MiB` buffered Browser Share.
  - Real `256 MiB` incompressible disk→disk loopback: QUIC **`185.0 MiB/s` (`1.97×`)**, TCP 1-Stream **`737.8 MiB/s` (`5.03×`)**, TCP 4-Stream **`748.5 MiB/s` (`5.11×` vs baseline TCP / `7.96×` vs baseline QUIC)**.
  - Verified: 44/44 unit tests, `RLP3` + `RLP2` `PhoneInterop` (`30.1–43.0 MiB/s`), cross-process `QUIC=True | TCP-TLS-KeepBoth=True | 4-Stream-Striped-12MiB=True` (`30 ms` tx / `20 ms` rx), live Windows GUI (`20.25 MB` RAM, UDP `RLD1?` OK, Browser Share OFF), rebuilt installer + signed APK `v0.5.1` + `dist/SHA256SUMS.txt`.
- **Disk Status:** `18.95 GB` free on `C:\`.
- **Phase 8 — Complete Multi-File & Folder Batching Release (`v0.6.0`, `2026-12-26`, DONE):**
  - Teamwork multi-agent team implemented multi-file & nested-folder batching across Windows GUI/CLI, `phone.rs`, Android APK (`v0.6.0`, `versionCode=7`, `RLP3 op=11 / op=13`), and Browser Share (streaming PKZIP/ZIP64 `zip_stream.rs`, batch-scoped 128-bit upload tokens, single batch approval, zero external URLs/CDNs) before stopping on `429` quota limit.
  - Picked up directly, audited security defaults (`auto_accept_paired: false`, `web_share: None`, `usesCleartextTraffic="false"`), ran full verification: `cargo test --workspace` (**66 passed, 0 failed, 1 ignored**), `PhoneInterop` (`RLP2` + `RLP3` + batch, **PASS**), cross-process CLI E2E (**`QUIC=True | TCP-TLS-KeepBoth=True | 4-Stream-Striped-12MiB=True | MultiFile-Folder-Batch=True`**), `bench-loopback --mb 256` (QUIC **`192.0 MiB/s`**, TCP 1-Stream **`737.8 MiB/s`**, TCP 4-Stream **`703.3 MiB/s`**), live Windows GUI (`23.0 MB` RAM, UDP `RLD1?` OK, Browser Share OFF), rebuilt installer + verified signed APK `v0.6.0` + `dist/SHA256SUMS.txt`.
- **Disk Status:** `13.15 GB` free on `C:\`.
- **Phase 9 — Obsidian-Violet Brand Redesign, Logos & Free GitHub SaaS Website (`2026-12-26`, DONE):**
  - Created unified geometric purple lightning-arrow **R** brand logo (`website/assets/rustlink-logo.svg`, `apps/android/apk-project/res/drawable/ic_rustlink.xml`, matching `styles.xml`, vector GDI logo in `apps/windows/src/main.rs`, inline SVG logo in `apps/windows/src/webshare.rs`).
  - Redesigned Windows GUI to obsidian-violet sidebar layout (`Home`, `Transfers`, `Settings`, `About` with colorful file-type badges, Light/Dark mode, and GitHub link), Android APK `v0.6.0` UI, and Browser Share UI (zero external URLs/CDNs in apps).
  - Built standalone zero-CDN SaaS website (`website/index.html`, `styles.css`, `app.js`, `assets/hero-devices.png`) linked to `https://github.com/Jack026/rustlink`, passing Design Evaluator Round 1 (`PASS`) with polish fixes applied.
  - Verified rebuilt apps (`cargo test --workspace`: **66 passed, 0 failed**, `PhoneInterop`: **PASS**, live Windows GUI **`20.09 MB` RAM**, TCP `45317,45319`, UDP `45317,45318`, Browser Share OFF, `RLD1?` clean, installer + signed APK `v0.6.0` + `dist/SHA256SUMS.txt`).
- **Disk Status:** `12.51 GB` free on `C:\`.
