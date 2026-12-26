//! Platform-independent UI view-model, navigation, theme, and honest transfer card formatting.
//!
//! No fake progress bars or simulated connection states are ever produced here.

use rustlink_core::{EndpointKind, FileKind, TransferId};
use rustlink_transfer::TransferState;

/// Application theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Follow OS light/dark setting.
    #[default]
    System,
    /// Light mode.
    Light,
    /// Dark mode.
    Dark,
}

/// Primary navigation sections specified by RustLink UX design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum NavSection {
    /// Connection status, nearby devices, QR pairing, quick-send, active transfers.
    #[default]
    Home,
    /// Discovered local devices.
    NearbyDevices,
    /// File/folder picker and drag-and-drop dropzone.
    SendFiles,
    /// Clipboard sync controls and opt-in history.
    Clipboard,
    /// Completed/failed transfer history.
    TransferHistory,
    /// Paired/trusted device management and revocation.
    TrustedDevices,
    /// Theme, download folder, compression, bandwidth cap, privacy rules.
    Settings,
    /// Network interfaces, error log, privacy-safe report export.
    Diagnostics,
}

impl NavSection {
    /// Returns all 8 navigation sections in display order.
    #[must_use]
    pub const fn all() -> [Self; 8] {
        [
            Self::Home,
            Self::NearbyDevices,
            Self::SendFiles,
            Self::Clipboard,
            Self::TransferHistory,
            Self::TrustedDevices,
            Self::Settings,
            Self::Diagnostics,
        ]
    }

    /// Returns the accessible display label for the navigation item.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::NearbyDevices => "Nearby Devices",
            Self::SendFiles => "Send Files",
            Self::Clipboard => "Clipboard",
            Self::TransferHistory => "Transfer History",
            Self::TrustedDevices => "Trusted Devices",
            Self::Settings => "Settings",
            Self::Diagnostics => "Diagnostics",
        }
    }
}

/// Data model backing one transfer card in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferCardModel {
    /// Transfer ID.
    pub transfer_id: TransferId,
    /// File display name.
    pub file_name: String,
    /// File type classification.
    pub file_kind: FileKind,
    /// Total bytes.
    pub total_bytes: u64,
    /// Verified transferred bytes.
    pub transferred_bytes: u64,
    /// Instantaneous throughput in bytes/sec.
    pub current_speed_bps: u64,
    /// Average throughput in bytes/sec.
    pub average_speed_bps: u64,
    /// Active connection link kind.
    pub connection_kind: EndpointKind,
    /// Current state.
    pub state: TransferState,
}

impl TransferCardModel {
    /// Computes honest percentage progress (`0..=100`).
    #[must_use]
    pub fn progress_percent(&self) -> u8 {
        if self.total_bytes == 0 {
            return if self.state == TransferState::Completed {
                100
            } else {
                0
            };
        }
        let pct = self
            .transferred_bytes
            .min(self.total_bytes)
            .saturating_mul(100)
            .checked_div(self.total_bytes)
            .unwrap_or(0);
        u8::try_from(pct).unwrap_or(100)
    }

    /// Returns remaining bytes.
    #[must_use]
    pub const fn remaining_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.transferred_bytes)
    }

    /// Returns estimated remaining seconds, or `None` when speed is zero.
    #[must_use]
    pub fn eta_seconds(&self) -> Option<u64> {
        let speed = if self.average_speed_bps > 0 {
            self.average_speed_bps
        } else {
            self.current_speed_bps
        };
        if speed == 0 {
            return None;
        }
        let rem = self.remaining_bytes();
        rem.saturating_add(speed.saturating_sub(1))
            .checked_div(speed)
    }
}

