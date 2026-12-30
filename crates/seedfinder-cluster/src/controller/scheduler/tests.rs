use super::{LOCAL, Run, Scan, State, TIMEOUT, View};
use crate::controller::view::Peer;
use serde_json::json;
use shpd_seedfinder_core::json_query;
use std::time::{Duration, Instant};

fn ring_run(workers: usize) -> std::sync::Arc<Run> {
    let query = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    Run::new_for_test(&query, 0, 1024, workers)
}

fn online_peer(id: &str) -> Peer {
    serde_json::from_value(json!({
        "id": id,
        "name": "Desk",
        "kind": "native",
        "enabled": true,
        "online": true,
        "capacity": 2,
        "workers": 2
    }))
    .unwrap()
}

#[test]
fn view_finish_clears_local_and_peer_errors_without_clobbering_fatal_controller_error() {
    let mut view = View {
        state: "online",
        error: Some("Scan failed"),
        peers: vec![online_peer("p1")],
        ..View::idle()
    };
    view.peers[0].stats.error = Some("Invalid progress");
    view.finish();
    assert_eq!(view.error, None);
    assert_eq!(view.peers[0].stats.error, None);

    view.state = "error";
    view.error = Some("This environment connected in another tab or app.");
    view.peers[0].stats.error = Some("No progress");
    view.finish();
    assert_eq!(
        view.error,
        Some("This environment connected in another tab or app.")
    );
    assert_eq!(view.peers[0].stats.error, None);
}

#[test]
fn reconcile_exits_early_without_queueing_remote_scans_when_local_pool_start_fails() {
    let run = ring_run(1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run));
    scan.pool.disconnect_slot_for_test(0);

    let mut view = View {
        state: "online",
        local: true,
        peers: vec![online_peer("p1")],
        ..View::idle()
    };
    let mut out = Vec::new();
    scan.refresh(&mut view, Instant::now(), &mut out);

    assert_eq!(run.state_for_test(), State::Failed);
    assert!(out.is_empty(), "expected no remote scans queued: {out:?}");
    assert_eq!(scan.ranges.active().count(), 0);
}

#[test]
fn local_worker_failure_fails_run_when_no_remote_peers_exist() {
    let run = ring_run(1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run));
    let now = Instant::now();
    let lease = scan.ranges.take(LOCAL, 0, 256, now).unwrap();

    let mut view = View {
        state: "online",
        local: true,
        ..View::idle()
    };
    let mut out = Vec::new();
    let failed = json!({"type":"failed","job":lease.job});
    scan.accept(&mut view, LOCAL, &failed, now, &mut out);

    assert_eq!(scan.local.error, Some("Scan failed"));
    assert_eq!(run.state_for_test(), State::Failed);
}

#[test]
fn local_worker_failure_keeps_running_when_healthy_remote_peer_can_take_over() {
    let run = ring_run(1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run));
    let now = Instant::now();
    let lease = scan.ranges.take(LOCAL, 0, 256, now).unwrap();

    let mut view = View {
        state: "online",
        local: true,
        peers: vec![online_peer("p1")],
        ..View::idle()
    };
    let mut out = Vec::new();
    let failed = json!({"type":"failed","job":lease.job});
    scan.accept(&mut view, LOCAL, &failed, now, &mut out);
    assert_eq!(scan.local.error, Some("Scan failed"));
    assert_eq!(run.state_for_test(), State::Running);

    scan.refresh(&mut view, now, &mut out);
    assert_eq!(run.state_for_test(), State::Running);
    assert!(!view.waiting);
    assert!(out.iter().any(|msg| msg["command"]["type"] == "scan"));
}

#[test]
fn local_worker_stall_fails_run_when_no_remote_peers_exist() {
    let run = ring_run(1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run));
    let start = Instant::now();
    let _lease = scan.ranges.take(LOCAL, 0, 256, start).unwrap();

    let mut view = View {
        state: "online",
        local: true,
        ..View::idle()
    };
    let mut out = Vec::new();
    scan.refresh(
        &mut view,
        start + TIMEOUT + Duration::from_secs(1),
        &mut out,
    );

    assert_eq!(scan.local.error, Some("No progress"));
    assert_eq!(run.state_for_test(), State::Failed);
}
