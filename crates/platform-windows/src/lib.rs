//! Windows platform integration contracts and non-privileged firewall/network guidance.
//!
//! Native `windows-rs` bindings (DPAPI `CryptProtectData`, tray icon, `AddClipboardFormatListener`,
//! toast notifications, WinRT hotspot guidance, drag-and-drop) activate when the `windows` crate
//! is enabled once host disk space allows.

#[cfg(windows)]
pub mod native;

#[cfg(windows)]
pub use native::{
    default_app_data_dir, default_download_dir, pick_file_dialog, pick_files_dialog,
    pick_folder_dialog, DpapiKeyStore, WindowsClipboard,
};

/// Recommended narrowly-scoped Windows Firewall rule specification for local private LANs.
/// Never disables Windows Firewall or modifies public network profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallRuleSpec {
    /// Human-readable rule name.
    pub rule_name: &'static str,
    /// Protocol (`UDP` for QUIC/mDNS, `TCP` for TLS fallback).
    pub protocol: &'static str,
    /// Listening port.
    pub port: u16,
    /// Restricted to `private` local network profile only.
    pub profile: &'static str,
}

/// Returns the minimal firewall rule specs required on private local networks.
#[must_use]
pub fn recommended_firewall_rules(listen_port: u16) -> Vec<FirewallRuleSpec> {
    vec![
        FirewallRuleSpec {
            rule_name: "RustLink QUIC LAN (UDP)",
            protocol: "UDP",
            port: listen_port,
            profile: "private",
        },
        FirewallRuleSpec {
            rule_name: "RustLink TLS Fallback LAN (TCP)",
            protocol: "TCP",
            port: listen_port,
            profile: "private",
        },
        FirewallRuleSpec {
            rule_name: "RustLink mDNS Discovery (UDP)",
            protocol: "UDP",
            port: 5353,
            profile: "private",
        },
    ]
}

/// Windows system capability status surfaced to the Diagnostics screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsCapabilities {
    /// DPAPI secret storage available without administrator privileges.
    pub dpapi_available: bool,
    /// System tray integration available.
    pub tray_available: bool,
    /// Native clipboard format listener available.
    pub clipboard_listener_available: bool,
    /// Administrator rights required for normal operation (always `false`).
    pub requires_admin: bool,
}

impl WindowsCapabilities {
    /// Baseline contract metadata before native `windows-rs` bindings are linked.
    #[must_use]
    pub const fn baseline_contract() -> Self {
        Self {
            dpapi_available: cfg!(windows),
            tray_available: false,
            clipboard_listener_available: cfg!(windows),
            requires_admin: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firewall_rules_are_private_profile_only() {
        let rules = recommended_firewall_rules(53317);
        assert_eq!(rules.len(), 3);
        assert!(rules.iter().all(|r| r.profile == "private"));
        assert!(!WindowsCapabilities::baseline_contract().requires_admin);
    }
}
