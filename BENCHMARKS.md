# RustLink — Benchmarks (Measured on Real Build Host)

> **Updated:** 2026-12-26  
> **Host:** Windows 11 `10.0.26320` (x86_64), AMD Ryzen 7 6800H (8C/16T), 15.3 GB RAM, `13.15 GB` free  
> **Toolchain:** `rustc 1.100.1`, `stable-x86_64-pc-windows-gnu`, `--release` (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "abort"`)

## Hardware & Crypto Ceilings (`dist\rustlink-cli.exe bench-profile --mb 128`)

| Stage | Elapsed (`128 MiB`) | Throughput |
| --- | --- | --- |
| Raw BLAKE3 (1-thread, RAM) | `45.0 ms` | **2,844.4 MiB/s** (`23.86 Gbps`) |
| Raw Disk Write (OS cache) | `114.0 ms` | **1,122.8 MiB/s** |
| Raw Disk Read (OS cache) | `92.0 ms` | **1,391.3 MiB/s** |
| Raw TCP Plaintext (1-stream, RAM) | `118.0 ms` | **1,084.7 MiB/s** |
| TCP+TLS 1.3 `AES-128-GCM` (1-stream, RAM) | `270.0 ms` | **474.1 MiB/s** |
| **TCP+TLS 1.3 `AES-128-GCM` (4-stream parallel, RAM)** | **`62.0 ms`** | **2,064.5 MiB/s** (**`17.34 Gbps`**) |
| QUIC `Cubic` tuned (1-stream, RAM) | `824.0 ms` | **155.3 MiB/s** |
| QUIC `Cubic` tuned (4-stream, 1 conn, RAM) | `1,055.0 ms` | **121.3 MiB/s** |

## End-to-End Encrypted Disk-to-Disk Benchmarks (Before vs After)

Every transfer below encrypts end-to-end with **TLS 1.3 (`TLS13_AES_128_GCM_SHA256`)**, reads real incompressible bytes from disk, writes to disk, and verifies **BLAKE3** integrity.

| Payload | Transport | Earlier Baseline | Turbo Release | Speedup |
| --- | --- | --- | --- | --- |
| `256.0 MiB` (`v0.6.0` final) | QUIC (`quinn` + tuned `Cubic` + BLAKE3) | `2,722 ms` (`94.0 MiB/s`) | **`1,333 ms` (`192.0 MiB/s`)** | **2.04×** |
| `256.0 MiB` (`v0.6.0` final) | TCP 1-Stream (TLS 1.3 + `8 MiB` `socket2` + pipelined) | `1,746 ms` (`146.6 MiB/s`) | **`347 ms` (`737.8 MiB/s`)** | **5.03×** |
| `256.0 MiB` (`v0.6.0` final) | **TCP 4-Stream Striped (`FrameType::StripeLane`)** | — | **`342–364 ms` (`703.3–748.5 MiB/s`)** | **4.80–5.11× vs TCP** |
| `64.0 MiB` | QUIC / TCP 1-Stream / **TCP 4-Stream** | `82.9` / `159.2` MiB/s | **`114.1` / `397.5` / `507.9 MiB/s`** | **3.19×–6.13×** |
| `12.0 MiB` | Cross-process CLI 4-Stream Striped (incl. 4× TLS handshakes) | — | **`36 ms` tx (`333.3 MiB/s`), `25 ms` rx** | Exact SHA-256 OK |
| `56 B` (3 files + nested folders) | Cross-process CLI batch (`photo.txt`, `Trip/day1/note.txt`, `Trip/day2/info.txt`) | — | **`13 ms`** (single connection + batch approval) | Exact SHA-256 OK |
| `41.0 KiB` | Cross-process CLI QUIC+Zstd / TCP-TLS+Zstd (`KeepBoth`) | `35 ms` / `32 ms` (`146 KiB`) | **`4 ms` / `3 ms`** | **~9–10× faster** |
| `16.0 MiB` | Java JVM ↔ Rust `RLP3` (`1 MiB` blocks, `sync_all()`) | — | **`372–708 ms` (`22.6–43.0 MiB/s` debug) / `531 ms` (`30.1 MiB/s` release)** | SHA-256 OK |
| Windows GUI | Idle/startup WorkingSet RAM (`dist\rustlink-windows.exe`) | `18.75 MiB` | **`23.0 MiB`** | `5.46 MB` exe |

## Honest Caveats
- Sustained back-to-back multi-GB writes on this laptop can saturate the NVMe SLC write cache and trigger OS NTFS/Defender flush pauses (observed `34.8–38.5 MiB/s` briefly during back-to-back `1+ GiB` benchmark bursts).
- **No physical Android phone ↔ Windows PC Wi-Fi benchmark** has been executed (`adb devices` showed 0 attached devices). Java `RLP3` loopback speed above reflects pure-JVM `SSLSocket` + `MessageDigest` + Windows `sync_all()` fsync, not Android ARMv8 hardware crypto.
- No superiority claim over LocalSend, AirDrop, Quick Share, KDE Connect, or Syncthing is made without head-to-head physical LAN tests.

## Reproducible Commands
```powershell
dist\rustlink-cli.exe bench-loopback --mb 256
dist\rustlink-cli.exe bench-profile --mb 128
```
