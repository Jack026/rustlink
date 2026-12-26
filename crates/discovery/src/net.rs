//! Live local network interface enumeration, mDNS/DNS-SD (`_rustlink._udp.local.`), and
//! privacy-safe UDP broadcast/multicast beacon engine.

use crate::{DiscoveryBeacon, DiscoverySource};
use core::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use rustlink_core::{
    CapabilityFlags, DeviceId, DeviceKind, Endpoint, EndpointKind, ErrorCode, ProtocolVersion,
    RustLinkError, RustLinkResult, PROTOCOL_VERSION_CURRENT,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::UdpSocket;
use std::time::Duration;

/// Default RustLink QUIC/TCP listening port (below 49152 to avoid Hyper-V/WSL exclusions).
pub const DEFAULT_TRANSFER_PORT: u16 = 45317;

/// Dedicated UDP LAN discovery port (below 49152 to avoid Hyper-V/WSL exclusions).
pub const DEFAULT_DISCOVERY_PORT: u16 = 45318;

/// IPv4 multicast group used by RustLink LAN beacons.
pub const DISCOVERY_MULTICAST_V4: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 77);

/// mDNS service type registered on local LANs.
pub const MDNS_SERVICE_TYPE: &str = "_rustlink._udp.local.";

/// Returns `true` if `iface_name` or `ip` represents a virtual/VPN/APIPA adapter that phones on
/// the same Wi-Fi cannot reach.
#[must_use]
pub fn is_virtual_or_unroutable(iface_name: &str, ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_loopback() || v4.is_unspecified() || v4.is_link_local() {
                return true;
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() || v6.is_unicast_link_local() {
                return true;
            }
        }
    }
    let name = iface_name.to_ascii_lowercase();
    for bad in [
        "tun",
        "tap",
        "wg",
        "wireguard",
        "vethernet",
        "docker",
        "hyper-v",
        "vmware",
        "vmnet",
        "virtualbox",
        "vbox",
        "wsl",
        "teredo",
        "isatap",
        "zerotier",
        "tailscale",
        "hamachi",
        "npcap",
        "bluetooth",
    ] {
        if name.contains(bad) {
            return true;
        }
    }
    false
}

/// Priority rank for sorting local endpoints so real Wi-Fi / Hotspot / Ethernet appear FIRST.
#[must_use]
pub fn endpoint_rank(kind: EndpointKind, ip: IpAddr) -> u8 {
    let is_v4_private = matches!(ip, IpAddr::V4(v4) if v4.is_private());
    let base = match kind {
        EndpointKind::WifiLan => 0,
        EndpointKind::WindowsHotspot | EndpointKind::AndroidHotspot => 1,
        EndpointKind::Ethernet => 2,
        EndpointKind::UsbTethering => 3,
        EndpointKind::WifiDirect => 4,
        _ => 5,
    };
    if is_v4_private {
        base
    } else {
        base.saturating_add(10)
    }
}

/// Enumerates real local network addresses, filtering virtual/VMware/WSL/APIPA adapters and
/// sorting Wi-Fi, Hotspot, and Ethernet FIRST.
#[must_use]
pub fn detect_local_endpoints(listen_port: u16) -> Vec<Endpoint> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for iface in ifaces {
        let ip = iface.ip();
        if iface.is_loopback() || is_virtual_or_unroutable(&iface.name, ip) {
            continue;
        }
        let name = iface.name.to_ascii_lowercase();
        let kind = if name.contains("wi-fi direct") || name.contains("p2p") {
            EndpointKind::WifiDirect
        } else if name.contains("local area connection*") || name.contains("hotspot") {
            EndpointKind::WindowsHotspot
        } else if name.contains("usb") || name.contains("rndis") {
            EndpointKind::UsbTethering
        } else if name.contains("wi-fi") || name.contains("wifi") || name.contains("wlan") {
            EndpointKind::WifiLan
        } else if name.contains("eth") || name.contains("ethernet") {
            EndpointKind::Ethernet
        } else {
            // Treat unknown physical-looking private adapters after explicit Wi-Fi/Ethernet.
            EndpointKind::Ethernet
        };
        let ep = Endpoint {
            addr: SocketAddr::new(ip, listen_port),
            kind,
            supports_quic: true,
            supports_tcp_tls: true,
        };
        if !out.iter().any(|e: &Endpoint| e.addr == ep.addr) {
            out.push(ep);
        }
    }
    out.sort_by_key(|e| (endpoint_rank(e.kind, e.addr.ip()), e.addr.to_string()));
    out
}

/// Minimal JSON beacon transmitted over local UDP discovery (contains NO sensitive user data).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct WireBeacon {
    v_maj: u8,
    v_min: u8,
    id: String,
    alias: String,
    kind: u8,
    cap: u32,
    port: u16,
}

