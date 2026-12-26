//! Device discovery abstractions, identity-based deduplication, and beacon privacy controls.

#![forbid(unsafe_code)]

pub mod net;

pub use net::{
    detect_local_endpoints, listen_udp_beacons, parse_udp_beacon, send_udp_beacon, MdnsService,
    DEFAULT_DISCOVERY_PORT, DEFAULT_TRANSFER_PORT, DISCOVERY_MULTICAST_V4, MDNS_SERVICE_TYPE,
};

use rustlink_core::{CapabilityFlags, DeviceId, DeviceKind, Endpoint, ProtocolVersion};
use std::collections::BTreeMap;

/// Mechanism through which a peer was discovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiscoverySource {
    /// mDNS / DNS-SD multicast.
    Mdns,
    /// Local IPv4/IPv6 UDP broadcast.
    UdpBroadcast,
    /// Bluetooth Low Energy advertisement.
    BluetoothLe,
    /// Bluetooth Classic inquiry.
    BluetoothClassic,
    /// QR code scan.
    QrCode,
    /// Manual IP address and port entry.
    Manual,
    /// Cached recently connected / trusted peer list.
    TrustedCache,
}

/// Minimal privacy-safe discovery announcement (contains no sensitive user data).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryBeacon {
    /// Persistent cryptographic device identity.
    pub device_id: DeviceId,
    /// Optional non-sensitive display alias (truncated by UI).
    pub alias: String,
    /// Platform kind.
    pub kind: DeviceKind,
    /// Wire protocol version.
    pub version: ProtocolVersion,
    /// Advertised capability flags.
    pub capabilities: CapabilityFlags,
    /// Local endpoint discovered.
    pub endpoint: Endpoint,
    /// Discovery mechanism.
    pub source: DiscoverySource,
}

/// Deduplicated view of a discovered peer across multiple adapters and mechanisms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredDevice {
    /// Persistent cryptographic identity (deduplication key).
    pub device_id: DeviceId,
    /// Display alias.
    pub alias: String,
    /// Platform kind.
    pub kind: DeviceKind,
    /// Wire protocol version.
    pub version: ProtocolVersion,
    /// Union of advertised capabilities.
    pub capabilities: CapabilityFlags,
    /// Known endpoints across LAN / hotspot / USB / BLE.
    pub endpoints: Vec<Endpoint>,
    /// Mechanisms that observed this peer.
    pub sources: Vec<DiscoverySource>,
    /// Whether this device is already in the local trust store.
    pub is_trusted: bool,
    /// Last observation timestamp in milliseconds.
    pub last_seen_ms: u64,
}

/// Abstract discovery backend (mDNS, UDP broadcast, BLE, etc.).
pub trait DiscoveryProvider: Send + Sync {
    /// Human-readable backend name.
    fn name(&self) -> &'static str;
    /// Begins advertising local minimal metadata.
    fn start_advertising(&self) -> rustlink_core::RustLinkResult<()>;
    /// Stops advertising.
    fn stop_advertising(&self) -> rustlink_core::RustLinkResult<()>;
    /// Returns currently observed beacons.
    fn poll_beacons(&self) -> Vec<DiscoveryBeacon>;
}

/// Identity-keyed discovery table preventing duplicate entries across multi-adapter LANs.
#[derive(Debug, Clone)]
pub struct DiscoveryRegistry {
    ttl_ms: u64,
    devices: BTreeMap<DeviceId, DiscoveredDevice>,
}

impl DiscoveryRegistry {
    /// Creates a registry expiring unseen devices after `ttl_ms`.
    #[must_use]
    pub const fn new(ttl_ms: u64) -> Self {
        Self {
            ttl_ms,
            devices: BTreeMap::new(),
        }
    }

