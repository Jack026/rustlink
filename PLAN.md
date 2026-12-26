# RustLink — Environment Audit, Dependency Matrix & Execution Plan

## 1. Environment Audit (Captured 2026-12-25)

| Component | Detected Status | Notes |
| --- | --- | --- |
| **OS** | Windows 11 Home Insider Preview (`10.0.26320`, 64-bit) | AMD Ryzen 7 6800H (8C/16T), 15.3 GB RAM |
| **Free Disk Space (`C:\`)** | **~246.8 MB free** (CRITICAL BLOCKER) | `G:\` mirrors virtual space (~246.8 MB free). Full external Rust deps + Slint + Quinn/Rustls + target + Android NDK require ~10–15 GB free. |
| **Rust Toolchain** | `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1` / `rustup 1.29.3` | Active default: `stable-x86_64-pc-windows-gnu` (only target installed) |
| **C/C++ Toolchain (MinGW)** | `gcc`, `g++`, `dlltool`, `ar`, `windres` at `C:\ProgramData\mingw64\mingw64\bin` | Usable with `x86_64-pc-windows-gnu` |
| **MSVC / Windows SDK** | VS 2022 directory empty (`cl.exe` missing); Windows Kits `10.0.26100.0` present | `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` require VS Build Tools |
| **Android SDK** | `C:\Users\soura\AppData\Local\Android\Sdk` (platforms 30–37.0, build-tools 30.0.3–36.0.0, cmdline-tools/latest) | Ready once NDK + env vars configured |
| **Android NDK** | **MISSING** | Required for compiling Rust `.so` libraries for Android (`arm64-v8a`, `armeabi-v7a`, `x86_64`) |
| **Java / Gradle / ADB** | JDK 22 & 23 (`JAVA_HOME=C:\Program Files\Java\jdk-23`), `gradle.exe`, `adb.exe` | Ready |
| **Build Helpers** | `cmake.exe`, `ninja.exe`, `git.exe` | Present |
| **Missing Cargo/Packaging Tools** | `cargo-ndk`, `cargo-apk`, `cargo-audit`, `cargo-deny`, `makensis`, `wix` | Install after disk space freed & user authorized |
| **Cargo Cache** | 0 cached crates in `~/.cargo/registry/cache` | Zero offline crate cache yet |

### Measured Reclaimable Space Candidates (Read-Only — Nothing Deleted)
Reported in terminal log `task-14.log` once complete (Windows Temp measured at ~346.6 MB). User action required to free disk space before adding heavy external dependencies or installing Android NDK.

## 2. Dependency Compatibility Matrix (Target Production Dependencies)

These crates are planned for full feature activation once disk space permits fetching and compiling them (exact versions verified via `crates.io` at activation time — none are fabricated in `Cargo.toml` today):

| Capability | Planned Crate | Target Platform | License | Status |
| --- | --- | --- | --- | --- |
| Async runtime | `tokio` (`rt-multi-thread`, `net`, `io-util`, `sync`, `time`, `fs`) | Windows, Android | MIT | Deferred (disk) |
| QUIC transport | `quinn` | Windows, Android | MIT/Apache-2.0 | Deferred (disk) |
| TLS 1.3 | `rustls` (with `ring` or `aws-lc-rs`) | Windows, Android | Apache-2.0/ISC/MIT | Deferred (disk) |
| Persistent identity | `ed25519-dalek` | Windows, Android | BSD-3-Clause | Deferred (disk) |
| Key agreement / AEAD | `x25519-dalek`, `chacha20poly1305` | Windows, Android | BSD/MIT/Apache-2.0 | Deferred (disk) |
| CSPRNG | `rand` / `rand_core` (`os_rng`) | Windows, Android | MIT/Apache-2.0 | Deferred (disk) |
| Hashing | `blake3` | Windows, Android | CC0/Apache-2.0 | Deferred (disk) |
| Compression | `zstd` | Windows, Android | MIT | Deferred (disk) |
| mDNS / DNS-SD | `mdns-sd` | Windows, Android | MIT/Apache-2.0 | Deferred (disk) |
| QR generation | `qrcode` | Windows, Android | MIT/Apache-2.0 | Deferred (disk) |
| Serialization | `serde` (or zero-dep wire codec retained) | Windows, Android | MIT/Apache-2.0 | Optional |
| UI Framework | `slint` (winit/software or skia backend) | Windows, Android | GPL-3.0/Royalty-free/Commercial | Deferred (disk) |
| Windows APIs | `windows` (`windows-rs`) | Windows only | MIT/Apache-2.0 | Deferred (disk) |
| Android JNI | `jni`, `ndk-context`, `android_logger` | Android only | MIT/Apache-2.0 | Deferred (disk) |
| Property/Bench | `proptest`, `criterion` | Dev only | MIT/Apache-2.0 | Deferred (disk) |

**License note on Slint:** Verify exact chosen Slint license tier (GPLv3-only vs Royalty-free Desktop/Mobile vs Commercial) before open-source release packaging.

## 3. Phased Execution Plan

- **Phase 1 — Environment Audit & Architecture (DONE):** Toolchain audit, disk blocker identification, workspace layout, docs, dependency matrix.
- **Phase 2 — Shared Pure-Rust Core (IN PROGRESS — compiles offline with zero external deps):** Implement `core`, `protocol`, `security` (policy/traits), `discovery`, `pairing`, `transport` (SmartConnect ranking + backoff), `storage` (path jail + conflict resolver + journal format), `compression` (decision policy + bomb guard), `transfer` (chunk sizer + scheduler + manifest + state machine), `clipboard` (loop prevention + privacy filter), `diagnostics` (redacting logger + bottleneck detector), `ui` (view-model), `platform-windows`, `platform-android`, and `apps/cli`.
- **Phase 3 — External Crypto/Transport Activation (BLOCKED ON DISK SPACE):** Wire `quinn`, `rustls`, `ed25519-dalek`, `blake3`, `zstd`, `tokio`, `mdns-sd`, `qrcode`.
- **Phase 4 — Native Windows App & Slint UI (BLOCKED ON DISK SPACE):** Slint UI screens, tray icon, native clipboard notifications, drag-and-drop, DPAPI key storage, firewall guidance.
- **Phase 5 — Native Android App & APK Packaging (BLOCKED ON DISK SPACE + ANDROID NDK):** Install NDK, add `aarch64-linux-android` / `armv7-linux-androideabi` / `x86_64-linux-android` targets, wire JNI + SAF + MediaStore + foreground service + share target + camera QR scanner, assemble APK via Gradle.
- **Phase 6 — Bluetooth Fallback & Hotspot Workflows:** BLE advertising/GATT discovery + guided hotspot setup on real devices.
- **Phase 7 — Hardening, Fuzzing, Benchmarks & Release Artifacts:** `cargo fuzz`, `cargo audit`, `cargo deny`, real LAN throughput/latency benchmarks, hardware validation on Windows + Android 10+ devices, portable EXE + installer + APK + SHA-256 checksums.
