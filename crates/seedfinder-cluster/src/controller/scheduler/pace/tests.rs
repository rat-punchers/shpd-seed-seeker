use super::{LOCAL, Scan};
use crate::{
    controller::{search::Run, view::View},
    ranges::Lease,
};
use serde_json::json;
use shpd_seedfinder_core::{
    json_query,
    results_export::MAX_RESULTS,
    search::{ScreenOutcome, Screener},
};
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

struct NoGpu;

impl Screener for NoGpu {
    fn next_window_size(&self, _stop: &AtomicBool) -> Option<u32> {
        Some(1)
    }
    fn screen_window(&self, _start: u64, _count: u32, _stop: &AtomicBool) -> ScreenOutcome {
        ScreenOutcome::Fallback
    }
}

const HELPER: &str = "p1";
const STEP: Duration = Duration::from_millis(100);

/// Drives the scheduler on a made-up clock. Reports are made up as well: the
/// real pool runs, but nobody reads what it finds.
struct Simulation {
    scan: Scan,
    view: View,
    slots: Vec<(String, usize)>,
    start: Instant,
    now: Instant,
    /// Start time, job and size of every local lease.
    leases: Vec<(Duration, i64, u64)>,
    /// Every reported range that the scheduler accepted.
    reported: Vec<(u64, u64)>,
}

impl Simulation {
    fn new(first_lease: u64, helper: bool) -> Self {
        let query =
            json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
        let mut run = Run::new_for_test(&query, 0, 1 << 40, 1);
        Arc::get_mut(&mut run).unwrap().screener = Some(Arc::new(NoGpu));
        let mut scan = Scan::new(run, false);
        scan.sizes.insert((LOCAL.to_owned(), 0), first_lease);
        let mut slots = vec![(LOCAL.to_owned(), 1)];
        slots.extend(helper.then(|| (HELPER.to_owned(), 1)));
        let now = Instant::now();
        let mut simulation = Self {
            scan,
            view: View::idle(),
            slots,
            start: now,
            now,
            leases: Vec::new(),
            reported: Vec::new(),
        };
        simulation.assign();
        simulation
    }

    fn lease(&self, id: &str) -> Lease {
        let lease = self.scan.ranges.active().find(|l| l.id == id);
        lease.expect("every slot has a lease").clone()
    }

    fn assign(&mut self) {
        let mut out = Vec::new();
        self.scan.check_pace(self.now, &mut out);
        self.scan
            .reconcile(&self.slots, self.now, &mut out, MAX_RESULTS);
        let lease = self.lease(LOCAL);
        if self
            .leases
            .last()
            .is_none_or(|(_, job, _)| *job != lease.job)
        {
            let size = lease.end - lease.start;
            self.leases.push((self.now - self.start, lease.job, size));
        }
    }

    fn step(&mut self, local_speed: u64, helper_speed: u64) {
        self.now += STEP;
        for (id, count) in self.slots.clone() {
            assert_eq!(count, 1);
            let speed = if id == LOCAL {
                local_speed
            } else {
                helper_speed
            };
            let lease = self.lease(&id);
            let to = lease.end.min(lease.cursor + speed / 10);
            if to > lease.cursor {
                let report = json!({
                    "type": "progress", "job": lease.job, "from": lease.cursor, "to": to,
                    "matches": [],
                });
                let (mut out, tested) = (Vec::new(), self.view.tested);
                self.scan
                    .accept(&mut self.view, &id, &report, self.now, &mut out);
                assert_eq!(self.view.tested - tested, to - lease.cursor);
                self.reported.push((lease.cursor, to));
            }
        }
        self.assign();
    }

    fn elapsed(&self) -> Duration {
        self.now - self.start
    }
}

#[test]
fn a_lease_whose_speed_collapses_is_shared_out_again() {
    const FAST: u64 = 10_000_000;
    const SLOW: u64 = 1_000;
    // The GPU disappears early, halfway and late in its lease.
    for fast_steps in [1, 10, 19] {
        let mut simulation = Simulation::new(2 * FAST, true);
        let end = simulation.lease(LOCAL).end;
        for _ in 0..fast_steps {
            simulation.step(FAST, 0);
        }
        // The CPU alone would need up to five hours for the rest.
        while simulation.scan.ranges.prefix() <= end {
            simulation.step(SLOW, 4_000_000);
            assert!(simulation.elapsed() < Duration::from_secs(30));
        }
        let (_, _, size) = *simulation.leases.last().unwrap();
        assert!(size <= 2 * SLOW, "{:?}", simulation.leases);
        // Leases that fit the new speed are left to finish.
        let reissued = simulation.leases.len();
        for _ in 0..600 {
            simulation.step(SLOW, 4_000_000);
        }
        let later = &simulation.leases[reissued..];
        assert!(later.iter().all(|(_, _, size)| *size == 2 * SLOW));
        assert!((29..=31).contains(&later.len()), "{}", later.len());

        // No seed is skipped or scanned twice, up to the confirmed prefix.
        simulation.reported.sort_unstable();
        let mut covered = 0;
        for &(from, to) in &simulation.reported {
            assert!(from >= covered, "scanned {from} twice");
            if from > covered {
                break;
            }
            covered = to;
        }
        assert_eq!(covered, simulation.scan.ranges.prefix());
    }
}

#[test]
fn slow_but_steady_leases_are_not_split() {
    // Four times slower than the lease was sized for.
    let mut simulation = Simulation::new(8_000, false);
    for _ in 0..79 {
        simulation.step(1_000, 0);
    }
    assert_eq!(simulation.leases.len(), 1);

    // A first lease is a guess. It is split once, and then the size fits.
    let mut simulation = Simulation::new(65_536, false);
    for _ in 0..300 {
        simulation.step(200, 0);
    }
    let started: Vec<_> = simulation.leases.iter().map(|l| l.0.as_secs()).collect();
    assert_eq!(started[..4], [0, 5, 7, 9]);
    assert!(simulation.leases[1..].iter().all(|l| l.2 == 400));
}

#[test]
fn a_lease_without_progress_is_left_to_the_timeout() {
    let mut simulation = Simulation::new(65_536, false);
    for _ in 0..190 {
        simulation.step(0, 0);
    }
    assert_eq!(simulation.leases.len(), 1);
}
