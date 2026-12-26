//! RustLink Android native library scaffold.
//!
//! Switch `crate-type` to `["cdylib", "rlib"]` and wire `jni` + `ndk-context` + Slint Android
//! backend once the Android NDK and `aarch64-linux-android` / `armv7-linux-androideabi` /
//! `x86_64-linux-android` targets are installed.

use rustlink_platform_android::{
    clipboard_strategy, AndroidClipboardStrategy, ANDROID_MIN_API_LEVEL,
};

/// Returns the minimum supported Android API level (Android 10 / API 29).
#[must_use]
pub const fn min_api_level() -> u32 {
    ANDROID_MIN_API_LEVEL
}

/// Returns the privacy-compliant clipboard strategy for Android.
#[must_use]
pub const fn active_clipboard_strategy(api_level: u32, focused: bool) -> AndroidClipboardStrategy {
    clipboard_strategy(api_level, focused)
}
