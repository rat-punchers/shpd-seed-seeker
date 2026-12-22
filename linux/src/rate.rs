// SPDX-License-Identifier: GPL-3.0-or-later

//! The live search speed.

use std::time::Instant;

/// Measures seeds per second between changes of the tested count rather than
/// between polls: the count can stand still for longer than the pane's poll
/// interval, which is not a search that stopped.
pub struct RateMeter {
    tested: u64,
    changed: Instant,
    seeds_per_second: f64,
}

impl RateMeter {
    pub const fn new(now: Instant) -> Self {
        Self {
            tested: 0,
            changed: now,
            seeds_per_second: 0.0,
        }
    }

    /// Takes in the tested count at `now` and returns the smoothed rate,
    /// zero until the first seeds are through.
    pub fn observe(&mut self, tested: u64, now: Instant) -> f64 {
        let elapsed = now.duration_since(self.changed).as_secs_f64();
        if tested > self.tested && elapsed > 0.0 {
            let instantaneous = precise(tested - self.tested) / elapsed;
            self.seeds_per_second = if self.seeds_per_second > 0.0 {
                0.7 * self.seeds_per_second + 0.3 * instantaneous
            } else {
                instantaneous
            };
            self.tested = tested;
            self.changed = now;
        }
        self.seeds_per_second
    }

    /// The search went on in a new session, which counts from zero.
    pub const fn restart_count(&mut self) {
        self.tested = 0;
    }
}

// Seed counts stay far below 2^53, so the f64 progress math is exact enough
// for display purposes.
#[allow(clippy::cast_precision_loss)]
const fn precise(value: u64) -> f64 {
    value as f64
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::RateMeter;

    /// The rates after each `(milliseconds, tested)` poll, rounded.
    fn rates(polls: &[(u64, u64)]) -> Vec<f64> {
        let start = Instant::now();
        let mut meter = RateMeter::new(start);
        polls
            .iter()
            .map(|&(millis, tested)| {
                meter
                    .observe(tested, start + Duration::from_millis(millis))
                    .round()
            })
            .collect()
    }

    #[test]
    fn a_count_that_stands_still_keeps_the_last_rate() {
        // 1,000 seeds every 250 ms is 4,000 a second, however often it is
        // looked at.
        assert_eq!(
            rates(&[
                (100, 0),
                (250, 1_000),
                (300, 1_000),
                (400, 1_000),
                (500, 2_000),
                (600, 2_000),
            ]),
            [0.0, 4_000.0, 4_000.0, 4_000.0, 4_000.0, 4_000.0]
        );
    }

    #[test]
    fn changes_are_smoothed() {
        assert_eq!(
            rates(&[(100, 100), (200, 300)]),
            [1_000.0, 0.7 * 1_000.0 + 0.3 * 2_000.0]
        );
    }

    #[test]
    fn a_new_session_counts_from_zero_without_a_dip() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut meter = RateMeter::new(start);
        assert!((meter.observe(1_000, at(1_000)) - 1_000.0).abs() < 1e-6);
        meter.restart_count();
        assert!((meter.observe(0, at(1_100)) - 1_000.0).abs() < 1e-6);
        assert!((meter.observe(1_000, at(2_000)) - 1_000.0).abs() < 1e-6);
    }

    #[test]
    fn two_looks_at_the_same_instant_do_not_divide_by_zero() {
        let start = Instant::now();
        let mut meter = RateMeter::new(start);
        assert!(meter.observe(500, start).abs() < f64::EPSILON);
        let later = start + Duration::from_secs(1);
        assert!((meter.observe(500, later) - 500.0).abs() < 1e-6);
    }
}
