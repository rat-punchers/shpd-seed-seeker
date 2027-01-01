use crate::{command, join, leave, shutdown, status, wire::JoinTarget};
use serde_json::{Value, json};
use shpd_seedfinder_core::seed::DungeonSeed;
use std::{
    net::{TcpListener, TcpStream},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, accept};

const INVITE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const RESUME: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const WAIT: Duration = Duration::from_secs(8);
// Only the tests exercising the process-wide helper need to run serially.
static SESSION: Mutex<()> = Mutex::new(());

fn session() -> MutexGuard<'static, ()> {
    let guard = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = shutdown();
    guard
}

#[test]
fn validates_helper_addresses_and_accepts_plain_ip_or_origin() {
    for (address, expected) in [
        ("10.0.0.8", "ws://10.0.0.8:46003/cluster/socket"),
        ("10.0.0.8:46003", "ws://10.0.0.8:46003/cluster/socket"),
        (
            "http://10.0.0.8:46003",
            "ws://10.0.0.8:46003/cluster/socket",
        ),
        (
            "http://10.0.0.8:46003/join",
            "ws://10.0.0.8:46003/cluster/socket",
        ),
        ("http://100.99.1.9", "ws://100.99.1.9/cluster/socket"),
        ("https://host.test", "wss://host.test/cluster/socket"),
        ("https://host.test/join", "wss://host.test/cluster/socket"),
    ] {
        let target = JoinTarget::new(address, "Phone", 1).unwrap();
        assert_eq!(target.url.as_str(), expected);
        assert!(JoinTarget::new(address, "", 1).is_err());
        assert!(JoinTarget::new(address, "Phone", 0).is_err());
        // Accepting up to MAX_WORKERS even when above transient available_parallelism()
        // prevents Android cpuset transitions (/top-app -> /foreground) from rejecting full-core joins.
        assert_eq!(
            JoinTarget::new(address, "Phone", crate::wire::MAX_WORKERS)
                .unwrap()
                .capacity,
            crate::wire::MAX_WORKERS
        );
        assert!(JoinTarget::new(address, "Phone", crate::wire::MAX_WORKERS + 1).is_err());
    }
    for address in [
        "8.8.8.8",
        "http://8.8.8.8",
        "https://user:pass@host.test",
        "http://127.0.0.1/join?x=y",
        "http://127.0.0.1/#host=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "http://127.0.0.1/other",
        "file:///join",
    ] {
        assert!(JoinTarget::new(address, "Phone", 1).is_err(), "{address}");
    }
}

type Socket = WebSocket<TcpStream>;

fn listen() -> (TcpListener, String) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    (listener, origin)
}

fn accept_stream(listener: &TcpListener) -> TcpStream {
    let start = Instant::now();
    let tcp = loop {
        if let Ok((stream, _)) = listener.accept() {
            break stream;
        }
        assert!(start.elapsed() < WAIT, "helper did not connect");
        thread::sleep(Duration::from_millis(10));
    };
    tcp.set_nonblocking(false).unwrap();
    tcp.set_read_timeout(Some(WAIT)).unwrap();
    tcp
}

fn connect(listener: &TcpListener) -> Socket {
    accept(accept_stream(listener)).unwrap()
}

fn receive(ws: &mut Socket) -> Value {
    let text = ws.read().unwrap().into_text().unwrap();
    serde_json::from_str(&text).unwrap()
}

fn send(ws: &mut Socket, message: &Value) {
    ws.send(Message::text(message.to_string())).unwrap();
}

