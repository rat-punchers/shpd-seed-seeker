//! Unit, integration, and security tests for the embedded Rust WebSocket hub.

use super::{WAIT, session};
use crate::{
    Control, Snapshot, command, connection,
    hub::{DEFAULT_PORT, EmbeddedHub, is_private_ipv4, parse_bind_host},
    join, shutdown, start_search,
    wire::Invitation,
};
use serde_json::{Value, json};
use shpd_seedfinder_core::{
    auto_trinkets, feasibility::QueryPlan, json_query, main_world::CanonicalMainWorldGenerator,
    search::StreamingSearchState as State, seed::DungeonSeed,
};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    Error, Message, WebSocket, client::IntoClientRequest, connect as ws_connect, http::HeaderValue,
    stream::MaybeTlsStream,
};

fn request(action: &Value) -> Value {
    let bytes = command(action.to_string().as_bytes());
    serde_json::from_slice(&bytes).unwrap()
}

fn wait_controller(ready: impl Fn(&Value) -> bool) -> Value {
    let start = Instant::now();
    loop {
        let view = request(&json!({"type": "controller"}));
        if ready(&view) {
            return view;
        }
        assert!(start.elapsed() < WAIT, "controller stuck: {view}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn ws_url(origin: &str) -> String {
    format!("{}/cluster/socket", origin.replacen("http", "ws", 1))
}

fn read_close_code(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> u16 {
    let start = Instant::now();
    while start.elapsed() < WAIT {
        match ws.read() {
            Ok(Message::Close(Some(frame))) => return u16::from(frame.code),
            Ok(Message::Text(t)) if t == "ping" => {
                let _ = ws.send(Message::text("pong"));
            }
            Ok(_) => {}
            Err(err) => panic!("expected close frame, got {err:?}"),
        }
    }
    panic!("timed out waiting for close frame");
}

#[test]
fn private_ipv4_and_bind_host_validation() {
    assert_eq!(parse_bind_host(None), Ok(Ipv4Addr::LOCALHOST));
    assert_eq!(parse_bind_host(Some("")), Ok(Ipv4Addr::LOCALHOST));
    assert_eq!(parse_bind_host(Some("   ")), Ok(Ipv4Addr::LOCALHOST));

    for valid in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "172.31.255.254",
        "192.168.1.42",
        "100.64.0.1",
        "100.127.255.254",
    ] {
        let ip = parse_bind_host(Some(valid)).unwrap_or_else(|e| panic!("{valid}: {e}"));
        assert!(is_private_ipv4(ip));
    }
    for invalid in [
        "0.0.0.0",
        "8.8.8.8",
        "100.63.0.1",
        "100.128.0.1",
        "172.15.0.1",
        "172.32.0.1",
        "::1",
        "localhost",
        "example.com",
    ] {
        assert!(
            parse_bind_host(Some(invalid)).is_err(),
            "expected rejection for {invalid}"
        );
    }
}

#[test]
fn suggest_host_returns_valid_private_ipv4_and_default_port() {
    let response = request(&json!({"type": "suggestHost"}));
    let host = response["host"].as_str().unwrap();
    let ip: Ipv4Addr = host.parse().expect("valid IPv4 address");
    assert!(is_private_ipv4(ip));
    assert_eq!(response["port"], DEFAULT_PORT);
}

#[test]
fn native_hosting_pairs_helper_scans_exact_matches_and_frees_port_on_disconnect() {
    let _session = session();
    let initial = request(&json!({"type": "host", "host": "127.0.0.1", "port": 0}));
    assert_eq!(initial["hosting"], true);
    let origin = initial["origin"].as_str().unwrap().to_owned();
    assert!(origin.starts_with("http://127.0.0.1:"));
    assert!(!initial.to_string().contains("#host="));

    let online = wait_controller(|v| v["state"] == "online");
    assert_eq!(online["hosting"], true);
    assert!(!online.to_string().contains("#host="));

    // Process-wide single role still rejects joining while hosting.
    assert_eq!(
        join(
            &format!("{origin}/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            "Self",
            1
        )
        .state,
        "error"
    );

    request(&json!({"type": "invite"}));
    let with_invite = wait_controller(|v| !v["invite"].is_null());
    let invite_link = with_invite["invite"]["link"].as_str().unwrap().to_owned();

    // Run a real native helper against the embedded hub in a background thread.
    let helper_control = Arc::new(Control {
        stopped: AtomicBool::new(false),
        view: Mutex::new(Snapshot::idle()),
    });
    let helper_shared = Arc::clone(&helper_control);
    let invitation = Invitation::new(&invite_link, "LanHelper", 1).unwrap();
    let helper_thread = thread::spawn(move || connection::run(&helper_shared, invitation));

    wait_controller(|v| {
        v["peers"]
            .as_array()
            .is_some_and(|p| p.len() == 1 && p[0]["online"] == true)
    });
    request(&json!({"type": "local", "enabled": false}));

    let query = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let search = start_search(&query, 0, 512, 1).unwrap().unwrap();
    assert!(!search.local_enabled());

    let view = wait_controller(|v| v["searching"] == false);
    assert_eq!(view["tested"], 512);
    assert_eq!(view["localTested"], 0);
    assert_eq!(view["peers"][0]["tested"], 512);
    assert!(search.is_finished());

    let mut actual = search.drain_recipes(1024);
    actual.sort_by_key(|r| r.seed);
    assert_eq!(search.state(), State::Completed);

    let plan = QueryPlan::analyze(&query);
    let seeds: Vec<_> = (0..512).map(|v| DungeonSeed::new(v).unwrap()).collect();
    let expected: Vec<_> =
        auto_trinkets::search_batch(&CanonicalMainWorldGenerator, &query, &plan, &seeds)
            .into_iter()
            .flatten()
            .map(|m| m.recipe)
            .collect();
    assert_eq!(actual, expected);

    // Stop helper and disconnect controller; verify the hub frees its TCP port.
    helper_control.stopped.store(true, Ordering::Release);
    let _ = helper_thread.join();

    let addr: SocketAddr = origin.strip_prefix("http://").unwrap().parse().unwrap();
    let disconnected = request(&json!({"type": "disconnect"}));
    assert_eq!(disconnected["state"], "idle");
    assert_eq!(disconnected["hosting"], false);

    let rebound = TcpListener::bind(addr).expect("embedded hub port must be freed on disconnect");
    drop(rebound);
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn embedded_hub_enforces_origin_host_engine_single_use_invite_and_frame_limits() {
    let mut hub = EmbeddedHub::start(Some("127.0.0.1"), 0).unwrap();
    let origin = hub.origin().to_owned();
    let host_token = hub.host_link().split("#host=").nth(1).unwrap().to_owned();
    let socket_url = ws_url(&origin);
    let addr: SocketAddr = origin.strip_prefix("http://").unwrap().parse().unwrap();

    // 1. Wrong Host header -> HTTP 403.
    let mut raw = TcpStream::connect(addr).unwrap();
    raw.set_read_timeout(Some(WAIT)).unwrap();
    raw.write_all(
        b"GET /cluster/socket HTTP/1.1\r\nHost: evil.example:46003\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    )
    .unwrap();
    let mut resp = [0_u8; 64];
    let n = raw.read(&mut resp).unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).starts_with("HTTP/1.1 403"));

    // 2. Wrong Origin header -> HTTP 403.
    let mut bad_origin = socket_url.clone().into_client_request().unwrap();
    bad_origin
        .headers_mut()
        .insert("Origin", HeaderValue::from_static("http://127.0.0.1:9999"));
    let err = ws_connect(bad_origin).unwrap_err();
    assert!(matches!(err, Error::Http(r) if r.status().as_u16() == 403));

    // 3. Engine mismatch -> close 4004.
    let (mut bad_engine, _) = ws_connect(&socket_url).unwrap();
    bad_engine
        .send(Message::text(
            json!({
                "type": "hello", "version": 1, "engine": "native/0.0.0/wrong",
                "role": "host", "token": host_token,
                "generation": "11111111111111111111111111111111"
            })
            .to_string(),
        ))
        .unwrap();
    assert_eq!(read_close_code(&mut bad_engine), 4004);

    // 4. Authenticate host, issue invite, pair helper once, replay invite -> 4003.
    let (mut host, _) = ws_connect(&socket_url).unwrap();
    host.send(Message::text(
        json!({
            "type": "hello", "version": 1, "engine": crate::wire::engine(),
            "role": "host", "token": host_token,
            "generation": "22222222222222222222222222222222"
        })
        .to_string(),
    ))
    .unwrap();
    let roster: Value = serde_json::from_str(&host.read().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(roster["type"], "roster");

    host.send(Message::text(json!({"type": "invite"}).to_string()))
        .unwrap();
    let inv_msg: Value = serde_json::from_str(&host.read().unwrap().into_text().unwrap()).unwrap();
    let invite_token = inv_msg["invite"]["token"].as_str().unwrap().to_owned();

    let join_msg = json!({
        "type": "hello", "version": 1, "engine": crate::wire::engine(),
        "role": "join", "token": invite_token,
        "device": {"name": "Worker", "capacity": 1, "kind": "native"}
    })
    .to_string();
    let (mut helper, _) = ws_connect(&socket_url).unwrap();
    helper.send(Message::text(join_msg.clone())).unwrap();
    let paired: Value = serde_json::from_str(&helper.read().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(paired["type"], "paired");

    let (mut replay, _) = ws_connect(&socket_url).unwrap();
    replay.send(Message::text(join_msg)).unwrap();
    assert_eq!(read_close_code(&mut replay), 4003);

    // 5. Oversized (> 512 KiB) wrapped report closes helper with 4001.
    let mut matches = Vec::new();
    let mut approx = 56_usize;
    let mut value = 0_u64;
    // Keep the helper's raw frame just under 512 KiB so the wrapped host report
    // (`{"type":"report","id":"<uuid>","report":...}`) crosses 512 KiB.
    while approx + 70 < 512 * 1024 {
        let entry = json!({
            "code": "AAA-AAA-AAA",
            "value": value,
            "selectedTrinket": "parchment_scrap"
        });
        approx += entry.to_string().len() + 1;
        matches.push(entry);
        value += 1;
    }
    let big_report = json!({
        "type": "progress", "job": -1, "from": 0, "to": value + 1, "matches": matches
    })
    .to_string();
    assert!(big_report.len() <= 512 * 1024);
    assert!(big_report.len() + 70 > 512 * 1024);
    helper.send(Message::text(big_report)).unwrap();
    assert_eq!(read_close_code(&mut helper), 4001);

    hub.stop();
}

mod regressions;
