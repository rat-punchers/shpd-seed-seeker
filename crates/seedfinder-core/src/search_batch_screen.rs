//! Zero-allocation chunked Stage-A batch screening for parallel and streaming search.

use std::cell::Cell;
use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::feasibility::QueryPlan;
use crate::model::GeneratedWorld;
use crate::query::SearchQuery;
use crate::seed::DungeonSeed;

use super::{
    MAX_SURVIVOR_CHUNK_SIZE, SearchOptions, SearchProgress, StreamingShared, WorldGenerator,
    adaptive_chunk_limit, next_adaptive_chunk,
};

pub(super) const STAGE_A_SCREEN_CHUNK: u64 = 1_024;
/// Stage-A survivors generated per batch, matching GPU survivor chunks.
#[allow(clippy::cast_possible_truncation)]
const SURVIVOR_SLICE: usize = MAX_SURVIVOR_CHUNK_SIZE as usize;

pub(super) fn stage_a_chunk_size(total: u64, chunk_size: u64, workers: usize) -> u64 {
    let target = chunk_size.max(STAGE_A_SCREEN_CHUNK);
    if workers <= 1 {
        return target;
    }
    let per_worker = total / u64::try_from(workers).unwrap_or(1);
    target.min(per_worker.max(chunk_size))
}

/// Adaptive Stage-A claim stride for `StreamingSearch`: starts at `chunk_size`
/// and ramps up on zero-match chunks so sparse queries hit `1,024`-seed batches
/// while dense queries keep result-cap overshoot bounded by `workers * chunk_size`.
pub(super) struct StreamingStride {
    current: u64,
    max: u64,
    base: u64,
    cap_guard: u64,
    enabled: bool,
}

impl StreamingStride {
    pub(super) fn new(shared: &StreamingShared, use_stage_a: bool) -> Self {
        let enabled = use_stage_a && shared.pending.is_none();
        let workers = shared.worker_low_water.len();
        let max = if enabled {
            stage_a_chunk_size(shared.total, shared.chunk_size, workers)
        } else {
            shared.chunk_size
        };
        let cap_guard = u64::try_from(workers)
            .unwrap_or(1)
            .saturating_mul(shared.chunk_size)
            .saturating_mul(2);
        Self {
            current: shared.chunk_size,
            max,
            base: shared.chunk_size,
            cap_guard,
            enabled,
        }
    }

    pub(super) fn claim(&self, shared: &StreamingShared) -> u64 {
        if !self.enabled {
            return self.base;
        }
        let rem = shared
            .max_results
            .saturating_sub(shared.accepted.load(Ordering::Acquire));
        if rem > self.cap_guard {
            self.current
        } else {
            self.base
        }
    }

    pub(super) fn observe(&mut self, chunk_matches: u64) {
        if !self.enabled {
            return;
        }
        self.current = if chunk_matches == 0 {
            self.current.saturating_mul(4).min(self.max)
        } else if chunk_matches >= self.base {
            self.base
        } else {
            (self.current / 2).max(self.base)
        };
    }
}

#[inline]
fn flush_results<C: Extend<GeneratedWorld>>(sink: &Mutex<C>, local: &mut Vec<GeneratedWorld>) {
    if !local.is_empty() {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(local.drain(..));
    }
}

#[inline]
fn step_tested(seed: DungeonSeed, span_cursor: &mut u64) -> u64 {
    let done_through = seed.value() + 1;
    let step = done_through - *span_cursor;
    *span_cursor = done_through;
    step
}

/// Visits every seed of `[start, end)` in ascending order and reports it to
/// `visit` with the number of seeds it settles: itself plus the Stage-A
/// rejects since the previous visit. `visit` returns `false` to stop early.
/// Returns the trailing Stage-A rejects, or zero when stopped.
///
/// Survivors are generated in small slices so cancellation stays prompt.
#[allow(clippy::too_many_arguments)]
fn for_each_outcome<G: WorldGenerator>(
    generator: &G,
    plan: &QueryPlan,
    generation_depth: u8,
    start: u64,
    end: u64,
    use_stage_a: bool,
    seeds: &mut Vec<DungeonSeed>,
    mut visit: impl FnMut(u64, Option<GeneratedWorld>) -> bool,
) -> u64 {
    if !use_stage_a {
        generator.for_each_gated(start, end, generation_depth, plan, |world| visit(1, world));
        return 0;
    }
    seeds.clear();
    plan.screen_before_run_init_range(start, end, seeds);
    let mut span_cursor = start;
    for slice in seeds.chunks(SURVIVOR_SLICE) {
        let worlds = generator.generate_batch_gated(slice, generation_depth, plan);
        assert_eq!(
            worlds.len(),
            slice.len(),
            "WorldGenerator::generate_batch_gated must return one entry per seed"
        );
        for (&seed, world) in slice.iter().zip(worlds) {
            if !visit(step_tested(seed, &mut span_cursor), world) {
                return 0;
            }
        }
    }
    end - span_cursor
}

