//! Unconfirmed work is either pending or held by exactly one active lease.
//! A lease never crosses the end of the seed space, even on a rotated scan.

use serde_json::Value;
use shpd_seedfinder_core::{
    auto_trinkets::SeedRecipe,
    results_export::{MAX_RESULTS, decode_trinket},
    seed::{DungeonSeed, TOTAL_SEEDS},
};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::ops::Range;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Instant;

pub(crate) const INITIAL_SIZE: u64 = 256;

// Keep jobs distinct across runs, and randomize the starting point so delayed
// reports are unlikely to alias a job after a controller restart.
fn next_job() -> i64 {
    static SERIAL: LazyLock<AtomicI64> = LazyLock::new(|| {
        let random = RandomState::new().hash_one(0_u8) >> 12;
        AtomicI64::new(i64::try_from(random).expect("52 bits fit in i64"))
    });
    let job = -1 - SERIAL.fetch_add(1, Ordering::Relaxed);
    assert!(job >= -9_007_199_254_740_991, "cluster job IDs exhausted");
    job
}

#[derive(Clone, Debug)]
pub(crate) struct Lease {
    pub id: String,
    pub slot: usize,
    pub job: i64,
    pub start: u64,
    pub end: u64,
    pub cursor: u64,
    pub started: Instant,
    pub updated: Instant,
}

#[derive(Debug)]
pub(crate) enum Outcome {
    Stale,
    Invalid,
    Failed,
    Progress {
        lease: Lease,
        tested: u64,
        matches: Vec<SeedRecipe>,
    },
}

pub(crate) struct Ranges {
    start: u64,
    len: u64,
    pending: VecDeque<Range<u64>>,
    active: HashMap<i64, Lease>,
}

impl Ranges {
    pub(crate) fn new(start: u64, len: u64) -> Self {
        let first = len.min(TOTAL_SEEDS - start);
        let pending = [start..start + first, 0..len - first]
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect();
        Self {
            start,
            len,
            pending,
            active: HashMap::new(),
        }
    }

    pub(crate) fn take(&mut self, id: &str, slot: usize, size: u64, now: Instant) -> Option<Lease> {
        if size == 0 {
            return None;
        }
        let range = self.pending.front_mut()?;
        let start = range.start;
        let end = start + size.min(range.end - start);
        range.start = end;
        if range.is_empty() {
            self.pending.pop_front();
        }
        let lease = Lease {
            id: id.to_owned(),
            slot,
            job: next_job(),
            start,
            end,
            cursor: start,
            started: now,
            updated: now,
        };
        self.active.insert(lease.job, lease.clone());
        Some(lease)
    }

    pub(crate) fn active(&self) -> impl Iterator<Item = &Lease> {
        self.active.values()
    }

    pub(crate) fn release(&mut self, job: i64) {
        if let Some(lease) = self.active.remove(&job) {
            self.pending.push_front(lease.cursor..lease.end);
        }
    }

    /// Native resume can only represent a single suffix. Stop at the earliest
    /// gap in traversal order, even if later leases already finished.
    pub(crate) fn prefix(&self) -> u64 {
        self.pending
            .iter()
            .map(|range| range.start)
            .chain(self.active().map(|lease| lease.cursor))
            .map(|seed| (seed + TOTAL_SEEDS - self.start) % TOTAL_SEEDS)
            .min()
            .unwrap_or(self.len)
    }

    /// A native checkpoint records only the contiguous prefix. Reserve enough
    /// result slots for every seed in the opening block until it is covered.
    /// Otherwise faster slots can fill the cap over and over at the same hint.
    fn reservation(&self) -> (u64, usize) {
        let prefix = self.prefix();
        let remaining = self.len.min(INITIAL_SIZE).saturating_sub(prefix);
        let next = (self.start + prefix) % TOTAL_SEEDS;
        (next, usize::try_from(remaining).expect("one initial block"))
    }

    pub(crate) fn match_budget(&self, report: &Value, available: usize) -> usize {
        let (next, reserved) = self.reservation();
        if report["from"].as_u64() == Some(next) {
            available
        } else {
            available.saturating_sub(reserved)
        }
    }

    /// When only the reservation remains, let running slots finish but issue
    /// new work only for the first gap, including after a timeout or rotation.
    pub(crate) fn can_assign(&mut self, available: usize) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        if available as u64 > INITIAL_SIZE {
            return true;
        }
        let (next, reserved) = self.reservation();
        if available > reserved {
            return true;
        }
        let Some(index) = self.pending.iter().position(|r| r.start == next) else {
            return false;
        };
        self.pending.swap(0, index);
        true
    }

    pub(crate) fn commit(
        &mut self,
        id: &str,
        report: &Value,
        now: Instant,
        limit: usize,
        verify: impl Fn(SeedRecipe) -> bool,
    ) -> Outcome {
        let Some(lease) = report["job"]
            .as_i64()
            .and_then(|job| self.active.get_mut(&job))
            .filter(|lease| lease.id == id)
        else {
            return Outcome::Stale;
        };
        match report["type"].as_str() {
            Some("failed") => return Outcome::Failed,
            Some("progress") => {}
            _ => return Outcome::Invalid,
        }
        let Some((mut to, mut matches)) = validate_progress(lease, report, verify) else {
            return Outcome::Invalid;
        };
        // Validate even the discarded matches. Resume immediately after the
        // last retained seed so no unrecorded result can be skipped.
        if matches.len() > limit {
            matches.truncate(limit);
            to = matches.last().map_or(lease.cursor, |m| m.seed.value() + 1);
        }
        let tested = to - lease.cursor;
        lease.cursor = to;
        lease.updated = now;
        let lease = lease.clone();
        if lease.cursor == lease.end {
            self.active.remove(&lease.job);
        }
        Outcome::Progress {
            lease,
            tested,
            matches,
        }
    }
}

fn validate_progress(
    lease: &Lease,
    report: &Value,
    verify: impl Fn(SeedRecipe) -> bool,
) -> Option<(u64, Vec<SeedRecipe>)> {
    let from = report["from"].as_u64()?;
    let to = report["to"].as_u64()?;
    let rows = report["matches"].as_array()?;
    if from != lease.cursor || to <= from || to > lease.end || rows.len() > MAX_RESULTS {
        return None;
    }
    let mut matches = Vec::with_capacity(rows.len());
    let mut next = from;
    for row in rows {
        let value = row["value"].as_u64()?;
        if !(next..to).contains(&value) {
            return None;
        }
        let seed = DungeonSeed::new(value).ok()?;
        if row["code"].as_str()? != seed.to_code() {
            return None;
        }
        // Indexing would turn a missing choice into an explicit null.
        let trinket = decode_trinket(seed, row.get("selectedTrinket")?).ok()?;
        let recipe = SeedRecipe { seed, trinket };
        if !verify(recipe) {
            return None;
        }
        matches.push(recipe);
        next = value + 1;
    }
    Some((to, matches))
}

#[cfg(test)]
mod tests;
