## Summary
<!-- What changed and why? -->

## Verification
<!-- Check what you ran and include exact command results where helpful -->
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `web/` build (`npm run build`) if website files changed
- [ ] Android APK build (`.\scripts\build-android-apk.ps1`) if Android files changed

## Checklist
- [ ] No cloud relays, telemetry, analytics, remote fonts, or external runtime dependencies introduced
- [ ] No secrets, private keys, keystores, or personal files committed
- [ ] Path sanitization, non-overwriting `KeepBoth` defaults, and explicit user approval defaults preserved
- [ ] Docs/benchmarks updated honestly (no unverified claims)
