use super::{
    State, claim, open, progress, receive, request, ring, roster, send, session, shutdown,
    start_search, wait_until,
};
use serde_json::json;
use shpd_seedfinder_core::{json_query, search::SearchError, seed::DungeonSeed};
use std::{
    thread,
    time::{Duration, Instant},
};
use tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};

#[test]
fn dropped_controller_refuses_silent_local_fallback_until_error_is_observed() {
    let _session = session();
    let (_listener, mut ws, _generation) = claim();
    send(&mut ws, &json!({"type":"roster","peers":[]}));
    wait_until(|v| v["state"] == "online");

    ws.close(Some(CloseFrame {
        code: CloseCode::from(4002),
        reason: "displaced".into(),
    }))
    .unwrap();

    // Wait for controller thread to drop WITHOUT polling {"type":"controller"}.
    let start = Instant::now();
    loop {
        match start_search(&ring(), 0, 16, 1) {
            Err(SearchError::WorkerPanicked) => break,
            Ok(Some(search)) => {
                search.cancel();
                assert!(start.elapsed() < super::WAIT, "controller never dropped");
                thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => panic!("must not silently fall back to local before error is observed"),
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }

    // Still refuses fallback before {"type":"controller"} is polled.
    assert!(matches!(
        start_search(&ring(), 0, 16, 1),
        Err(SearchError::WorkerPanicked)
    ));

    // Once the frontend observes state == "error", a fresh local search is allowed.
    let view = request(&json!({"type":"controller"}));
    assert_eq!(view["state"], "error");
    assert!(start_search(&ring(), 0, 16, 1).unwrap().is_none());
    assert_eq!(shutdown().state, "idle");
}

fn next_scan(ws: &mut super::Socket) -> serde_json::Value {
    loop {
        let cmd = receive(ws)["command"].clone();
        if cmd["type"] == "scan" {
            return cmd;
        }
    }
}

#[test]
fn remote_reports_reject_false_positives_and_trinket_policy_violations() {
    let _session = session();
    let (_listener, mut ws) = open();
    roster(&mut ws, true);
    request(&json!({"type":"local","enabled":false}));

    // 1. False-positive seed (seed 0 has no ring on depth 1) is rejected.
    let search = start_search(&ring(), 0, 256, 1).unwrap().unwrap();
    let task = next_scan(&mut ws);
    progress(
        &mut ws,
        &task["job"],
        0,
        256,
        &json!([{"code":"AAA-AAA-AAA","value":0,"selectedTrinket":null}]),
    );
    let view = wait_until(|v| v["waiting"] == true);
    assert_eq!(view["peers"][0]["error"], "Invalid progress");
    assert_eq!(view["matches"], 0);
    search.cancel();

    // Finishing the run clears the peer error.
    let view = wait_until(|v| v["searching"] == false);
    assert!(view["peers"][0]["error"].is_null());

    // 2. Non-null selectedTrinket when query disables trinket selection is rejected.
    let seed_510 = DungeonSeed::new(510).unwrap();
    let offered_510 = [
        "mimic_tooth",
        "parchment_scrap",
        "rat_skull",
        "cracked_spyglass",
        "dimensional_sundial",
        "thirteen_leaf_clover",
        "trap_mechanism",
        "wondrous_resin",
        "eye_of_newt",
        "salt_cube",
        "vial_of_blood",
        "shard_of_oblivion",
        "chaotic_censer",
        "ferret_tuft",
    ]
    .into_iter()
    .find(|id| shpd_seedfinder_core::trinkets::parse_offered(seed_510, id).is_ok())
    .unwrap();
    let search = start_search(&ring(), 510, 1, 1).unwrap().unwrap();
    let task = next_scan(&mut ws);
    progress(
        &mut ws,
        &task["job"],
        510,
        511,
        &json!([{"code":"AAA-AAA-ATQ","value":510,"selectedTrinket":offered_510}]),
    );
    let view = wait_until(|v| v["waiting"] == true);
    assert_eq!(view["peers"][0]["error"], "Invalid progress");
    search.cancel();
    wait_until(|v| v["searching"] == false);

    // 3. Explicit select_trinket rejects null/wrong trinket and accepts the required offered trinket.
    let first_id = "mimic_tooth";
    let first_offer = shpd_seedfinder_core::trinkets::parse_offered(DungeonSeed::MIN, first_id)
        .expect("seed 0 offers mimic_tooth");
    let select_query = json_query::decode(
        &json!({
            "max_depth": 4,
            "requirements": [{"item": first_id, "select_trinket": true}]
        })
        .to_string(),
    )
    .unwrap();
    let search = start_search(&select_query, 0, 1, 1).unwrap().unwrap();
    let task = next_scan(&mut ws);
    // Reporting null when select_trinket requires first_id must fail.
    progress(
        &mut ws,
        &task["job"],
        0,
        1,
        &json!([{"code":"AAA-AAA-AAA","value":0,"selectedTrinket":null}]),
    );
    let view = wait_until(|v| v["waiting"] == true);
    assert_eq!(view["peers"][0]["error"], "Invalid progress");

    // Toggling enabled off then on clears the peer error via Event::Roster and retries.
    send(
        &mut ws,
        &json!({"type":"roster","peers":[{
            "id":"p","kind":"native","name":"Pocket","online":true,"enabled":false,
            "capacity":2,"workers":1
        }]}),
    );
    wait_until(|v| v["peers"][0]["enabled"] == false && v["peers"][0]["error"].is_null());
    roster(&mut ws, true);
    let retry = next_scan(&mut ws);
    progress(
        &mut ws,
        &retry["job"],
        0,
        1,
        &json!([{"code":"AAA-AAA-AAA","value":0,"selectedTrinket":first_id}]),
    );
    let view = wait_until(|v| v["searching"] == false);
    assert_eq!(view["matches"], 1);
    assert_eq!(search.drain_recipes(1)[0].trinket, Some(first_offer));
    assert_eq!(search.state(), State::Completed);
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn roster_reconnect_preserves_quarantine_during_search_and_clears_transient_failure() {
    let _session = session();
    let (_listener, mut ws) = open();
    roster(&mut ws, true);
    request(&json!({"type":"local","enabled":false}));

    // 1. A non-quarantined Scan failed error clears on disconnect & reconnect and resumes.
    let search = start_search(&ring(), 0, 16, 1).unwrap().unwrap();
    let task = receive(&mut ws)["command"].clone();
    send(
        &mut ws,
        &json!({"type":"report","id":"p","report":{"type":"failed","job":task["job"]}}),
    );
    let view = wait_until(|v| v["peers"][0]["error"] == "Scan failed");
    assert_eq!(view["waiting"], true);
    let _ = receive(&mut ws); // stop
    roster(&mut ws, false);
    roster(&mut ws, true);
    let retry = next_scan(&mut ws);
    assert_eq!(retry["type"], "scan");
    let view = wait_until(|v| v["peers"][0]["error"].is_null());
    assert!(view["peers"][0]["error"].is_null());

    // 2. An Invalid progress error quarantines the peer for the active search:
    // disconnect & reconnect MUST NOT clear the error or re-issue a lease.
    progress(&mut ws, &retry["job"], 1, 16, &json!([]));
    let view = wait_until(|v| v["peers"][0]["error"] == "Invalid progress");
    assert_eq!(view["waiting"], true);
    let _ = receive(&mut ws); // stop
    roster(&mut ws, false);
    wait_until(|v| v["peers"][0]["online"] == false);
    roster(&mut ws, true);
    let view = wait_until(|v| v["peers"][0]["online"] == true);
    assert_eq!(view["peers"][0]["error"], "Invalid progress");
    assert_eq!(view["waiting"], true);

    // Finishing the run clears the peer error while idle.
    search.cancel();
    let view = wait_until(|v| v["searching"] == false);
    assert!(view["peers"][0]["error"].is_null());
    assert_eq!(shutdown().state, "idle");
}
