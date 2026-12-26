# Benchmarks

See [../BENCHMARKS.md](../BENCHMARKS.md) for measured results, hardware details, and methodology.

Reproduce the built-in loopback benchmarks with `rustlink-cli`:

```powershell
cargo run --release -p rustlink-cli -- bench-loopback --mb 256
cargo run --release -p rustlink-cli -- bench-profile --mb 128
```