/// Summary model backing a multi-file/folder batch queue and aggregate progress footer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchProgressModel {
    /// Total queued or active items.
    pub total_items: usize,
    /// Zero-based active item index (`0..total_items`).
    pub current_index: usize,
    /// Display relative path of the currently transferring item.
    pub current_relative_path: String,
    /// Total aggregate bytes across all items in the batch.
    pub total_bytes: u64,
    /// Verified aggregate bytes transferred so far.
    pub transferred_bytes: u64,
    /// Aggregate average throughput in bytes/sec.
    pub avg_speed_bps: u64,
    /// Current transfer state.
    pub state: TransferState,
}

impl BatchProgressModel {
    /// Computes honest aggregate completion percentage (`0..=100`).
    #[must_use]
    pub fn progress_percent(&self) -> u8 {
        if self.total_bytes == 0 {
            return if self.state == TransferState::Completed {
                100
            } else {
                0
            };
        }
        let pct = self
            .transferred_bytes
            .min(self.total_bytes)
            .saturating_mul(100)
            .checked_div(self.total_bytes)
            .unwrap_or(0);
        u8::try_from(pct).unwrap_or(100)
    }

    /// Formats a concise footer label for the active batch transfer.
    #[must_use]
    pub fn format_status_label(&self, verb: &str) -> String {
        let item_num = self.current_index.saturating_add(1).min(self.total_items);
        let speed = format_speed(self.avg_speed_bps);
        if self.total_items <= 1 {
            format!("{verb} {} • {speed}", self.current_relative_path)
        } else {
            format!(
                "{verb} {item_num}/{} {} • {speed}",
                self.total_items, self.current_relative_path
            )
        }
    }
}

/// Formats a concise batch queue summary (`"N item(s) • Total X"`).
#[must_use]
pub fn format_batch_summary(item_count: usize, total_bytes: u64) -> String {
    let noun = if item_count == 1 { "item" } else { "items" };
    format!("{item_count} {noun} • Total {}", format_bytes(total_bytes))
}

/// Formats byte counts cleanly using IEC binary units (`B`, `KiB`, `MiB`, `GiB`, `TiB`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    const TIB: u64 = GIB * 1024;
    if bytes < KIB {
        format!("{bytes} B")
    } else if bytes < MIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else if bytes < GIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes < TIB {
        format!("{:.2} GiB", bytes as f64 / GIB as f64)
    } else {
        format!("{:.2} TiB", bytes as f64 / TIB as f64)
    }
}

/// Formats transfer speed cleanly.
#[must_use]
pub fn format_speed(bps: u64) -> String {
    format!("{}/s", format_bytes(bps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_all_eight_nav_sections() {
        assert_eq!(NavSection::all().len(), 8);
    }

    #[test]
    fn formats_progress_eta_and_bytes() {
        let card = TransferCardModel {
            transfer_id: TransferId::from_bytes([1; 16]),
            file_name: "movie.mp4".to_owned(),
            file_kind: FileKind::Video,
            total_bytes: 1000,
            transferred_bytes: 250,
            current_speed_bps: 250,
            average_speed_bps: 250,
            connection_kind: EndpointKind::WifiLan,
            state: TransferState::Running,
        };
        assert_eq!(card.progress_percent(), 25);
        assert_eq!(card.remaining_bytes(), 750);
        assert_eq!(card.eta_seconds(), Some(3));
        assert_eq!(format_bytes(1536), "1.5 KiB");
    }

    #[test]
    fn formats_batch_summary_and_progress_model() {
        assert_eq!(format_batch_summary(1, 512), "1 item • Total 512 B");
        assert_eq!(format_batch_summary(3, 2048), "3 items • Total 2.0 KiB");
        let batch = BatchProgressModel {
            total_items: 4,
            current_index: 1,
            current_relative_path: "Photos/img.jpg".to_owned(),
            total_bytes: 1000,
            transferred_bytes: 500,
            avg_speed_bps: 1024,
            state: TransferState::Running,
        };
        assert_eq!(batch.progress_percent(), 50);
        assert_eq!(
            batch.format_status_label("Sending"),
            "Sending 2/4 Photos/img.jpg • 1.0 KiB/s"
        );
    }
}