    /// Merges a beacon by `DeviceId`, updating endpoints, capabilities, and `last_seen_ms`.
    pub fn upsert(&mut self, beacon: DiscoveryBeacon, now_ms: u64, is_trusted: bool) {
        if let Some(existing) = self.devices.get_mut(&beacon.device_id) {
            existing.alias = beacon.alias;
            existing.version = beacon.version;
            existing.capabilities =
                CapabilityFlags(existing.capabilities.0 | beacon.capabilities.0);
            existing.is_trusted = existing.is_trusted || is_trusted;
            existing.last_seen_ms = existing.last_seen_ms.max(now_ms);
            if !existing.endpoints.contains(&beacon.endpoint) {
                existing.endpoints.push(beacon.endpoint);
            }
            if !existing.sources.contains(&beacon.source) {
                existing.sources.push(beacon.source);
            }
        } else {
            self.devices.insert(
                beacon.device_id,
                DiscoveredDevice {
                    device_id: beacon.device_id,
                    alias: beacon.alias,
                    kind: beacon.kind,
                    version: beacon.version,
                    capabilities: beacon.capabilities,
                    endpoints: vec![beacon.endpoint],
                    sources: vec![beacon.source],
                    is_trusted,
                    last_seen_ms: now_ms,
                },
            );
        }
    }

    /// Removes stale entries older than `ttl_ms`.
    pub fn prune_expired(&mut self, now_ms: u64) -> usize {
        let before = self.devices.len();
        let ttl = self.ttl_ms;
        self.devices
            .retain(|_, d| now_ms.saturating_sub(d.last_seen_ms) <= ttl);
        before.saturating_sub(self.devices.len())
    }

    /// Returns all currently active deduplicated devices.
    #[must_use]
    pub fn devices(&self) -> Vec<&DiscoveredDevice> {
        self.devices.values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::net::{IpAddr, Ipv4Addr, SocketAddr};
    use rustlink_core::{EndpointKind, PROTOCOL_VERSION_CURRENT};

    #[test]
    fn deduplicates_same_device_across_mdns_and_udp() {
        let mut reg = DiscoveryRegistry::new(10_000);
        let id = DeviceId::from_bytes([1u8; 32]);
        let b1 = DiscoveryBeacon {
            device_id: id,
            alias: "Phone".to_owned(),
            kind: DeviceKind::Android,
            version: PROTOCOL_VERSION_CURRENT,
            capabilities: CapabilityFlags(CapabilityFlags::QUIC),
            endpoint: Endpoint {
                addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)), 53317),
                kind: EndpointKind::WifiLan,
                supports_quic: true,
                supports_tcp_tls: true,
            },
            source: DiscoverySource::Mdns,
        };
        let mut b2 = b1.clone();
        b2.source = DiscoverySource::UdpBroadcast;
        b2.capabilities = CapabilityFlags(CapabilityFlags::TCP_TLS);
        b2.endpoint.addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 137, 20)), 53317);
        b2.endpoint.kind = EndpointKind::WindowsHotspot;

        reg.upsert(b1, 1000, false);
        reg.upsert(b2, 1500, true);

        let list = reg.devices();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].endpoints.len(), 2);
        assert_eq!(list[0].sources.len(), 2);
        assert!(list[0].is_trusted);
        assert!(list[0].capabilities.contains(CapabilityFlags::QUIC));
        assert!(list[0].capabilities.contains(CapabilityFlags::TCP_TLS));
    }

    #[test]
    fn prunes_expired_devices() {
        let mut reg = DiscoveryRegistry::new(5000);
        let id = DeviceId::from_bytes([2u8; 32]);
        reg.upsert(
            DiscoveryBeacon {
                device_id: id,
                alias: "PC".to_owned(),
                kind: DeviceKind::Windows,
                version: PROTOCOL_VERSION_CURRENT,
                capabilities: CapabilityFlags::default(),
                endpoint: Endpoint {
                    addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 53317),
                    kind: EndpointKind::ManualIp,
                    supports_quic: true,
                    supports_tcp_tls: true,
                },
                source: DiscoverySource::Manual,
            },
            1000,
            false,
        );
        assert_eq!(reg.prune_expired(4000), 0);
        assert_eq!(reg.prune_expired(7000), 1);
        assert!(reg.devices().is_empty());
    }
}