impl WireBeacon {
    fn from_local(
        device_id: DeviceId,
        alias: &str,
        kind: DeviceKind,
        capabilities: CapabilityFlags,
        listen_port: u16,
    ) -> Self {
        let kind_byte = match kind {
            DeviceKind::Windows => 1,
            DeviceKind::Android => 2,
            DeviceKind::Cli => 3,
            DeviceKind::Unknown => 0,
        };
        let short_alias: String = alias.chars().take(40).collect();
        Self {
            v_maj: PROTOCOL_VERSION_CURRENT.major,
            v_min: PROTOCOL_VERSION_CURRENT.minor,
            id: device_id.to_hex(),
            alias: short_alias,
            kind: kind_byte,
            cap: capabilities.0,
            port: listen_port,
        }
    }

    fn into_discovery_beacon(
        self,
        src_ip: IpAddr,
        source: DiscoverySource,
    ) -> Option<DiscoveryBeacon> {
        let version = ProtocolVersion {
            major: self.v_maj,
            minor: self.v_min,
        };
        if !version.is_compatible_with(PROTOCOL_VERSION_CURRENT) {
            return None;
        }
        let device_id = DeviceId::from_hex(&self.id).ok()?;
        let kind = match self.kind {
            1 => DeviceKind::Windows,
            2 => DeviceKind::Android,
            3 => DeviceKind::Cli,
            _ => DeviceKind::Unknown,
        };
        let capabilities = CapabilityFlags(self.cap);
        Some(DiscoveryBeacon {
            device_id,
            alias: self.alias.chars().take(40).collect(),
            kind,
            version,
            capabilities,
            endpoint: Endpoint {
                addr: SocketAddr::new(src_ip, self.port),
                kind: EndpointKind::WifiLan,
                supports_quic: capabilities.contains(CapabilityFlags::QUIC),
                supports_tcp_tls: capabilities.contains(CapabilityFlags::TCP_TLS),
            },
            source,
        })
    }
}

/// Sends a single minimal UDP multicast + broadcast announcement packet on the local LAN.
pub fn send_udp_beacon(
    device_id: DeviceId,
    alias: &str,
    kind: DeviceKind,
    capabilities: CapabilityFlags,
    listen_port: u16,
    discovery_port: u16,
) -> RustLinkResult<()> {
    let sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))?;
    sock.set_broadcast(true)?;
    let msg = WireBeacon::from_local(device_id, alias, kind, capabilities, listen_port);
    let payload = serde_json::to_vec(&msg)
        .map_err(|e| RustLinkError::new(ErrorCode::InvalidConfig, e.to_string()))?;
    let _ = sock.send_to(
        &payload,
        SocketAddrV4::new(DISCOVERY_MULTICAST_V4, discovery_port),
    );
    let _ = sock.send_to(
        &payload,
        SocketAddrV4::new(Ipv4Addr::BROADCAST, discovery_port),
    );
    Ok(())
}

/// Parses a raw UDP beacon payload (returns `None` for invalid packets, incompatible versions,
/// or beacons sent by `local_device_id`).
#[must_use]
pub fn parse_udp_beacon(
    data: &[u8],
    src_ip: IpAddr,
    local_device_id: DeviceId,
) -> Option<DiscoveryBeacon> {
    let wire = serde_json::from_slice::<WireBeacon>(data).ok()?;
    let beacon = wire.into_discovery_beacon(src_ip, DiscoverySource::UdpBroadcast)?;
    (beacon.device_id != local_device_id).then_some(beacon)
}

/// Listens on UDP `discovery_port` for up to `timeout` and collects valid peer beacons.
pub fn listen_udp_beacons(
    local_device_id: DeviceId,
    discovery_port: u16,
    timeout: Duration,
) -> RustLinkResult<Vec<DiscoveryBeacon>> {
    let sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, discovery_port))?;
    let _ = sock.join_multicast_v4(&DISCOVERY_MULTICAST_V4, &Ipv4Addr::UNSPECIFIED);
    sock.set_read_timeout(Some(Duration::from_millis(150)))?;

    let deadline = std::time::Instant::now()
        .checked_add(timeout)
        .unwrap_or_else(std::time::Instant::now);
    let mut found = Vec::new();
    let mut buf = [0u8; 1024];

    while std::time::Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((len, addr)) => {
                if let Some(beacon) = parse_udp_beacon(&buf[..len], addr.ip(), local_device_id) {
                    found.push(beacon);
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break,
        }
    }
    Ok(found)
}

/// Live mDNS/DNS-SD advertiser and browser backed by `mdns-sd`.
pub struct MdnsService {
    daemon: mdns_sd::ServiceDaemon,
    fullname: String,
}

