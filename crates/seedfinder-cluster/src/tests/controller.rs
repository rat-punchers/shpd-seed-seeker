use super::{INVITE, RESUME, SESSION, Socket, WAIT, connect, listen, receive, send};
use crate::{command, join, shutdown, start_search};
use serde_json::{Value, json};
use shpd_seedfinder_core::{
    json_query,
    query::SearchQuery,
    search::{SearchError, StreamingSearchState as State},
    seed::TOTAL_SEEDS,
};
use std::{
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

mod reconnect;

fn request(action: &Value) -> Value {
    let bytes = command(action.to_string().as_bytes());
    serde_json::from_slice(&bytes).unwrap()
}

fn wait_until(ready: impl Fn(&Value) -> bool) -> Value {
    let start = Instant::now();
    loop {
        let view = request(&json!({"type":"controller"}));
        if ready(&view) {
            return view;
        }
        assert!(start.elapsed() < WAIT, "controller stuck: {view}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn ring() -> SearchQuery {
    json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap()
}

fn claim() -> (TcpListener, Socket, String) {
    let (listener, link) = listen();
    let host = link.replace("/join#join=", "/#host=");
    let initial = request(&json!({"type":"control","link":host}));
    assert!(!initial.to_string().contains(INVITE));
    assert_eq!(
        initial["origin"],
        format!("http://{}", listener.local_addr().unwrap())
    );
    assert_eq!(join(&link, "Self", 1).state, "error");
    let mut ws = connect(&listener);
    let mut hello = receive(&mut ws);
    let generation = hello.as_object_mut().unwrap().remove("generation").unwrap();
    let generation = generation.as_str().unwrap();
    assert!(crate::wire::valid_token(generation));
    assert_ne!(generation, INVITE);
    assert_eq!(
        hello,
        json!({"type":"hello","role":"host","token":INVITE,"engine":crate::wire::engine(),"version":1})
    );
    (listener, ws, generation.to_owned())
}

fn open() -> (TcpListener, Socket) {
    let (listener, mut ws, _) = claim();
    send(&mut ws, &json!({"type":"roster","peers":[]}));
    wait_until(|v| v["state"] == "online");
    (listener, ws)
}

fn roster(ws: &mut Socket, online: bool) {
    send(
        ws,
        &json!({"type":"roster","peers":[{
            "id":"p","kind":"native","name":"Pocket","online":online,"enabled":true,
            "capacity":2,"workers":1
        }]}),
    );
    wait_until(|v| v["peers"][0]["online"] == online);
}

fn progress(ws: &mut Socket, job: &Value, from: u64, to: u64, matches: &Value) {
    send(
        ws,
        &json!({"type":"report","id":"p","report":{
            "type":"progress","job":job,"from":from,"to":to,"matches":matches
        }}),
    );
}

#[test]
fn controller_grants_only_one_role_and_routes_pairing_controls() {
    let _session = SESSION.lock().unwrap();
    let invalid =
        request(&json!({"type":"control","link":format!("http://1.1.1.1/#host={INVITE}")}));
    assert_eq!(invalid["state"], "error");
    assert!(!invalid.to_string().contains(INVITE));
    assert!(start_search(&ring(), 0, 512, 1).unwrap().is_none());
    let (listener, mut ws) = open();
    request(&json!({"type":"invite"}));
    assert_eq!(receive(&mut ws), json!({"type":"invite"}));
    send(
        &mut ws,
        &json!({"type":"invitation","invite":{"token":RESUME, "expiresAt":4_102_444_800_000_u64}}),
    );
    let view = wait_until(|v| !v["invite"].is_null());
    assert_eq!(
        view["invite"]["link"],
        format!(
            "http://{}/join#join={RESUME}",
            listener.local_addr().unwrap()
        )
    );
    let revoked = request(&json!({"type":"revoke"}));
    assert!(revoked["invite"].is_null());
    assert_eq!(receive(&mut ws), json!({"type":"revoke"}));
    roster(&mut ws, true);
    let mut configure =
        json!({"type":"configure","id":"p","name":"Phone","workers":3,"enabled":false});
    request(&configure);
    configure["workers"] = json!(2);
    request(&configure);
    assert_eq!(receive(&mut ws), configure);
    // No roster response between edits. A stale snapshot must not cause
    // the worker change to undo the previous disable or rename.
    let resize = json!({"type":"configure","id":"p","workers":1});
    request(&resize);
    assert_eq!(receive(&mut ws), resize);
    request(&json!({"type":"forget","id":"p"}));
    assert_eq!(receive(&mut ws), json!({"type":"forget","id":"p"}));
    assert_eq!(request(&json!({"type":"disconnect"}))["state"], "idle");
    assert!(start_search(&ring(), 0, 1, 1).unwrap().is_none());
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn local_and_remote_results_drain_together_and_reconnect_only_replays_the_tail() {
    let _session = SESSION.lock().unwrap();
    let (listener, mut ws) = open();
    roster(&mut ws, true);
    let search = start_search(&ring(), 0, 512, 1).unwrap().unwrap();
    let first = receive(&mut ws)["command"].clone();
    assert_eq!(
        first["range"],
        json!({"startSeed":256,"endSeedExclusive":512})
    );
    assert_eq!(first["slot"], 0);
    assert_eq!(
        json_query::decode(first["queryJson"].as_str().unwrap()).unwrap(),
        ring()
    );
    assert!(matches!(
        start_search(&ring(), 0, 1, 1),
        Err(SearchError::AlreadyJoined)
    ));
    wait_until(|v| v["localTested"] == 256);
    request(&json!({"type":"local","enabled":false}));
    progress(&mut ws, &first["job"], 256, 288, &json!([]));
    wait_until(|v| v["peers"][0]["tested"] == 32);
    drop(ws);
    wait_until(|v| v["state"] == "reconnecting" && v["waiting"] == true);
    let mut ws = connect(&listener);
    let retry = receive(&mut ws);
    assert_eq!(retry["role"], "host");
    assert_eq!(retry["resume"], true);
    assert_ne!(retry["token"], INVITE);
    roster(&mut ws, true);
    let retry = receive(&mut ws)["command"].clone();
    assert_ne!(retry["job"], first["job"]);
    assert_eq!(
        retry["range"],
        json!({"startSeed":288,"endSeedExclusive":512})
    );
    progress(&mut ws, &first["job"], 288, 512, &json!([]));
    progress(
        &mut ws,
        &retry["job"],
        288,
        512,
        &json!([{"code":"AAA-AAA-ATQ","value":510,"selectedTrinket":null}]),
    );
    request(&json!({"type":"local","enabled":true}));
    let view = wait_until(|v| v["searching"] == false);
    assert_eq!(view["tested"], 512);
    assert_eq!(view["peers"][0]["tested"], 256);
    assert_eq!(view["localTested"], 256);
    assert_eq!(view["localMatches"], 37);
    assert_eq!(search.state(), State::Running);
    assert!(search.is_finished());
    assert_eq!(search.tested(), 512);
    assert_eq!(search.resume_coverage().remaining, 0);
    let mut results = search.drain_recipes(1024);
    results.sort_by_key(|r| r.seed);
    assert_eq!(results.len(), 38);
    assert_eq!(results[37].seed.value(), 510);
    assert_eq!(search.state(), State::Completed);
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn invalid_progress_is_reassigned_and_stopping_freezes_the_confirmed_prefix() {
    let _session = SESSION.lock().unwrap();
    let (_listener, mut ws) = open();
    roster(&mut ws, true);
    request(&json!({"type":"local","enabled":false}));
    let search = start_search(&ring(), TOTAL_SEEDS - 10, 40, 1)
        .unwrap()
        .unwrap();
    let first = receive(&mut ws)["command"].clone();
    assert_eq!(first["range"]["endSeedExclusive"], TOTAL_SEEDS);
    progress(
        &mut ws,
        &first["job"],
        TOTAL_SEEDS - 10,
        TOTAL_SEEDS - 3,
        &json!([]),
    );
    progress(
        &mut ws,
        &first["job"],
        TOTAL_SEEDS - 2,
        TOTAL_SEEDS,
        &json!([]),
    );
    let view = wait_until(|v| v["waiting"] == true);
    assert_eq!(view["peers"][0]["error"], "Invalid progress");
    assert_eq!(view["tested"], 7);
    assert_eq!(receive(&mut ws)["command"]["type"], "stop");
    search.cancel();
    assert_eq!(search.resume_coverage().position, TOTAL_SEEDS - 3);
    assert_eq!(search.resume_coverage().remaining, 33);
    let next = start_search(&ring(), TOTAL_SEEDS - 3, 33, 1)
        .unwrap()
        .unwrap();
    let mut task = receive(&mut ws)["command"].clone();
    if task["type"] == "stop" {
        task = receive(&mut ws)["command"].clone();
    }
    assert_eq!(task["range"]["startSeed"], TOTAL_SEEDS - 3);
    assert_ne!(task["job"], first["job"]);
    request(&json!({"type":"disconnect"}));
    assert_eq!(search.state(), State::Cancelled);
    assert_eq!(next.state(), State::Cancelled);
    assert_eq!(next.resume_coverage().remaining, 33);
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn enabling_local_workers_completes_a_waiting_search_and_keeps_its_last_batch() {
    let _session = SESSION.lock().unwrap();
    let (_listener, _ws) = open();
    request(&json!({"type":"local","enabled":false}));
    let search = start_search(&ring(), 7, 1, 1).unwrap().unwrap();
    wait_until(|v| v["waiting"] == true);
    request(&json!({"type":"local","enabled":true}));
    let view = wait_until(|v| v["searching"] == false);
    assert_eq!(view["localTested"], 1);
    assert_eq!(view["localMatches"], 1);
    assert_eq!(view["tested"], 1);
    assert_eq!(view["matches"], 1);
    assert_eq!(search.state(), State::Running);
    assert_eq!(search.drain_recipes(1)[0].seed.value(), 7);
    assert_eq!(search.state(), State::Completed);
    assert_eq!(shutdown().state, "idle");
}

mod capped;
