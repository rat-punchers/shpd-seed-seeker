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
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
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
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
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
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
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
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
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

#[test]
fn remote_peer_slot_count_and_lease_growth_are_clamped() {
    let query = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let run = Run::new_for_test(&query, 0, 10_000_000, 1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
    let greedy_peer: Peer = serde_json::from_value(json!({
        "id": "p-greedy",
        "name": "Greedy",
        "kind": "native",
        "enabled": true,
        "online": true,
        "capacity": 512,
        "workers": 512
    }))
    .unwrap();
    let mut view = View {
        state: "online",
        local: false,
        peers: vec![greedy_peer],
        ..View::idle()
    };
    let start = Instant::now();
    let mut out = Vec::new();
    scan.refresh(&mut view, start, &mut out);
    assert_eq!(
        scan.ranges.active().count(),
        crate::ranges::MAX_REMOTE_SLOTS
    );

    // Even if a remote peer claims to finish a 256-seed lease in 0ms,
    // its next lease size grows by at most MAX_REMOTE_GROWTH (4x) and never exceeds MAX_REMOTE_LEASE_SIZE.
    let lease = scan.ranges.active().next().unwrap().clone();
    let report = json!({
        "type": "progress",
        "job": lease.job,
        "from": lease.start,
        "to": lease.end,
        "matches": []
    });
    scan.accept(&mut view, "p-greedy", &report, start, &mut out);
    let next_size = scan.sizes[&("p-greedy".to_owned(), lease.slot)];
    assert_eq!(
        next_size,
        (lease.end - lease.start) * crate::ranges::MAX_REMOTE_GROWTH
    );
    assert!(next_size <= crate::ranges::MAX_REMOTE_LEASE_SIZE);
}

#[test]
fn slow_drip_remote_lease_hits_absolute_duration_cap_and_quarantines_across_reconnect() {
    let run = ring_run(1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
    let start = Instant::now();
    let lease = scan.ranges.take("p-slow", 0, 256, start).unwrap();
    let mut view = View {
        state: "online",
        local: false,
        peers: vec![online_peer("p-slow")],
        ..View::idle()
    };
    let mut out = Vec::new();
    // Drip 1 seed every 19s (below the 20s inactivity timeout) past MAX_LEASE_DURATION.
    let mut now = start;
    for cursor in (lease.start..).take(6) {
        now += Duration::from_secs(19);
        let report = json!({
            "type": "progress",
            "job": lease.job,
            "from": cursor,
            "to": cursor + 1,
            "matches": []
        });
        scan.accept(&mut view, "p-slow", &report, now, &mut out);
    }
    // At +121s total elapsed (even though last update was only 7s ago), hard cap fires.
    scan.refresh(
        &mut view,
        start + crate::ranges::MAX_LEASE_DURATION + Duration::from_secs(1),
        &mut out,
    );
    assert_eq!(view.peers[0].stats.error, Some("No progress"));
    assert_eq!(scan.ranges.active().count(), 0);

    // Disconnect + reconnect must NOT clear quarantine during the active search.
    view.peers[0].online = false;
    scan.refresh(&mut view, now + Duration::from_secs(8), &mut out);
    view.peers[0].online = true;
    view.peers[0].stats.error = None;
    out.clear();
    scan.refresh(&mut view, now + Duration::from_secs(9), &mut out);
    assert_eq!(view.peers[0].stats.error, Some("No progress"));
    assert!(
        out.is_empty(),
        "quarantined peer must not get work: {out:?}"
    );
}

#[test]
fn remote_velocity_cap_rejects_requeues_and_quarantines_peer() {
    let query = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let run = Run::new_for_test(&query, 0, 100_000, 1);
    let mut scan = Scan::new(std::sync::Arc::clone(&run), false);
    let start = Instant::now();
    let lease = scan.ranges.take("p-fast", 0, 8_192, start).unwrap();
    let mut view = View {
        state: "online",
        local: false,
        peers: vec![online_peer("p-fast")],
        ..View::idle()
    };
    let mut out = Vec::new();
    // Claiming 8,192 seeds with 0 matches in 1ms (8.19M seeds/s > 5M/s) is rejected.
    let bogus = json!({
        "type": "progress",
        "job": lease.job,
        "from": lease.start,
        "to": lease.end,
        "matches": []
    });
    scan.accept(
        &mut view,
        "p-fast",
        &bogus,
        start + Duration::from_millis(1),
        &mut out,
    );
    assert_eq!(view.peers[0].stats.error, Some("Invalid progress"));
    assert_eq!(view.tested, 0);
    assert_eq!(scan.ranges.prefix(), 0);
    assert_eq!(scan.ranges.active().count(), 0);
    // Reconnect still stays quarantined for the active search.
    view.peers[0].stats.error = None;
    out.clear();
    scan.refresh(&mut view, start + Duration::from_secs(1), &mut out);
    assert_eq!(view.peers[0].stats.error, Some("Invalid progress"));
    assert!(out.is_empty());
}
