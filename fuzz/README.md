# Fuzzing Targets (Planned)

High-priority `cargo-fuzz` targets to run on Linux/WSL once dependencies are enabled:
1. `frame_decode` — `rustlink_protocol::Frame::decode`
2. `qr_decode` — `rustlink_pairing::QrPairingPayload::decode_uri`
3. `path_sanitize` — `rustlink_core::path::sanitize_relative_path`
4. `bitmap_decode` — `rustlink_storage::ChunkBitmap::decode`
5. `decompression_limits` — `rustlink_compression::DecompressionLimits::validate`
