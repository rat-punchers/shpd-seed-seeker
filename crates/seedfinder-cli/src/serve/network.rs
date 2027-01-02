//! Bind each detected address explicitly. A new interface appearing later
//! must not silently acquire access to the control center.
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use tokio::net::TcpListener;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Endpoint {
    pub label: &'static str,
    pub address: SocketAddr,
}

fn network(name: &str, ip: Ipv4Addr) -> Option<&'static str> {
    // 100.64/10 is also used for carrier NAT. Only advertise it on a tunnel.
    if matches!(ip.octets(), [100, 64..=127, _, _])
        && (name.starts_with("utun") || name.to_ascii_lowercase().starts_with("tailscale"))
    {
        return Some("Tailnet");
    }
    if !ip.is_private()
        || ["docker", "veth", "br-", "virbr", "vmnet", "vboxnet", "utun"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
    {
        return None;
    }
    Some("LAN")
}

fn targets(host: Option<IpAddr>) -> Vec<(&'static str, IpAddr)> {
    if let Some(ip) = host {
        return vec![(if ip.is_loopback() { "Local" } else { "Host" }, ip)];
    }
    let mut targets = vec![("Local", Ipv4Addr::LOCALHOST.into())];
    match if_addrs::get_if_addrs() {
        Ok(interfaces) => {
            for interface in interfaces {
                if interface.is_oper_up()
                    && let IpAddr::V4(ip) = interface.ip()
                    && let Some(label) = network(&interface.name, ip)
                    && !targets.iter().any(|(_, addr)| *addr == ip)
                {
                    targets.push((label, ip.into()));
                }
            }
        }
        Err(error) => {
            crate::terminal::warn(format_args!("Could not detect private interfaces: {error}"));
        }
    }
    targets.sort_by_key(|&(label, ip)| (label != "Local", label, ip));
    targets
}

pub(super) async fn bind(
    host: Option<IpAddr>,
    requested: Option<u16>,
) -> io::Result<(Vec<TcpListener>, Vec<Endpoint>)> {
    // Move to a free port only when someone can read the new links. SSH
    // tunnels (--local) and services rely on the documented port.
    let movable = host.is_none() && requested.is_none() && crate::picker::terminal();
    let mut port = requested.unwrap_or(46004);
    let mut listeners = Vec::new();
    let mut endpoints = Vec::new();
    for (label, ip) in targets(host) {
        let listener = match TcpListener::bind((ip, port)).await {
            Ok(listener) => listener,
            Err(error)
                if movable && listeners.is_empty() && error.kind() == io::ErrorKind::AddrInUse =>
            {
                crate::terminal::warn(format_args!(
                    "Port {port} is in use. Picking a free web port for this session."
                ));
                TcpListener::bind((ip, 0)).await?
            }
            Err(error) if host.is_none() && !ip.is_loopback() => {
                crate::terminal::warn(format_args!("Skipping {label} {ip}:{port}: {error}"));
                continue;
            }
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{ip}:{port}: {error}"),
                ));
            }
        };
        let address = listener.local_addr()?;
        // --port 0 picks one port for all control links.
        port = address.port();
        endpoints.push(Endpoint { label, address });
        listeners.push(listener);
    }
    Ok((listeners, endpoints))
}

// UDP connect asks the OS for the default route without sending a packet.
pub(super) fn display_address(mut address: std::net::SocketAddr) -> String {
    if address.ip().is_unspecified() {
        let route = if address.is_ipv4() {
            "192.0.2.1:80"
        } else {
            "[2001:db8::1]:80"
        };
        let local = std::net::UdpSocket::bind((address.ip(), 0)).and_then(|socket| {
            socket.connect(route)?;
            socket.local_addr()
        });
        let Ok(local) = local else {
            return format!("HOST-IP:{}", address.port());
        };
        address.set_ip(local.ip());
    }
    address.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_private_lans_and_tailscale_tunnels_only() {
        let ip = |s: &str| s.parse().unwrap();
        assert_eq!(network("en0", ip("192.168.1.5")), Some("LAN"));
        assert_eq!(network("wlan0", ip("10.0.0.2")), Some("LAN"));
        assert_eq!(network("eth0", ip("172.16.1.1")), Some("LAN"));
        for name in ["tailscale0", "utun7", "Tailscale"] {
            assert_eq!(network(name, ip("100.102.39.30")), Some("Tailnet"));
        }
        for name in ["docker0", "br-abc", "veth0", "virbr0", "utun1"] {
            assert_eq!(network(name, ip("172.18.0.1")), None);
        }
        for addr in [
            "100.64.1.1",
            "127.0.0.1",
            "0.0.0.0",
            "203.0.113.1",
            "169.254.1.1",
        ] {
            assert_eq!(network("eth0", ip(addr)), None);
        }
        assert_eq!(network("tailscale0", ip("100.128.1.1")), None);
    }
}
