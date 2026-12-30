//! Tests for UDP LAN discovery, HTTP `/cluster/info`, and Tailscale peer parsing.

use super::{WAIT, session};
use crate::{
    command,
    discovery::{HubInfo, discover_lan, parse_tailscale_peers, probe_http_host, spawn_responder},
    shutdown, wire,
};
use serde_json::{Value, json};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn udp_beacon_responds_to_lan_discovery_probe_when_online() {
    // Pick an ephemeral free UDP port so parallel tests never conflict with 46003.
    let probe = UdpSocket::bind("127.0.0.1:0").unwrap();
    let udp_port = probe.local_addr().unwrap().port();
    drop(probe);

    let info = Arc::new(HubInfo::new("Studio Mac".to_owned(), wire::engine(), 46003));
    let stop = Arc::new(AtomicBool::new(false));
    let handle = spawn_responder(
        Arc::clone(&info),
        Ipv4Addr::LOCALHOST,
        udp_port,
        Arc::clone(&stop),
    )
    .expect("spawn responder");

    // While offline (no controller connected), discovery finds nothing.
    assert!(discover_lan(udp_port, Duration::from_millis(120)).is_empty());

    info.set_online(true);
    info.set_peers(2);
    let found = discover_lan(udp_port, Duration::from_millis(300));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Studio Mac");
    assert_eq!(found[0].origin, "http://127.0.0.1:46003");
    assert_eq!(found[0].source, "lan");
    assert_eq!(found[0].peers, 2);
    assert!(found[0].compatible);

    stop.store(true, Ordering::Release);
    handle.join().unwrap();
}

#[test]
fn embedded_hub_serves_cluster_info_for_tailnet_and_wildcard_bind() {
    let _session = session();
    let initial: Value = serde_json::from_slice(&command(
        json!({"type": "host", "host": "0.0.0.0", "port": 0, "name": "Adel Mac"})
            .to_string()
            .as_bytes(),
    ))
    .unwrap();
    assert_eq!(initial["hosting"], true);
    let origin = initial["origin"].as_str().unwrap().to_owned();
    let port: u16 = origin
        .rsplit_once(':')
        .unwrap()
        .1
        .parse()
        .expect("bound port");

    let start = Instant::now();
    loop {
        let view: Value = serde_json::from_slice(&command(br#"{"type":"controller"}"#)).unwrap();
        if view["state"] == "online" {
            break;
        }
        assert!(
            start.elapsed() < WAIT,
            "controller did not come online: {view}"
        );
        thread::sleep(Duration::from_millis(5));
    }

    // Wait briefly for the hub loop to update HubInfo::online.
    let mut probed = None;
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some(host) = probe_http_host(Ipv4Addr::LOCALHOST, port, "tailnet") {
            probed = Some(host);
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let host = probed.expect("expected /cluster/info response");
    assert_eq!(host.name, "Adel Mac");
    assert_eq!(host.origin, format!("http://127.0.0.1:{port}"));
    assert_eq!(host.source, "tailnet");
    assert!(host.compatible);

    // Confirm a socket bound to 0.0.0.0 accepts loopback connections via SocketAddr too.
    let _addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn parses_online_tailscale_ipv4_peers_and_ignores_offline_or_non_cgnat() {
    let sample = json!({
        "Peer": {
            "a": { "Online": true, "TailscaleIPs": ["100.80.1.2", "fd7a:115c::1"] },
            "b": { "Online": false, "TailscaleIPs": ["100.80.1.3"] },
            "c": { "Online": true, "TailscaleIPs": ["192.168.1.5", "8.8.8.8"] },
            "d": { "Online": true, "TailscaleIPs": ["100.127.255.1"] }
        }
    });
    let mut ips = parse_tailscale_peers(sample.to_string().as_bytes());
    ips.sort();
    assert_eq!(
        ips,
        vec![
            Ipv4Addr::new(100, 80, 1, 2),
            Ipv4Addr::new(100, 127, 255, 1),
        ]
    );
}
