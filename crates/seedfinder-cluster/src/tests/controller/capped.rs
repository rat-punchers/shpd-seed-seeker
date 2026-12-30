//! Simulate bounded, deliberately out-of-order helper reports. No world sweep.
use super::{
    State, json, open, progress, receive, request, ring, send, session, shutdown, start_search,
    wait_until,
};
use serde_json::Value;
use shpd_seedfinder_core::{json_query, query::SearchQuery, seed::DungeonSeed};

fn every_seed_query() -> SearchQuery {
    json_query::decode(
        r#"{"max_depth":1,"requirements":[],"floor_requirements":[{"depth":1,"feeling":"none"}]}"#,
    )
    .unwrap()
}

fn every_seed(from: u64, to: u64) -> Value {
    Value::Array(
        (from..to)
            .map(|value| {
                let code = DungeonSeed::new(value).unwrap().to_code();
                json!({"value":value,"code":code,"selectedTrinket":null})
            })
            .collect(),
    )
}

#[test]
fn a_slow_first_slot_cannot_leave_a_capped_pass_at_the_same_resume_hint() {
    let _session = session();
    let (_listener, mut ws) = open();
    request(&json!({"type":"local","enabled":false}));
    send(
        &mut ws,
        &json!({"type":"roster","peers":[{
            "id":"p","kind":"native","name":"Desk","online":true,"enabled":true,
            "capacity":5,"workers":5
        }]}),
    );
    let search = start_search(&every_seed_query(), 0, 1280, 1)
        .unwrap()
        .unwrap();
    let jobs: Vec<_> = (0..5)
        .map(|_| receive(&mut ws)["command"]["job"].clone())
        .collect();
    for (i, job) in (1_u64..=4).zip(&jobs[1..]) {
        let from = 256 * i;
        progress(
            &mut ws,
            job,
            from,
            from + 256,
            &every_seed(from, from + 256),
        );
    }
    let stop = receive(&mut ws);
    assert_eq!(stop["command"], json!({"type":"stop","slot":4}));
    assert_eq!(search.tested(), 768);
    assert_eq!(search.resume_coverage().position, 0);
    assert!(!search.is_finished());

    // The first block comes in two messages. Its final match must still fit.
    progress(&mut ws, &jobs[0], 0, 8, &every_seed(0, 8));
    progress(&mut ws, &jobs[0], 8, 256, &every_seed(8, 256));
    let view = wait_until(|v| v["searching"] == false);
    assert_eq!(view["tested"], 1024);
    assert_eq!(view["matches"], 1024);
    assert_eq!(search.resume_coverage().position, 1024);
    assert_eq!(search.resume_coverage().remaining, 256);
    assert_eq!(search.drain_recipes(128).len(), 128);
    assert_eq!(search.state(), State::Running);
    search.cancel();
    assert_eq!(search.drain_recipes(1024).len(), 896);
    assert_eq!(search.state(), State::Cancelled);
    assert_eq!(shutdown().state, "idle");
}

#[test]
fn disconnect_preserves_queued_recipes_and_cancels_a_draining_run() {
    let _session = session();
    let (_listener, _ws) = open();
    let search = start_search(&ring(), 7, 1, 1).unwrap().unwrap();
    wait_until(|v| v["searching"] == false);
    assert_eq!(search.state(), State::Running);
    request(&json!({"type":"disconnect"}));
    assert_eq!(search.drain_recipes(1)[0].seed.value(), 7);
    assert_eq!(search.state(), State::Cancelled);
    assert_eq!(shutdown().state, "idle");
}
