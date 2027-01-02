//! Embedded protocol-v1 WebSocket hub with open LAN/Tailnet discovery.

mod accept;
mod handshake;
mod io;
mod server;
mod state;
mod upgrade;
mod validate;

pub(crate) use server::EmbeddedHub;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

pub const DEFAULT_PORT: u16 = 46003;
pub const DISCOVERY_PORT: u16 = 46003;

const BIND_ERROR: &str =
    "Choose a LAN, loopback or tailnet IPv4 address (or 0.0.0.0) and a valid port.";

pub(crate) fn is_private_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || matches!(ip.octets(), [100, 64..=127, _, _])
}

/// Suggest a reachable private IPv4 address using a non-packet UDP route probe,
/// falling back to loopback when no LAN or tailnet route is available.
#[must_use]
pub fn suggested_host() -> String {
    for target in ["192.0.2.1:80", "10.255.255.255:1", "100.100.100.100:1"] {
        if let Ok(socket) = UdpSocket::bind("0.0.0.0:0")
            && socket.connect(target).is_ok()
            && let Ok(SocketAddr::V4(addr)) = socket.local_addr()
        {
            let ip = *addr.ip();
            if is_private_ipv4(ip) && !ip.is_loopback() {
                return ip.to_string();
            }
        }
    }
    Ipv4Addr::LOCALHOST.to_string()
}

/// Short, protocol-safe name for this computer as a controller or helper.
#[must_use]
pub fn default_host_name() -> String {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(raw) = std::env::var(key) {
            let short = raw.trim().split('.').next().unwrap_or_default().trim();
            if crate::wire::valid_name(short) {
                return short.to_owned();
            }
        }
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    if let Ok(out) = std::process::Command::new("hostname").output()
        && out.status.success()
        && let Ok(raw) = String::from_utf8(out.stdout)
    {
        let short = raw.trim().split('.').next().unwrap_or_default().trim();
        if crate::wire::valid_name(short) {
            return short.to_owned();
        }
    }
    "Seed Seeker".to_owned()
}

/// Check the IPv4 address a hub may listen on. Blank means all interfaces.
///
/// # Errors
/// Returns a message when the address is public or not IPv4.
pub fn parse_bind_host(host: Option<&str>) -> Result<Ipv4Addr, &'static str> {
    let Some(raw) = host.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Ipv4Addr::UNSPECIFIED);
    };
    let ip: Ipv4Addr = raw.parse().map_err(|_| BIND_ERROR)?;
    if ip.is_unspecified() || is_private_ipv4(ip) {
        Ok(ip)
    } else {
        Err(BIND_ERROR)
    }
}
