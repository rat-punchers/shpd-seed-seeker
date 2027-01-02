//! Gives back the rest of a local lease that became far too large.
//!
//! A lease is sized for the last measured speed. When the GPU is switched off
//! or lost, the CPU workers could need hours for it, and everything helpers
//! finish beyond it only counts once the confirmed prefix gets there.

use super::{LOCAL, Scan};
use crate::{
    controller::local_gpu::LocalEngine,
    ranges::{LOCAL_LEASE_MS, Lease},
};
use serde_json::Value;
use std::time::{Duration, Instant};

/// Long enough to measure a slow search, which confirms seeds in bursts.
const WINDOW: Duration = Duration::from_secs(5);
/// Leases aim for 2 seconds, so the search must have become several times
/// slower to exceed this. The size of the next lease fits the new speed.
const MAX_REMAINING: Duration = Duration::from_secs(10);

/// Where a lease stood when the current measuring window began.
pub(super) struct Pace {
    job: i64,
    since: Instant,
    cursor: u64,
}

impl Pace {
    fn new(lease: &Lease) -> Self {
        Self {
            job: lease.job,
            since: lease.started,
            cursor: lease.start,
        }
    }

    /// Returns the size for the next lease if this one should end early. Only
    /// the latest window counts: the average still includes the faster start.
    fn next_size(&mut self, lease: &Lease, now: Instant) -> Option<u64> {
        let elapsed = now.duration_since(self.since);
        let confirmed = lease.cursor - self.cursor;
        // Without progress there is no speed. The lease timeout covers that.
        if elapsed < WINDOW || confirmed == 0 {
            return None;
        }
        self.since = now;
        self.cursor = lease.cursor;
        let seeds_in = |ms: u128| u128::from(confirmed) * ms / elapsed.as_millis();
        if u128::from(lease.end - lease.cursor) <= seeds_in(MAX_REMAINING.as_millis()) {
            return None;
        }
        u64::try_from(seeds_in(LOCAL_LEASE_MS))
            .ok()
            .map(|n| n.max(8))
    }
}

impl Scan {
    /// CPU slots have no faster speed to fall back from, so only the lease
    /// shared with the screener is checked.
    pub(super) fn check_pace(&mut self, now: Instant, out: &mut Vec<Value>) {
        if matches!(self.pool, LocalEngine::Cpu(_)) {
            return;
        }
        let Some(lease) = self.ranges.active().find(|l| l.id == LOCAL).cloned() else {
            return;
        };
        let pace = match &mut self.pace {
            Some(pace) if pace.job == lease.job => pace,
            pace => pace.insert(Pace::new(&lease)),
        };
        if let Some(size) = pace.next_size(&lease, now) {
            self.withdraw(&lease, out);
            self.sizes.insert((lease.id, lease.slot), size);
        }
    }
}

#[cfg(test)]
mod tests;
