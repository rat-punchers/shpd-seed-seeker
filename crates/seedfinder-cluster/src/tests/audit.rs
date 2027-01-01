use super::{INVITE, RESUME, connect, listen, receive, send, session, wait_for};
use crate::{command, join, shutdown, status, wire::Event};
use serde_json::{Value, json};
use tungstenite::{
    Message,
    protocol::{CloseFrame, frame::coding::CloseCode},
};

fn valid_peer(id: &str) -> Value {
    json!({
        "id": id,
        "kind": "native",
        "name": "Desk",
        "capacity": 1,
        "workers": 1,
        "enabled": true,
        "online": true
    })
}

#[test]
fn malformed_helper_commands_return_helper_error_schema() {
    let _session = session();
    for payload in [
        r#"{"type":"join"}"#,
        r#"{"type":"join","link":123,"name":"Desk","capacity":1}"#,
        r#"{"type":"join","link":"http://127.0.0.1/join#join=x","name":"Desk","capacity":"bad"}"#,
    ] {
        let response: Value = serde_json::from_slice(&command(payload.as_bytes())).unwrap();
        assert_eq!(response["state"], "error", "{payload}");
        assert_eq!(response["error"], "Invalid cluster request.", "{payload}");
        assert!(response.get("workers").is_some(), "expected helper schema");
        assert!(response.get("capacity").is_some(), "expected helper schema");
        assert!(
            response.get("peers").is_none(),
            "must not return controller schema"
        );
    }

    // Valid controller commands still route to controller schema.
    let ctrl: Value = serde_json::from_slice(&command(br#"{"type":"controller"}"#)).unwrap();
    assert_eq!(ctrl["state"], "idle");
    assert!(ctrl.get("peers").is_some());
}

#[test]
fn switching_roles_clears_stale_errors_from_previous_role() {
    let _session = session();
    // 1. Helper enters error state, then user switches to controller -> helper state clears to idle.
    let (listener, link) = listen();
    assert_eq!(join(&link, "Desk", 1).state, "connecting");
    let mut ws = connect(&listener);
    let _ = receive(&mut ws);
    // Reject helper permanently with binary frame.
    ws.send(Message::Binary(vec![0xff].into())).unwrap();
    wait_for("error");

    let (ctrl_listener, ctrl_origin) = listen();
    let host_link = format!("{ctrl_origin}/#host={INVITE}");
    let opened: Value = serde_json::from_slice(&command(
        json!({"type":"control","link":host_link})
            .to_string()
            .as_bytes(),
    ))
    .unwrap();
    assert_eq!(opened["state"], "connecting");
    assert_eq!(status().state, "idle");
    let mut ctrl_ws = connect(&ctrl_listener);
    let _ = receive(&mut ctrl_ws);

    // 2. Controller enters error state, then user switches to helper -> controller state clears to idle.
    ctrl_ws
        .close(Some(CloseFrame {
            code: CloseCode::from(4002),
            reason: "displaced".into(),
        }))
        .unwrap();
    let start = std::time::Instant::now();
    loop {
        let view: Value = serde_json::from_slice(&command(br#"{"type":"controller"}"#)).unwrap();
        if view["state"] == "error" {
            break;
        }
        assert!(start.elapsed() < super::WAIT);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let (_h_listener, h_link) = listen();
    assert_eq!(join(&h_link, "Desk", 1).state, "connecting");
    let ctrl_view: Value = serde_json::from_slice(&command(br#"{"type":"controller"}"#)).unwrap();
    assert_eq!(ctrl_view["state"], "idle");
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn wire_stop_rejects_explicit_null_slot_but_accepts_omitted_or_integer_slot() {
    assert!(matches!(
        serde_json::from_str::<Event>(r#"{"type":"stop"}"#),
        Ok(Event::Stop { slot: None })
    ));
    assert!(matches!(
        serde_json::from_str::<Event>(r#"{"type":"stop","slot":0}"#),
        Ok(Event::Stop { slot: Some(0) })
    ));
    assert!(serde_json::from_str::<Event>(r#"{"type":"stop","slot":null}"#).is_err());
}

#[test]
fn helper_enforces_stop_and_peer_protocol_parity() {
    let _session = session();

    // Stop before paired -> permanent error.
    let (listener, link) = listen();
    assert_eq!(join(&link, "Desk", 1).state, "connecting");
    let mut ws = connect(&listener);
    let _ = receive(&mut ws);
    send(&mut ws, &json!({"type":"stop"}));
    wait_for("error");
    assert_eq!(shutdown().state, "idle");

    // Stop with slot >= capacity -> permanent error.
    let (listener, link) = listen();
    assert_eq!(join(&link, "Desk", 1).state, "connecting");
    let mut ws = connect(&listener);
    let _ = receive(&mut ws);
    send(
        &mut ws,
        &json!({"type":"paired","peer":valid_peer("p1"),"token":RESUME}),
    );
    wait_for("ready");
    send(&mut ws, &json!({"type":"stop","slot":1}));
    wait_for("error");
    assert_eq!(shutdown().state, "idle");

    // Paired with invalid peer fields (empty id / wrong kind / missing online) -> permanent error.
    for bad_peer in [
        json!({"id":"","kind":"native","name":"Desk","capacity":1,"workers":1,"enabled":true,"online":true}),
        json!({"id":"p1","kind":"browser","name":"Desk","capacity":1,"workers":1,"enabled":true,"online":true}),
        json!({"id":"p1","kind":"native","name":"Desk","capacity":1,"workers":1,"enabled":true}),
    ] {
        let (listener, link) = listen();
        assert_eq!(join(&link, "Desk", 1).state, "connecting");
        let mut ws = connect(&listener);
        let _ = receive(&mut ws);
        send(
            &mut ws,
            &json!({"type":"paired","peer":bad_peer,"token":RESUME}),
        );
        wait_for("error");
        assert_eq!(shutdown().state, "idle");
    }

    // Settings with mismatched peer.id -> permanent error.
    let (listener, link) = listen();
    assert_eq!(join(&link, "Desk", 1).state, "connecting");
    let mut ws = connect(&listener);
    let _ = receive(&mut ws);
    send(
        &mut ws,
        &json!({"type":"paired","peer":valid_peer("p1"),"token":RESUME}),
    );
    wait_for("ready");
    send(&mut ws, &json!({"type":"settings","peer":valid_peer("p2")}));
    wait_for("error");
    assert_eq!(shutdown().state, "idle");
    let _ = INVITE;
}

#[test]
fn community_pairing_pins_the_relay_capacity_for_settings_and_stops() {
    let _session = session();
    for invalid in ["settings", "stop"] {
        let (listener, link) = listen();
        assert_eq!(join(&link, "Desk", 128).state, "connecting");
        let mut ws = connect(&listener);
        assert_eq!(receive(&mut ws)["device"]["capacity"], 128);
        let mut peer = valid_peer("p1");
        peer["capacity"] = json!(64);
        peer["workers"] = json!(64);
        send(
            &mut ws,
            &json!({"type":"paired","peer":peer,"token":RESUME}),
        );
        wait_for("ready");
        let view = status();
        assert_eq!((view.capacity, view.workers), (64, 64));
        peer["enabled"] = json!(false);
        send(&mut ws, &json!({"type":"settings","peer":peer}));
        wait_for("disabled");
        if invalid == "settings" {
            peer["capacity"] = json!(128);
            send(&mut ws, &json!({"type":"settings","peer":peer}));
        } else {
            send(&mut ws, &json!({"type":"stop","slot":64}));
        }
        wait_for("error");
        assert_eq!(shutdown().state, "idle");
    }
}

#[test]
fn pool_retries_sanitized_error_and_forgets_queries_but_stops_on_mismatch() {
    use crate::pool::{PoolConfig, run_volunteer};
    use std::sync::{Arc, atomic::AtomicBool, mpsc};

    let (listener, origin) = listen();
    let (done, result) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let volunteer = std::thread::spawn(move || {
        let config = PoolConfig {
            origin,
            workers: 1,
            proof: None,
            schedule: crate::schedule::VolunteerSchedule::default(),
        };
        let mut errors = Vec::new();
        let outcome = run_volunteer(&config, &flag, |stats| {
            if let Some(error) = &stats.error {
                errors.push(error.clone());
            }
        });
        let _ = done.send((outcome, errors));
    });

    let mut ws = connect(&listener);
    assert_eq!(receive(&mut ws)["type"], "volunteer");
    let mut work = json!({
        "type":"work","jobId":"j","leaseId":1,"startSeed":0,"endSeedExclusive":1,
        "queryJson":r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#,
    });
    send(&mut ws, &work);
    assert_eq!(receive(&mut ws)["type"], "done");
    send(
        &mut ws,
        &json!({"type":"error","message":"\x1b[31mbusy\r\n\u{202e}"}),
    );
    let mut retry = connect(&listener);
    assert_eq!(receive(&mut retry)["type"], "volunteer");
    work.as_object_mut().unwrap().remove("queryJson");
    send(&mut retry, &work);
    assert_eq!(receive(&mut retry)["type"], "failed");
    retry
        .close(Some(CloseFrame {
            code: CloseCode::from(4004),
            reason: "mismatch".into(),
        }))
        .unwrap();
    let reported = result.recv_timeout(super::WAIT);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    volunteer.join().unwrap();
    let (outcome, errors) = reported.unwrap();
    assert!(outcome.unwrap_err().contains("mismatch"));
    assert_eq!(errors, ["busy"]);
}
