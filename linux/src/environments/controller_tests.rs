// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use serde_json::json;

#[test]
fn controller_requests_use_the_native_contract() {
    for (request, wire) in [
        (
            Request::Control { link: "private" },
            json!({"type":"control","link":"private"}),
        ),
        (
            Request::Host {
                host: "192.168.1.20",
                port: 46003,
            },
            json!({"type":"host","host":"192.168.1.20","port":46003}),
        ),
        (Request::Controller, json!({"type":"controller"})),
        (Request::Invite, json!({"type":"invite"})),
        (Request::Revoke, json!({"type":"revoke"})),
        (
            Request::Local { enabled: false },
            json!({"type":"local","enabled":false}),
        ),
        (
            Request::Configure {
                id: "opaque",
                name: "Desk",
                workers: 2,
                enabled: false,
            },
            json!({"type":"configure","id":"opaque","name":"Desk","workers":2,"enabled":false}),
        ),
        (
            Request::Forget { id: "opaque" },
            json!({"type":"forget","id":"opaque"}),
        ),
        (Request::Disconnect, json!({"type":"disconnect"})),
    ] {
        assert_eq!(serde_json::to_value(request).unwrap(), wire);
    }
}

#[test]
fn only_terminal_states_allow_changing_roles() {
    for state in ["idle", "connecting", "online", "reconnecting", "error"] {
        let view: Snapshot = serde_json::from_value(json!({
            "state":state, "origin":null, "error":null, "local":true,
            "searching":true, "waiting":true, "tested":u64::MAX, "matches":3, "rate":0.0,
            "localTested":500, "localMatches":1, "localRate":0.0,
            "peers":[], "invite":null
        }))
        .unwrap();
        assert_eq!(view.state.active(), !matches!(state, "idle" | "error"));
        assert_eq!(view.tested, u64::MAX);
        if state == "online" {
            assert_eq!(view.status(), "Cluster waiting for workers");
        }
    }
}

#[test]
fn invalid_controller_link_never_starts_a_session() {
    let view = send(Request::Control { link: "invalid" }).unwrap();
    assert!(view.state == State::Error);
    assert!(view.error.is_some());
    assert!(send(Request::Controller).unwrap().state == State::Idle);
}

#[test]
fn invitations_are_unavailable_at_expiry() {
    let invite: Invite = serde_json::from_value(json!({
        "link":"one-use", "expiresAt":300_000
    }))
    .unwrap();
    assert_eq!(invite.remaining(0), Some(("one-use", 300)));
    assert_eq!(invite.remaining(299_999), Some(("one-use", 1)));
    assert_eq!(invite.remaining(300_000), None);
    assert_eq!(invite.remaining(u64::MAX), None);
}

#[test]
fn snapshot_hosting_defaults_false_and_formats_hosting_statuses() {
    let base = json!({
        "state":"online", "origin":"http://192.168.1.20:46003", "error":null, "local":true,
        "searching":false, "waiting":false, "tested":0, "matches":0, "rate":0.0,
        "localTested":0, "localMatches":0, "localRate":0.0, "peers":[], "invite":null
    });
    let omitted: Snapshot = serde_json::from_value(base.clone()).unwrap();
    assert!(!omitted.hosting);
    assert_eq!(omitted.status(), "Cluster connected for the next search");

    let mut hosted = base;
    hosted["hosting"] = json!(true);
    let mut view: Snapshot = serde_json::from_value(hosted).unwrap();
    assert!(view.hosting);
    assert_eq!(view.status(), "Hosting cluster");
    assert_eq!(view.banner_title(), "Hosting cluster · 0 helpers");
    view.peers = vec![
        Peer {
            id: "a".to_owned(),
            name: "Desk".to_owned(),
            kind: "native".to_owned(),
            enabled: false,
            online: true,
            capacity: 4,
            workers: 2,
            active: 0,
            tested: 0,
            matches: 0,
            rate: 0.0,
            error: None,
        },
        Peer {
            id: "b".to_owned(),
            name: "Phone".to_owned(),
            kind: "native".to_owned(),
            enabled: true,
            online: false,
            capacity: 4,
            workers: 2,
            active: 0,
            tested: 0,
            matches: 0,
            rate: 0.0,
            error: None,
        },
    ];
    assert_eq!(view.banner_title(), "Hosting cluster · 1 helper");
    view.peers[1].online = true;
    view.state = State::Connecting;
    assert_eq!(view.status(), "Starting host…");
    assert_eq!(view.banner_title(), "Starting host…");
    view.state = State::Online;
    view.searching = true;
    assert_eq!(view.status(), "Hosting · Distributed search");
    assert_eq!(
        view.banner_title(),
        "Hosting · Distributed search · 2 helpers"
    );
    view.waiting = true;
    assert_eq!(view.status(), "Hosting · Waiting for workers");
    assert_eq!(view.banner_title(), "Hosting · Waiting for workers");
}

#[test]
fn suggest_host_returns_private_ipv4_and_default_port() {
    let suggestion = suggest_host();
    let ip: std::net::Ipv4Addr = suggestion.host.parse().expect("valid IPv4 address");
    assert!(
        ip.is_loopback() || ip.is_private() || matches!(ip.octets(), [100, 64..=127, _, _]),
        "expected private IPv4, got {ip}"
    );
    assert_eq!(suggestion.port, DEFAULT_PORT);
}

#[test]
fn parse_port_accepts_strict_valid_ports_only() {
    assert_eq!(parse_port("1"), Some(1));
    assert_eq!(parse_port("46003"), Some(46003));
    assert_eq!(parse_port("65535"), Some(65535));
    for invalid in ["0", "65536", "+46003", "abc", ""] {
        assert_eq!(parse_port(invalid), None, "should reject {invalid:?}");
    }
}
