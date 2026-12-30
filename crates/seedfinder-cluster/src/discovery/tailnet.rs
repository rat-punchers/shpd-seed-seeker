//! Tailnet peer enumeration and HTTP `/cluster/info` probing.

use super::{DiscoveredHost, parse_discovered};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::thread;
use std::time::Duration;

const HTTP_PROBE_TIMEOUT: Duration = Duration::from_millis(350);
const MAX_TAILNET_PROBES: usize = 32;
const MAX_HTTP_RESPONSE: usize = 2048;

pub(crate) fn probe_http_host(ip: Ipv4Addr, port: u16, source: &str) -> Option<DiscoveredHost> {
    let addr = SocketAddr::new(IpAddr::V4(ip), port);
    let mut stream = TcpStream::connect_timeout(&addr, HTTP_PROBE_TIMEOUT).ok()?;
    let _ = stream.set_read_timeout(Some(HTTP_PROBE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HTTP_PROBE_TIMEOUT));
    let host_hdr = if port == 80 {
        ip.to_string()
    } else {
        format!("{ip}:{port}")
    };
    let req =
        format!("GET /cluster/info HTTP/1.1\r\nHost: {host_hdr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream
        .take(MAX_HTTP_RESPONSE as u64)
        .read_to_end(&mut raw)
        .ok()?;
    let (head, body) = std::str::from_utf8(&raw).ok()?.split_once("\r\n\r\n")?;
    let status = head.lines().next()?;
    if !status.starts_with("HTTP/1.") || !status.contains(" 200") {
        return None;
    }
    let info = serde_json::from_str(body.trim()).ok()?;
    parse_discovered(ip, port, source, &info)
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn tailscale_peer_ips() -> Vec<Ipv4Addr> {
    use std::process::{Command, Stdio};
    let bins: &[&str] = if cfg!(target_os = "macos") {
        &[
            "tailscale",
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        ]
    } else {
        &["tailscale"]
    };
    for bin in bins {
        if let Ok(out) = Command::new(bin)
            .args(["status", "--json"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            && out.status.success()
        {
            return parse_tailscale_peers(&out.stdout);
        }
    }
    Vec::new()
}

#[cfg(any(target_os = "ios", target_os = "android"))]
fn tailscale_peer_ips() -> Vec<Ipv4Addr> {
    Vec::new()
}

pub(crate) fn parse_tailscale_peers(bytes: &[u8]) -> Vec<Ipv4Addr> {
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Vec::new();
    };
    let Some(peers) = root.get("Peer").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    peers
        .values()
        .filter(|p| p.get("Online").and_then(serde_json::Value::as_bool) == Some(true))
        .filter_map(|p| {
            p.get("TailscaleIPs")?
                .as_array()?
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter_map(|s| s.parse::<Ipv4Addr>().ok())
                .find(|ip| matches!(ip.octets(), [100, 64..=127, _, _]))
        })
        .take(MAX_TAILNET_PROBES)
        .collect()
}

pub(crate) fn discover_tailnet(tcp_port: u16) -> Vec<DiscoveredHost> {
    let ips = tailscale_peer_ips();
    if ips.is_empty() {
        return Vec::new();
    }
    thread::scope(|scope| {
        let handles: Vec<_> = ips
            .into_iter()
            .map(|ip| scope.spawn(move || probe_http_host(ip, tcp_port, "tailnet")))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    })
}
