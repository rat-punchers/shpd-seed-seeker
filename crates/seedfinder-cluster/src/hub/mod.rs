//! Embedded protocol-v1 WebSocket hub for zero-copy-paste native hosting.

mod accept;
mod handshake;
mod io;
mod server;
mod state;
mod validate;

pub(crate) use server::EmbeddedHub;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

pub const DEFAULT_PORT: u16 = 46003;

const BIND_ERROR: &str = "Choose a LAN, loopback or tailnet IPv4 address and a valid port.";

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

pub(crate) fn parse_bind_host(host: Option<&str>) -> Result<Ipv4Addr, &'static str> {
    let Some(raw) = host.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Ipv4Addr::LOCALHOST);
    };
    let ip: Ipv4Addr = raw.parse().map_err(|_| BIND_ERROR)?;
    if is_private_ipv4(ip) {
        Ok(ip)
    } else {
        Err(BIND_ERROR)
    }
}
