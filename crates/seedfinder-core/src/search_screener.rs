//! Optional external screener (e.g. GPU preflight) integrated with
//! [`super::StreamingSearchHandle`].

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::feasibility::QueryPlan;
use crate::query::SearchQuery;
use crate::seed::DungeonSeed;

use super::search_pending::PendingQueue;
use super::{NO_PENDING_CHUNK, StreamingShared, WorldGenerator};

/// Outcome of screening one contiguous physical seed window `[start_seed, start_seed + count)`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScreenOutcome {
    /// Ascending relative offsets (`< count`) that survived screening.
    Screened(Vec<u32>),
    /// Screening did not complete (mode off, failure, timeout, or ineligible);
    /// CPU workers must scan the whole window directly.
    Fallback,
}

/// Optional screening accelerator supplied to a streaming search.
pub trait Screener: Send + Sync {
    /// Preferred window length for the next screening dispatch, or `None` if
    /// screening is currently inactive. May wait on a condition variable that
    /// [`Self::wake`] notifies.
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32>;

    /// Window length for a dispatch right now, or `None` while
    /// [`Self::next_window_size`] would have to set up, decide or wait.
    /// Never blocks on the backend, so CPU workers can ask between batches.
    fn ready_window_size(&self) -> Option<u32> {
        None
    }

    /// Screens `[start_seed, start_seed + count)`. Must return promptly with
    /// [`ScreenOutcome::Fallback`] if `stop` becomes true or the backend fails.
    fn screen_window(&self, start_seed: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome;

    /// Wakes any thread blocked inside [`Self::next_window_size`] or
    /// [`Self::screen_window`].
    fn wake(&self) {}

    /// Called once when the screener feeder exits at the end of the search.
    fn on_search_end(&self) {}
}

pub(super) fn feeder_loop(
    screener: &dyn Screener,
    pending: &PendingQueue,
    shared: &StreamingShared,
) {
    let res = catch_unwind(AssertUnwindSafe(|| {
        while !shared.feeder_should_stop() {
            let Some(desired) = screener.next_window_size(&shared.feeder_stop) else {
                continue;
            };
            if shared.feeder_should_stop() {
                break;
            }
            let Some((id, logical_start, logical_end)) =
                pending.claim_window(shared, u64::from(desired.max(1)))
            else {
                break;
            };
            let phys_start = shared.logical_to_physical(logical_start);
            let count = u32::try_from(logical_end - logical_start).unwrap_or(u32::MAX);
            let outcome = screener.screen_window(phys_start, count, &shared.feeder_stop);
            pending.finish_screening(id, outcome, shared);
        }
    }));
    if res.is_err() {
        pending.fallback_all_screening();
    }
    let _ = catch_unwind(AssertUnwindSafe(|| screener.on_search_end()));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn streaming_survivor_chunk<G: WorldGenerator>(
    generator: &G,
    query: &SearchQuery,
    plan: &QueryPlan,
    shared: &StreamingShared,
    low_water: &AtomicU64,
    active_chunk: &Cell<Option<(u64, u64)>>,
    logical_start: u64,
    span_start: u64,
    span_end: u64,
    offsets: &[u32],
) {
    let phys_base = shared.logical_to_physical(logical_start);
    let first_phys = shared.logical_to_physical(span_start);
    let last_phys = shared.logical_to_physical(span_end - 1) + 1;
    active_chunk.set(Some((first_phys, last_phys)));

    let seeds: Vec<_> = offsets
        .iter()
        .map(|&off| {
            DungeonSeed::new(phys_base + u64::from(off))
                .expect("screened survivor offset lies within validated seed range")
        })
        .collect();
    let worlds = generator.generate_batch_gated(&seeds, plan.generation_depth(), plan);
    assert_eq!(
        worlds.len(),
        seeds.len(),
        "WorldGenerator::generate_batch_gated must return one entry per seed"
    );

    let mut local_results = Vec::new();
    let mut checked = 0_usize;
    let mut saturated = false;
    for world in worlds {
        if shared.cancelled.load(Ordering::Acquire) {
            break;
        }
        if let Some(world) = world {
            if query.matches(&world) {
                let next = shared.accepted.fetch_add(1, Ordering::AcqRel) + 1;
                if next >= shared.max_results {
                    saturated = true;
                }
                local_results.push(world);
            }
        }
        checked += 1;
    }

    if !local_results.is_empty() {
        shared
            .results
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(local_results);
    }
    if checked == offsets.len() {
        shared
            .tested
            .fetch_add(span_end - span_start, Ordering::Relaxed);
        low_water.store(NO_PENDING_CHUNK, Ordering::Release);
    } else if checked > 0 {
        let done_through = logical_start + u64::from(offsets[checked - 1]) + 1;
        shared
            .tested
            .fetch_add(done_through - span_start, Ordering::Relaxed);
        low_water.store(done_through, Ordering::Release);
    }
    active_chunk.set(None);
    if saturated {
        shared.feeder_stop.store(true, Ordering::Release);
        shared.notify_waiters();
    }
}
