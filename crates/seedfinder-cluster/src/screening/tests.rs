use super::{QueryGpu, Screening};
use crate::{
    pacing::min_elapsed,
    pool_scan::{MAX_PACKET_MATCHES, PacketOutcome, PacketRunner, execute_packet},
    scan::{LOCAL_FLUSH_INTERVAL, Pool},
    wire::{Range, Task},
};
use serde_json::{Value, json};
use shpd_seedfinder_core::{json_query, search::Screener};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

mod mock;
use mock::{Fault, Mock};

/// Two trinkets among the first offers: few survivors, and matches among them.
const QUERY: &str = r#"{"max_depth":2,"requirements":[{"item":"rat_skull","kind":"trinket"},{"item":"parchment_scrap","kind":"trinket"}]}"#;
/// Matches most seeds, and the GPU cannot rule out any of them.
const DENSE: &str = r#"{"max_depth":1,"requirements":[{"kind":"weapon"}]}"#;
const WINDOW: u32 = 256;
const WAIT: Duration = Duration::from_secs(20);

fn eventually(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "{what}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn lease(job: i64, start_seed: u64, end_seed_exclusive: u64) -> Task {
    Task {
        slot: 0,
        job,
        range: Range {
            start_seed,
            end_seed_exclusive,
        },
        query_json: QUERY.to_owned(),
    }
}

/// Runs one lease and returns its contiguous reports and their matches.
fn finish(pool: &Pool, start: u64, end: u64) -> (Vec<Value>, Vec<Value>) {
    let (began, mut cursor) = (Instant::now(), start);
    let (mut reports, mut matches) = (Vec::new(), Vec::new());
    while cursor < end {
        assert!(began.elapsed() < WAIT, "lease never finished");
        let Some(update) = pool.next() else {
            thread::sleep(Duration::from_millis(1));
            continue;
        };
        let report: Value = serde_json::from_str(&update.message).unwrap();
        assert_eq!(
            (&report["type"], &report["from"]),
            (&json!("progress"), &json!(cursor))
        );
        cursor = report["to"].as_u64().unwrap();
        matches.extend(report["matches"].as_array().unwrap().iter().cloned());
        reports.push(report);
    }
    (reports, matches)
}

fn on_cpu(start: u64, end: u64) -> Vec<Value> {
    let mut pool = Pool::new(1);
    pool.start(lease(-1, start, end)).unwrap();
    finish(&pool, start, end).1
}

fn packet(query: &str, from: u64, to: u64, screening: Option<&Screening>) -> (u64, Value) {
    let cancel = AtomicBool::new(false);
    let (end, found) = execute_packet(query, from, to, 3, screening, &cancel, WAIT).unwrap();
    (end, serde_json::to_value(found).unwrap())
}

fn ready(screening: &Screening, mock: &Mock) -> Arc<QueryGpu> {
    ready_for(QUERY, screening, mock)
}

fn ready_for(text: &str, screening: &Screening, mock: &Mock) -> Arc<QueryGpu> {
    let query = json_query::decode(text).unwrap();
    let gpu = screening.open(text, &query, 0).unwrap();
    eventually("the GPU never became ready", || {
        mock.ready_window_size().is_some()
    });
    gpu
}

