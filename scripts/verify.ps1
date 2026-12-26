# Verify RustLink workspace cleanly on Windows PowerShell 5.1.
$ErrorActionPreference = "Stop"

Write-Host "==> Checking formatting"
cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Running clippy"
cargo clippy --workspace --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Running tests"
cargo test --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Running CLI self-check"
cargo run -p rustlink-cli -- self-check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Verification passed"
