//! Android 10+ (API 29+) platform integration contracts respecting scoped storage and privacy rules.
//!
//! Never requests root, never uses accessibility services to bypass clipboard restrictions, and
//! never treats `content://` URIs as ordinary filesystem paths.

/// Android API level constants.
pub const ANDROID_MIN_API_LEVEL: u32 = 29; // Android 10

/// Classifies how a selected Android item must be streamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AndroidSourceRef {
    /// Storage Access Framework / MediaStore content URI (must stream via ContentResolver).
    ContentUri {
        /// Raw `content://` URI string.
        uri: String,
        /// True only if the provider supports random-access seeking.
        seekable: bool,
    },
    /// App-private internal/external sandbox path.
    AppPrivatePath(String),
}

impl AndroidSourceRef {
    /// Returns true if sender-side chunk-random-access resume is natively supported.
    #[must_use]
    pub const fn supports_random_access_resume(&self) -> bool {
        match self {
            Self::ContentUri { seekable, .. } => *seekable,
            Self::AppPrivatePath(_) => true,
        }
    }
}

/// Evaluates whether Android permits reading the clipboard directly in the current state.
#[must_use]
pub const fn can_read_clipboard_directly(api_level: u32, is_focused_foreground: bool) -> bool {
    if api_level >= ANDROID_MIN_API_LEVEL {
        is_focused_foreground
    } else {
        true
    }
}

/// Recommended user-facing clipboard strategy for Android 10+.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidClipboardStrategy {
    /// App has window focus — automatic foreground sync permitted.
    ForegroundAutoSync,
    /// App is backgrounded — use manual Send Clipboard tile, notification, or Share menu.
    ManualOrShareSheet,
}

/// Selects the compliant clipboard strategy for the given Android API level and focus state.
#[must_use]
pub const fn clipboard_strategy(
    api_level: u32,
    is_focused_foreground: bool,
) -> AndroidClipboardStrategy {
    if can_read_clipboard_directly(api_level, is_focused_foreground) {
        AndroidClipboardStrategy::ForegroundAutoSync
    } else {
        AndroidClipboardStrategy::ManualOrShareSheet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_android_10_background_clipboard_restriction() {
        assert_eq!(
            clipboard_strategy(34, false),
            AndroidClipboardStrategy::ManualOrShareSheet
        );
        assert_eq!(
            clipboard_strategy(34, true),
            AndroidClipboardStrategy::ForegroundAutoSync
        );
    }

    #[test]
    fn non_seekable_content_uri_flags_no_random_access() {
        let src = AndroidSourceRef::ContentUri {
            uri: "content://provider/doc/42".to_owned(),
            seekable: false,
        };
        assert!(!src.supports_random_access_resume());
    }
}