#[allow(clippy::too_many_arguments)]
pub(super) fn parallel_worker_loop<G: WorldGenerator>(
    generator: &G,
    query: &SearchQuery,
    plan: &QueryPlan,
    options: SearchOptions,
    progress: &SearchProgress,
    cursor: &AtomicU64,
    results: &Mutex<Vec<GeneratedWorld>>,
    result_count: &AtomicU64,
    generation_depth: u8,
    chunk_size: u64,
    max_results: u64,
) {
    let use_stage_a =
        generator.uses_canonical_before_run_init() && plan.has_before_run_init_filter();
    let total = options.end_seed_exclusive - options.start_seed;
    let base = if use_stage_a {
        stage_a_chunk_size(total, chunk_size, options.workers.get())
    } else {
        chunk_size
    };
    let unbounded = options.max_results == NonZeroUsize::MAX;
    let workers = u64::try_from(options.workers.get()).unwrap_or(1).max(1);
    let max_claim = adaptive_chunk_limit(total, workers, base, unbounded);
    let mut claim = base;
    let mut seeds = Vec::new();
    let mut local_results = Vec::new();
    let stop = || {
        progress.is_cancelled()
            || (!unbounded && result_count.load(Ordering::Acquire) >= max_results)
    };

    while !stop() {
        let chunk_start = cursor.fetch_add(claim, Ordering::Relaxed);
        if chunk_start >= options.end_seed_exclusive {
            break;
        }
        let chunk_end = chunk_start
            .saturating_add(claim)
            .min(options.end_seed_exclusive);
        let started = unbounded.then(Instant::now);
        let mut tested = 0_u64;
        let tail = for_each_outcome(
            generator,
            plan,
            generation_depth,
            chunk_start,
            chunk_end,
            use_stage_a,
            &mut seeds,
            |settled, world| {
                if stop() {
                    return false;
                }
                tested += settled;
                if let Some(world) = world
                    && query.matches_with_gate(&world, Some(plan))
                    && (unbounded || result_count.fetch_add(1, Ordering::AcqRel) < max_results)
                {
                    local_results.push(world);
                }
                true
            },
        );
        progress.record_tested(tested + if stop() { 0 } else { tail });
        flush_results(results, &mut local_results);
        if let Some(started) = started {
            claim = next_adaptive_chunk(claim, base, max_claim, started.elapsed());
        }
    }
}

/// Tests one contiguous range for [`super::StreamingSearchHandle`], reusing
/// per-worker buffers and optionally screening Stage-A before world generation.
/// Only cancellation stops a range midway: the result cap is enforced when
/// chunks are claimed, so every claimed chunk advances resumable coverage.
/// Returns `(consumed_prefix_len, accepted_matches)`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) fn streaming_seed_range<G: WorldGenerator>(
    generator: &G,
    query: &SearchQuery,
    plan: &QueryPlan,
    shared: &StreamingShared,
    active_chunk: &Cell<Option<(u64, u64)>>,
    generation_depth: u8,
    start: u64,
    end: u64,
    use_stage_a: bool,
    seeds: &mut Vec<DungeonSeed>,
    local_results: &mut Vec<GeneratedWorld>,
) -> (u64, u64) {
    active_chunk.set(Some((start, end)));
    local_results.clear();
    let (mut consumed, mut matches, mut saturated) = (0_u64, 0_u64, false);
    let tail = for_each_outcome(
        generator,
        plan,
        generation_depth,
        start,
        end,
        use_stage_a,
        seeds,
        |settled, world| {
            if shared.cancelled.load(Ordering::Acquire) {
                return false;
            }
            consumed += settled;
            if let Some(world) = world
                && query.matches_with_gate(&world, Some(plan))
            {
                saturated |=
                    shared.accepted.fetch_add(1, Ordering::AcqRel) + 1 >= shared.max_results;
                matches += 1;
                local_results.push(world);
            }
            true
        },
    );
    consumed += tail;
    shared.tested.fetch_add(consumed, Ordering::Relaxed);
    flush_results(&shared.results, local_results);
    active_chunk.set(None);
    if saturated {
        shared.feeder_stop.store(true, Ordering::Release);
        shared.notify_waiters();
    }
    (consumed, matches)
}

#[cfg(test)]
#[path = "search_batch_screen_tests.rs"]
mod tests;