#[test]
fn setup_outlives_short_leases_and_the_cpu_works_meanwhile() {
    let mock = Mock::new(Fault::None, false);
    let mut pool = Pool::for_helper(1, LOCAL_FLUSH_INTERVAL, mock.screening(1));
    for job in 1..=5_u64 {
        pool.start(lease(-i64::try_from(job).unwrap(), 64 * job, 64 * job + 64))
            .unwrap();
        finish(&pool, 64 * job, 64 * job + 64);
    }
    pool.start(lease(-6, 0, 1 << 20)).unwrap();
    pool.stop(Some(0));
    assert_eq!(mock.setups.load(Ordering::SeqCst), 1);
    assert_eq!(mock.aborted.load(Ordering::SeqCst), 0);
    assert_eq!(mock.batches.load(Ordering::SeqCst), 0);

    mock.open();
    eventually("the GPU never became ready", || {
        mock.ready_window_size().is_some()
    });
    pool.start(lease(-7, 1_000, 2_024)).unwrap();
    assert_eq!(finish(&pool, 1_000, 2_024).1, on_cpu(1_000, 2_024));
    assert!(mock.batches.load(Ordering::SeqCst) >= 2);
    drop(pool);

    // Only leaving the host ends a setup that is still waiting.
    let mock = Mock::new(Fault::None, false);
    let mut pool = Pool::for_helper(1, LOCAL_FLUSH_INTERVAL, mock.screening(1));
    pool.start(lease(-8, 0, 1)).unwrap();
    finish(&pool, 0, 1);
    eventually("setup never began", || {
        mock.setups.load(Ordering::SeqCst) > 0
    });
    drop(pool);
    eventually("setup outlived its pool", || {
        mock.aborted.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn screened_work_equals_cpu_work_even_when_the_gpu_fails_or_is_switched_off() {
    let (from, to) = (50_000, 51_024);
    let expected = on_cpu(from, to);
    assert!(!expected.is_empty());
    let (cpu_end, cpu_found) = packet(QUERY, from, to, None);
    assert_eq!((cpu_end, &cpu_found), (to, &json!(expected)));
    for fault in [Fault::None, Fault::Lost] {
        let mock = Mock::new(fault, true);
        let screening = mock.screening(3);
        ready(&screening, &mock);
        assert_eq!(
            packet(QUERY, from, to, Some(&screening)),
            (to, json!(expected))
        );
        assert!(mock.batches.load(Ordering::SeqCst) > 0);

        let mut pool = Pool::for_helper(1, Duration::ZERO, screening);
        pool.start(lease(-1, from, to)).unwrap();
        assert_eq!(finish(&pool, from, to).1, expected);

        mock.off.store(true, Ordering::SeqCst);
        let before = mock.batches.load(Ordering::SeqCst);
        pool.start(lease(-2, from, to)).unwrap();
        assert_eq!(finish(&pool, from, to).1, expected);
        assert_eq!(mock.batches.load(Ordering::SeqCst), before);
    }
}

#[test]
fn a_screened_packet_stops_at_the_same_match_cap() {
    for fault in [Fault::None, Fault::Lost] {
        let mock = Mock::with_query(DENSE, fault, true);
        let screening = mock.screening(3);
        ready_for(DENSE, &screening, &mock);
        let (end, found) = packet(DENSE, 0, 1_024, Some(&screening));
        assert!(mock.batches.load(Ordering::SeqCst) > 0);
        let found = found.as_array().unwrap();
        assert_eq!(found.len(), MAX_PACKET_MATCHES);
        assert!(end < 1_024);
        // The report claims exactly the prefix that holds these matches.
        assert_eq!(packet(DENSE, 0, end, None), (end, json!(found)));
    }
}

#[test]
fn a_hung_dispatch_ends_with_its_lease_or_packet() {
    let mock = Mock::new(Fault::Hung, true);
    let screening = mock.screening(1);
    ready(&screening, &mock);
    let mut pool = Pool::for_helper(1, LOCAL_FLUSH_INTERVAL, screening);
    pool.start(lease(-1, 0, 65_536)).unwrap();
    eventually("nothing was dispatched", || {
        mock.batches.load(Ordering::SeqCst) == 1
    });
    // Too small for the GPU, so it finishes as soon as the slot is free.
    pool.start(lease(-2, 0, 8)).unwrap();
    finish(&pool, 0, 8);
    drop(pool);

    let mock = Mock::new(Fault::Hung, true);
    let screening = mock.screening(2);
    ready(&screening, &mock);
    let mut runner = PacketRunner::with_screening(2, screening).unwrap();
    runner
        .start("job".into(), 1, 0, 65_536, QUERY.into())
        .unwrap();
    eventually("nothing was dispatched", || {
        mock.batches.load(Ordering::SeqCst) == 1
    });
    let stopped = Instant::now();
    drop(runner);
    assert!(stopped.elapsed() < Duration::from_secs(5));
}

#[test]
fn empty_reports_wait_for_the_host_limit_and_matches_do_not() {
    // No seed below depth 16 has a +4 ring, so the whole range is done at once.
    let impossible = r#"{"max_depth":16,"requirements":[{"kind":"ring","upgrade":4}]}"#;
    let mock = Mock::new(Fault::None, true);
    let screening = mock.screening(1);
    ready(&screening, &mock);
    let mut pool = Pool::for_helper(1, LOCAL_FLUSH_INTERVAL, screening);
    let size = 1 << 20;
    let mut empty = lease(-1, 0, size);
    empty.query_json = impossible.into();
    let began = Instant::now();
    pool.start(empty).unwrap();
    assert_eq!(finish(&pool, 0, size).0.len(), 1);
    assert!(began.elapsed() >= min_elapsed(size));

    // A stop ends the wait, and the slot takes the next lease at once.
    let mut endless = lease(-2, 0, 1 << 40);
    endless.query_json = impossible.into();
    pool.start(endless).unwrap();
    thread::sleep(Duration::from_millis(20));
    pool.start(lease(-3, 0, 1)).unwrap();
    finish(&pool, 0, 1);

    let mut runner = PacketRunner::new(1).unwrap();
    let began = Instant::now();
    runner
        .start("job".into(), 1, 0, size, impossible.into())
        .unwrap();
    let outcome = loop {
        assert!(began.elapsed() < WAIT);
        if let Some(outcome) = runner.try_recv() {
            break outcome;
        }
        thread::sleep(Duration::from_millis(1));
    };
    assert!(began.elapsed() >= min_elapsed(size));
    let PacketOutcome::Done { to, elapsed_ms, .. } = outcome else {
        panic!("packet failed");
    };
    assert_eq!(to, size);
    assert!(u128::from(elapsed_ms) >= min_elapsed(size).as_millis());
}

#[test]
fn only_a_few_workers_queue_for_the_gpu() {
    let mock = Mock::new(Fault::None, true);
    let screening = mock.screening(8);
    let gpu = ready(&screening, &mock);
    assert_eq!(gpu.window(100_000), Some(WINDOW));
    assert_eq!(gpu.window(256), Some(256));
    assert_eq!(gpu.window(255), None);
    gpu.queued.store(super::MAX_QUEUED, Ordering::SeqCst);
    assert_eq!(gpu.window(100_000), None);
}
