//! LAN UDP broadcast and Tailnet peer discovery for open Seed Seeker clusters.

mod tailnet;

use tailnet::discover_tailnet;
#[cfg(test)]
pub(crate) use tailnet::{parse_tailscale_peers, probe_http_host};

use crate::hub::{DEFAULT_PORT, DISCOVERY_PORT, is_private_ipv4};
use crate::wire;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) const PROTOCOL_VERSION: u64 = 1;
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(2);
const UDP_POLL: Duration = Duration::from_millis(100);
const LAN_DISCOVER_WINDOW: Duration = Duration::from_millis(350);
const LAN_SECOND_PROBE_AT: Duration = Duration::from_millis(120);
const MAX_PACKET_BYTES: usize = 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredHost {
    pub name: String,
    pub origin: String,
    pub source: String,
    pub peers: usize,
    pub compatible: bool,
}

pub(crate) struct HubInfo {
    pub name: String,
    pub engine: String,
    pub port: u16,
    online: AtomicBool,
    peers: AtomicUsize,
}

impl HubInfo {
    pub fn new(name: String, engine: String, port: u16) -> Self {
        Self {
            name,
            engine,
            port,
            online: AtomicBool::new(false),
            peers: AtomicUsize::new(0),
        }
    }

    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::Release);
    }

    pub fn set_peers(&self, peers: usize) {
        self.peers.store(peers, Ordering::Release);
    }

    pub fn is_online(&self) -> bool {
        self.online.load(Ordering::Acquire)
    }

    pub fn info_json(&self) -> String {
        json!({
            "version": PROTOCOL_VERSION,
            "name": self.name,
            "engine": self.engine,
            "port": self.port,
            "peers": self.peers.load(Ordering::Acquire),
            "online": self.is_online(),
        })
        .to_string()
    }

    pub fn announce_json(&self) -> String {
        json!({
            "type": "announce",
            "version": PROTOCOL_VERSION,
            "name": self.name,
            "engine": self.engine,
            "port": self.port,
            "peers": self.peers.load(Ordering::Acquire),
        })
        .to_string()
    }
}

pub(crate) fn spawn_responder(
    info: Arc<HubInfo>,
    bind_ip: Ipv4Addr,
    udp_port: u16,
    stop: Arc<AtomicBool>,
) -> Option<JoinHandle<()>> {
    let socket = UdpSocket::bind(SocketAddrV4::new(bind_ip, udp_port)).ok()?;
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(UDP_POLL));
    let broadcast = !bind_ip.is_loopback();
    thread::Builder::new()
        .name("seed-discover-beacon".into())
        .spawn(move || responder_loop(&socket, &info, udp_port, broadcast, &stop))
        .ok()
}

fn responder_loop(
    socket: &UdpSocket,
    info: &HubInfo,
    udp_port: u16,
    broadcast: bool,
    stop: &AtomicBool,
) {
    let mut buf = [0_u8; MAX_PACKET_BYTES];
    let mut last_broadcast = Instant::now().checked_sub(ANNOUNCE_INTERVAL);
    while !stop.load(Ordering::Acquire) {
        if broadcast
            && info.is_online()
            && last_broadcast.is_none_or(|t| t.elapsed() >= ANNOUNCE_INTERVAL)
        {
            let payload = info.announce_json();
            let _ = socket.send_to(
                payload.as_bytes(),
                SocketAddrV4::new(Ipv4Addr::BROADCAST, udp_port),
            );
            last_broadcast = Some(Instant::now());
        }
        match socket.recv_from(&mut buf) {
            Ok((len, SocketAddr::V4(src))) if is_private_ipv4(*src.ip()) => {
                if info.is_online() && is_discover_probe(&buf[..len]) {
                    let _ = socket.send_to(info.announce_json().as_bytes(), src);
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }
    }
}

fn is_discover_probe(bytes: &[u8]) -> bool {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    val.get("type").and_then(serde_json::Value::as_str) == Some("discover")
        && val.get("version").and_then(serde_json::Value::as_u64) == Some(PROTOCOL_VERSION)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WireHostInfo {
    version: u64,
    name: String,
    engine: String,
    #[serde(default)]
    native_engine: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    peers: usize,
    #[serde(default = "default_true")]
    online: bool,
}

fn default_true() -> bool {
    true
}

pub(super) fn parse_discovered(
    ip: Ipv4Addr,
    fallback_port: u16,
    source: &str,
    info: &WireHostInfo,
) -> Option<DiscoveredHost> {
    let port = info.port.unwrap_or(fallback_port);
    if info.version != PROTOCOL_VERSION
        || !info.online
        || port == 0
        || !wire::valid_name(&info.name)
    {
        return None;
    }
    let origin = if port == 80 {
        format!("http://{ip}")
    } else {
        format!("http://{ip}:{port}")
    };
    let expected = wire::engine();
    let compatible =
        info.engine == expected || info.native_engine.as_deref() == Some(expected.as_str());
    Some(DiscoveredHost {
        name: info.name.trim().to_owned(),
        origin,
        source: source.to_owned(),
        peers: info.peers,
        compatible,
    })
}

/// Discover open Seed Seeker controllers on LAN (UDP broadcast) and Tailnet.
#[must_use]
pub fn discover() -> Vec<DiscoveredHost> {
    let (lan, tailnet) = thread::scope(|scope| {
        let lan = scope.spawn(|| discover_lan(DISCOVERY_PORT, LAN_DISCOVER_WINDOW));
        let tailnet = scope.spawn(|| discover_tailnet(DEFAULT_PORT));
        (
            lan.join().unwrap_or_default(),
            tailnet.join().unwrap_or_default(),
        )
    });
    let mut by_origin: HashMap<String, DiscoveredHost> = HashMap::new();
    for host in tailnet.into_iter().chain(lan) {
        by_origin.insert(host.origin.clone(), host);
    }
    let mut list: Vec<DiscoveredHost> = by_origin.into_values().collect();
    list.sort_by(|a, b| {
        b.compatible
            .cmp(&a.compatible)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.origin.cmp(&b.origin))
    });
    list
}

pub(crate) fn discover_lan(udp_port: u16, window: Duration) -> Vec<DiscoveredHost> {
    let Ok(socket) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(40)));
    let probe = json!({"type": "discover", "version": PROTOCOL_VERSION}).to_string();
    let targets = [
        SocketAddrV4::new(Ipv4Addr::BROADCAST, udp_port),
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, udp_port),
    ];
    for target in targets {
        let _ = socket.send_to(probe.as_bytes(), target);
    }
    let started = Instant::now();
    let mut resent = false;
    let mut found: HashMap<String, DiscoveredHost> = HashMap::new();
    let mut buf = [0_u8; MAX_PACKET_BYTES];
    while started.elapsed() < window {
        if !resent && started.elapsed() >= LAN_SECOND_PROBE_AT {
            resent = true;
            for target in targets {
                let _ = socket.send_to(probe.as_bytes(), target);
            }
        }
        match socket.recv_from(&mut buf) {
            Ok((len, SocketAddr::V4(src))) if is_private_ipv4(*src.ip()) => {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&buf[..len])
                    && val.get("type").and_then(serde_json::Value::as_str) == Some("announce")
                    && let Ok(info) = serde_json::from_value::<WireHostInfo>(val)
                    && let Some(host) = parse_discovered(*src.ip(), DEFAULT_PORT, "lan", &info)
                {
                    found.insert(host.origin.clone(), host);
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }
    }
    found.into_values().collect()
}
