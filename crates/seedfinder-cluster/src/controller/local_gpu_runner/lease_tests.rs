//! Leases driven through the local pool with screeners that need setup, are
//! slow, or hit the result cap.

use super::super::{local_gpu::LocalGpuPool, search::Run};
use crate::wire::{Range, Task};
use serde_json::Value;
use shpd_seedfinder_core::{
    auto_trinkets,
    feasibility::QueryPlan,
    json_query,
    main_world::CanonicalMainWorldGenerator,
    query::SearchQuery,
    results_export::MAX_RESULTS,
    search::{ScreenOutcome, Screener},
    seed::DungeonSeed,
};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(60);

/// Keeps every seed. Setup starts over when its stop flag interrupts it, and
/// each window takes `screening` unless it is stopped.
#[derive(Default)]
struct SlowScreener {
    setup: Duration,
    screening: Duration,
    window: u32,
    prepared: AtomicBool,
    screened: AtomicUsize,
    guard: Mutex<()>,
    changed: Condvar,
}

impl SlowScreener {
    /// Waits for `duration`. Returns `false` when stopped first.
    fn work(&self, duration: Duration, stop: &AtomicBool) -> bool {
        let guard = self.guard.lock().unwrap();
        let (_guard, wait) = self
            .changed
            .wait_timeout_while(guard, duration, |()| !stop.load(Ordering::Acquire))
            .unwrap();
        wait.timed_out()
    }
}

impl Screener for SlowScreener {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        if !self.prepared.load(Ordering::Acquire) {
            if !self.work(self.setup, stop) {
                return None;
            }
            self.prepared.store(true, Ordering::Release);
        }
        Some(self.window)
    }

    fn screen_window(&self, _start: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        self.screened.fetch_add(1, Ordering::Relaxed);
        if self.work(self.screening, stop) {
            ScreenOutcome::Screened((0..count).collect())
        } else {
            ScreenOutcome::Fallback
        }
    }

    fn wake(&self) {
        let _guard = self.guard.lock().unwrap();
        self.changed.notify_all();
    }
}

fn pool(json: &str, screener: SlowScreener) -> (LocalGpuPool, SearchQuery, Arc<SlowScreener>) {
    let query = json_query::decode(json).unwrap();
    let screener = Arc::new(screener);
    let run = Run::new_for_test(&query, 0, 1024, 4);
    let pool = LocalGpuPool::new(&run, Arc::clone(&screener) as _);
    (pool, query, screener)
}

fn start(pool: &mut LocalGpuPool, job: i64, start_seed: u64, end_seed_exclusive: u64) {
    pool.start(Task {
        query_json: String::new(),
        job,
        slot: 0,
        range: Range {
            start_seed,
            end_seed_exclusive,
        },
    })
    .unwrap();
}

fn next_report(pool: &LocalGpuPool) -> Value {
    let started = Instant::now();
    loop {
        if let Some(message) = pool.next() {
            return serde_json::from_str(&message).unwrap();
        }
        assert!(started.elapsed() < WAIT, "no report");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Checks that reports are contiguous, and returns where they ended together
/// with the matching seeds.
fn finish_lease(pool: &LocalGpuPool, start: u64, end: u64) -> (u64, Vec<u64>) {
    let (mut cursor, mut seeds) = (start, Vec::new());
    while cursor < end && seeds.len() < MAX_RESULTS {
        let report = next_report(pool);
        assert_eq!(report["type"], "progress", "{report}");
        assert_eq!(report["from"], cursor);
        let to = report["to"].as_u64().unwrap();
        assert!(cursor < to && to <= end, "{report}");
        for found in report["matches"].as_array().unwrap() {
            let seed = found["value"].as_u64().unwrap();
            assert!((cursor..to).contains(&seed));
            seeds.push(seed);
        }
        cursor = to;
    }
    (cursor, seeds)
}

fn direct(query: &SearchQuery, start: u64, end: u64) -> Vec<u64> {
    let seeds: Vec<_> = (start..end).map(|s| DungeonSeed::new(s).unwrap()).collect();
    let plan = QueryPlan::analyze(query);
    auto_trinkets::search_batch(&CanonicalMainWorldGenerator, query, &plan, &seeds)
        .into_iter()
        .flatten()
        .map(|found| found.recipe.seed.value())
        .collect()
}

/// Repeats a lease until the screener gets a window before the workers are done.
fn scan_until_screened(
    pool: &mut LocalGpuPool,
    screener: &SlowScreener,
    seeds: std::ops::Range<u64>,
    expected: &[u64],
) {
    let started = Instant::now();
    for job in 1.. {
        start(pool, job, seeds.start, seeds.end);
        let (end, found) = finish_lease(pool, seeds.start, seeds.end);
        assert_eq!((end, found.as_slice()), (seeds.end, expected));
        if screener.screened.load(Ordering::Relaxed) > 0 {
            return;
        }
        assert!(started.elapsed() < WAIT, "the screener never became active");
    }
}

const RING: &str = r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#;

#[test]
fn screener_setup_longer_than_a_lease_still_completes() {
    let (mut pool, query, screener) = pool(
        RING,
        SlowScreener {
            setup: Duration::from_millis(250),
            window: 8,
            ..SlowScreener::default()
        },
    );
    let expected = direct(&query, 0, 32);
    scan_until_screened(&mut pool, &screener, 0..32, &expected);
}

#[test]
fn streamed_lease_reports_exactly_what_a_direct_search_finds() {
    let (mut pool, query, screener) = pool(
        RING,
        SlowScreener {
            screening: Duration::from_millis(1),
            window: 40,
            ..SlowScreener::default()
        },
    );
    let expected = direct(&query, 5_000, 6_024);
    scan_until_screened(&mut pool, &screener, 5_000..6_024, &expected);
}

#[test]
fn result_cap_behind_an_endless_window_is_reported_without_gaps() {
    // Matches are common, so the workers reach the cap while the screener
    // still holds its first window.
    let (mut pool, query, _) = pool(
        r#"{"max_depth":1,"requirements":[{"kind":"weapon"}]}"#,
        SlowScreener {
            screening: Duration::from_secs(3_600),
            window: 16,
            ..SlowScreener::default()
        },
    );
    start(&mut pool, 1, 0, 1 << 20);
    let (end, seeds) = finish_lease(&pool, 0, 1 << 20);
    assert_eq!(seeds.len(), MAX_RESULTS);
    assert_eq!(seeds.last().unwrap() + 1, end);
    assert_eq!(seeds[..256], direct(&query, 0, seeds[255] + 1));
}

#[test]
fn stopping_a_lease_interrupts_setup_and_screening_promptly() {
    for (setup, screening) in [(3_600, 0), (0, 3_600)] {
        let (mut pool, _, _) = pool(
            r#"{"max_depth":19,"requirements":[{"kind":"weapon","item":"runic_blade","upgrade":2},{"kind":"ring","item":"ring_might","upgrade":2}]}"#,
            SlowScreener {
                setup: Duration::from_secs(setup),
                screening: Duration::from_secs(screening),
                window: 1 << 20,
                ..SlowScreener::default()
            },
        );
        start(&mut pool, 1, 0, 1 << 32);
        thread::sleep(Duration::from_millis(50));
        let stopped = Instant::now();
        pool.stop(Some(0));
        assert!(pool.next().is_none());
        // The same pool takes over the remainder, then shuts down.
        start(&mut pool, 2, 64, 1 << 32);
        thread::sleep(Duration::from_millis(50));
        pool.shutdown();
        assert!(stopped.elapsed() < Duration::from_secs(5));
    }
}