fn wait_for(state: &str) {
    let start = Instant::now();
    while status().state != state {
        assert!(start.elapsed() < WAIT, "unexpected state: {:?}", status());
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn joins_scans_resumes_without_replay_and_honors_local_capacity() {
    let _session = session();
    let (listener, origin) = listen();
    let request = json!({"type":"join","address":origin,"name":"Native","capacity":1});
    let result = String::from_utf8(command(request.to_string().as_bytes())).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&result).unwrap()["state"],
        "connecting"
    );
    let mut ws = connect(&listener);
    let hello = receive(&mut ws);
    assert_eq!(hello["role"], "join");
    assert!(hello.get("token").is_none());
    assert_eq!(hello["device"]["kind"], "native");
    assert_eq!(hello["version"], 1);
    let peer = json!({
        "id":"p1","kind":"native","name":"Native","capacity":1,"workers":1,
        "enabled":true,"online":true
    });
    let paired = json!({"type":"paired","peer":peer,"token":RESUME});
    send(&mut ws, &paired);
    wait_for("ready");
    assert_eq!(join(&origin, "Second", 1).name, "Native");
    ws.send(Message::text("ping")).unwrap();
    assert_eq!(ws.read().unwrap().into_text().unwrap(), "pong");
    let mut task = json!({
        "type":"scan","slot":0,"job":-1,
        "range":{"startSeed":256,"endSeedExclusive":512},
        "queryJson":r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#,
    });
    send(&mut ws, &task);
    let mut cursor = 256;
    let mut matches = Vec::new();
    while cursor < 512 {
        let report = receive(&mut ws);
        assert_eq!(report["job"], -1);
        assert_eq!(report["from"], cursor);
        cursor = report["to"].as_u64().unwrap();
        matches.extend_from_slice(report["matches"].as_array().unwrap());
    }
    assert_eq!(cursor, 512);
    assert_eq!(matches.len(), 35);
    assert_eq!(
        matches.last(),
        Some(&json!({"code":"AAA-AAA-ATQ","value":510,"selectedTrinket":null}))
    );
    drop(ws);
    let mut ws = connect(&listener);
    let resume = receive(&mut ws);
    assert_eq!(resume["role"], "resume");
    assert_eq!(resume["token"], RESUME);
    assert!(resume.get("device").is_none());
    send(&mut ws, &paired);
    wait_for("ready");
    assert_eq!(status().tested, 256);
    assert_eq!(status().matches, 35);
    task["job"] = json!(-2);
    task["queryJson"] = json!("not valid JSON");
    send(&mut ws, &task);
    assert_eq!(receive(&mut ws), json!({"type":"failed","job":-2}));
    let mut settings = json!({"type":"settings","peer":peer});
    settings["peer"]["enabled"] = json!(false);
    send(&mut ws, &settings);
    wait_for("disabled");
    settings["peer"]["capacity"] = json!(2);
    settings["peer"]["workers"] = json!(2);
    send(&mut ws, &settings);
    wait_for("error");
    assert!(
        !String::from_utf8(command(br#"{"type":"status"}"#))
            .unwrap()
            .contains(RESUME)
    );
    assert_eq!(leave().state, "idle");

    assert_eq!(join(&origin, "Desk", 1).state, "connecting");
    let mut ws = connect(&listener);
    assert_eq!(receive(&mut ws)["role"], "join");
    send(&mut ws, &paired);
    wait_for("ready");
    let _ = command(br#"{"type":"leave"}"#);
    assert_eq!(status().state, "idle");
    assert_eq!(shutdown().state, "idle");
    assert_eq!(receive(&mut ws), json!({"type":"leave"}));
    assert_eq!(status().state, "idle");
}

#[test]
fn shutdown_bounds_the_wait_for_a_previous_leave_during_handshake() {
    let _session = session();
    let (listener, link) = listen();
    assert_eq!(join(&link, "Desk", 1).state, "connecting");
    // Withhold the upgrade response so the connection thread cannot finish
    // until its four-second socket timeout or until we release the stream.
    let stream = accept_stream(&listener);
    assert_eq!(leave().state, "idle");
    let start = Instant::now();
    assert_eq!(shutdown().state, "idle");
    let elapsed = start.elapsed();
    drop(stream);
    assert!(elapsed >= Duration::from_millis(200), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn reports_a_required_automatic_trinket_and_leaves_on_shutdown() {
    let _session = session();
    let (listener, link) = listen();
    assert_eq!(join(&link, "Desk", 1).state, "connecting");
    let mut ws = connect(&listener);
    assert_eq!(receive(&mut ws)["role"], "join");
    let peer = json!({
        "id":"p1","kind":"native","name":"Desk","capacity":1,"workers":1,
        "enabled":true,"online":true
    });
    send(
        &mut ws,
        &json!({"type":"paired","peer":peer,"token":RESUME}),
    );
    let seed = DungeonSeed::from_code("SRU-YSU-QHS").unwrap().value();
    let query = json!({
        "auto_apply_trinket":true, "max_depth":19,
        "requirements":[{"kind":"weapon","effect":"Grim"}]
    });
    let task = json!({
        "type":"scan","slot":0,"job":-1,
        "range":{"startSeed":seed,"endSeedExclusive":seed+1},
        "queryJson":query.to_string()
    });
    send(&mut ws, &task);
    assert_eq!(
        receive(&mut ws),
        json!({
            "type":"progress","job":-1,"from":seed,"to":seed+1,
            "matches":[{"code":"SRU-YSU-QHS","value":seed,"selectedTrinket":"parchment_scrap"}]
        })
    );
    let result = command(br#"{"type":"shutdown"}"#);
    assert_eq!(
        serde_json::from_slice::<Value>(&result).unwrap()["state"],
        "idle"
    );
    assert_eq!(receive(&mut ws), json!({"type":"leave"}));
    assert_eq!(status().state, "idle");
}

mod audit;
mod controller;
mod discovery;
mod guild;
mod hub;
mod screener;