impl MdnsService {
    /// Starts advertising `_rustlink._udp.local.` on the LAN.
    pub fn advertise(
        device_id: DeviceId,
        alias: &str,
        kind: DeviceKind,
        capabilities: CapabilityFlags,
        listen_port: u16,
    ) -> RustLinkResult<Self> {
        let daemon = mdns_sd::ServiceDaemon::new().map_err(|e| {
            RustLinkError::new(ErrorCode::MdnsUnavailable, format!("mDNS init failed: {e}"))
        })?;
        let instance = format!("rustlink-{}", device_id.short_hex());
        let host = format!("{instance}.local.");
        let mut props = HashMap::new();
        props.insert("v".to_owned(), "1.0".to_owned());
        props.insert("id".to_owned(), device_id.to_hex());
        props.insert("alias".to_owned(), alias.chars().take(40).collect());
        props.insert(
            "kind".to_owned(),
            match kind {
                DeviceKind::Windows => "windows",
                DeviceKind::Android => "android",
                DeviceKind::Cli => "cli",
                DeviceKind::Unknown => "unknown",
            }
            .to_owned(),
        );
        props.insert("cap".to_owned(), capabilities.0.to_string());

        let svc =
            mdns_sd::ServiceInfo::new(MDNS_SERVICE_TYPE, &instance, &host, "", listen_port, props)
                .map_err(|e| {
                    RustLinkError::new(ErrorCode::MdnsUnavailable, format!("mDNS info error: {e}"))
                })?
                .enable_addr_auto();

        let fullname = svc.get_fullname().to_owned();
        daemon.register(svc).map_err(|e| {
            RustLinkError::new(
                ErrorCode::MdnsUnavailable,
                format!("mDNS register error: {e}"),
            )
        })?;
        Ok(Self { daemon, fullname })
    }

    /// Performs a bounded mDNS browse collecting nearby peers (excluding `local_device_id`).
    pub fn browse_once(
        &self,
        local_device_id: DeviceId,
        timeout: Duration,
    ) -> RustLinkResult<Vec<DiscoveryBeacon>> {
        let rx = self.daemon.browse(MDNS_SERVICE_TYPE).map_err(|e| {
            RustLinkError::new(
                ErrorCode::MdnsUnavailable,
                format!("mDNS browse error: {e}"),
            )
        })?;
        let deadline = std::time::Instant::now()
            .checked_add(timeout)
            .unwrap_or_else(std::time::Instant::now);
        let mut found = Vec::new();
        while std::time::Instant::now() < deadline {
            let wait = deadline
                .saturating_duration_since(std::time::Instant::now())
                .min(Duration::from_millis(120));
            if let Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) = rx.recv_timeout(wait) {
                let id_str = info.get_property_val_str("id").unwrap_or("");
                let Ok(device_id) = DeviceId::from_hex(id_str) else {
                    continue;
                };
                if device_id == local_device_id {
                    continue;
                }
                let alias = info
                    .get_property_val_str("alias")
                    .unwrap_or("RustLink Peer")
                    .to_owned();
                let kind = match info.get_property_val_str("kind").unwrap_or("") {
                    "windows" => DeviceKind::Windows,
                    "android" => DeviceKind::Android,
                    "cli" => DeviceKind::Cli,
                    _ => DeviceKind::Unknown,
                };
                let cap = info
                    .get_property_val_str("cap")
                    .and_then(|s| s.parse::<u32>().ok())
                    .map(CapabilityFlags)
                    .unwrap_or_default();
                let port = info.get_port();
                for addr in info.get_addresses() {
                    let ip = addr.to_ip_addr();
                    found.push(DiscoveryBeacon {
                        device_id,
                        alias: alias.clone(),
                        kind,
                        version: PROTOCOL_VERSION_CURRENT,
                        capabilities: cap,
                        endpoint: Endpoint {
                            addr: SocketAddr::new(ip, port),
                            kind: EndpointKind::WifiLan,
                            supports_quic: cap.contains(CapabilityFlags::QUIC),
                            supports_tcp_tls: cap.contains(CapabilityFlags::TCP_TLS),
                        },
                        source: DiscoverySource::Mdns,
                    });
                }
            }
        }
        Ok(found)
    }

    /// Gracefully unregisters the mDNS record.
    pub fn shutdown(self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_vmware_wsl_apipa_and_ranks_wifi_first() {
        assert!(is_virtual_or_unroutable(
            "VMware Network Adapter VMnet1",
            IpAddr::V4(Ipv4Addr::new(192, 168, 176, 1))
        ));
        assert!(is_virtual_or_unroutable(
            "vEthernet (WSL (Hyper-V firewall))",
            IpAddr::V4(Ipv4Addr::new(172, 30, 192, 1))
        ));
        assert!(is_virtual_or_unroutable(
            "Wi-Fi",
            IpAddr::V4(Ipv4Addr::new(169, 254, 12, 5))
        ));
        assert!(!is_virtual_or_unroutable(
            "Wi-Fi",
            IpAddr::V4(Ipv4Addr::new(192, 168, 31, 182))
        ));
        assert!(
            endpoint_rank(
                EndpointKind::WifiLan,
                IpAddr::V4(Ipv4Addr::new(192, 168, 31, 182))
            ) < endpoint_rank(
                EndpointKind::Ethernet,
                IpAddr::V4(Ipv4Addr::new(10, 10, 4, 130))
            )
        );
    }
}
