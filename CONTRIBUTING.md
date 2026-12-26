# Contributing to RustLink

Thank you for helping improve **RustLink** — a free, open-source, offline-first file sharing tool for Windows and Android.

## Ways to Contribute

- **Report bugs** using the [Bug Report template](.github/ISSUE_TEMPLATE/bug_report.yml).
- **Suggest features** using the [Feature Request template](.github/ISSUE_TEMPLATE/feature_request.yml).
- **Test on real hardware** (physical Android devices, Wi-Fi hotspots, Ethernet, router client-isolation networks) and share findings.
- **Improve code, docs, or website** via pull requests.

## Development Setup

### Prerequisites
- **Rust stable** (`rustfmt` + `clippy` components)
- **Windows:** Windows 10/11 SDK (or MinGW-w64 GNU toolchain matching your Rust host target)
- **Android APK (optional):** Android SDK build-tools `36.0.0`, `platforms/android-34`, and JDK (`javac`/`keytool`)
- **Website `web/` (optional):** Node.js 22+ and npm

### Common Commands

```powershell
# Format check
cargo fmt --all -- --check

# Strict lint check (matches CI)
cargo clippy --workspace --all-targets -- -D warnings

# Run workspace tests
cargo test --workspace

# Run core subsystem self-check
cargo run -p rustlink-cli -- self-check

# Optional: Java <-> Rust Android protocol interop test (requires JDK)
cargo test -p rustlink-windows phone::tests::android_interop -- --ignored

# Optional: build Windows installer / Android APK
.\scripts\build-windows-installer.ps1
.\scripts\build-android-apk.ps1

# Optional: build the 3D SaaS website
Set-Location web
npm ci
npm run build
```

## Engineering Guidelines

- **Offline & zero telemetry:** Never introduce cloud relays, analytics, ad SDKs, remote fonts, or external runtime dependencies in the desktop/mobile apps or Browser Share page.
- **No unsafe shortcuts:** Keep `#![deny(unsafe_code)]`, avoid `unwrap()`/`expect()`/`panic!()` in recoverable production paths, and never implement custom cryptography.
- **Fail-closed safety:** Preserve strict relative path sanitization, non-overwriting default conflict policy (`KeepBoth`), and explicit approval defaults (`auto_accept_paired: false`, Browser Share OFF by default).
- **Honest benchmarks & claims:** Only record measured results with reproducible commands and hardware notes in [BENCHMARKS.md](BENCHMARKS.md).
- **Keep PRs focused:** Explain *what* changed, *why*, and list the exact verification commands you ran.

## Security Issues

Please **do not** report security vulnerabilities in public issues. See [SECURITY.md](SECURITY.md) for private reporting instructions.

## License

By contributing, you agree that your contributions will be dual-licensed under `MIT OR Apache-2.0` (see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)).
