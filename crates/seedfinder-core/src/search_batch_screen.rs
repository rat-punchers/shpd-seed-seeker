//! Zero-allocation chunked Stage-A batch screening for parallel and streaming search.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::feasibility::QueryPlan;
use crate::model::GeneratedWorld;
use crate::query::SearchQuery;
use crate::seed::DungeonSeed;

use super::{SearchOptions, SearchProgress, StreamingShared, WorldGenerator};

pub(super) const STAGE_A_SCREEN_CHUNK: u64 = 1_024;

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
fn fill_range(
    plan: &QueryPlan,
    start: u64,
    end: u64,
    use_stage_a: bool,
    seeds: &mut Vec<DungeonSeed>,
) {
    seeds.clear();
    if use_stage_a {
        plan.screen_before_run_init_range(start, end, seeds);
    } else {
        seeds.extend((start..end).map(|value| {
            DungeonSeed::new(value)
                .expect("a validated search interval contains only representable seeds")
        }));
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
fn step_tested(seed: DungeonSeed, use_stage_a: bool, span_cursor: &mut u64) -> u64 {
    if use_stage_a {
        let done_through = seed.value() + 1;
        let step = done_through - *span_cursor;
        *span_cursor = done_through;
        step
    } else {
        1
    }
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
    let claim_size = if use_stage_a {
        stage_a_chunk_size(total, chunk_size, options.workers.get())
    } else {
        chunk_size
    };
    let batch_limit = usize::try_from(chunk_size).unwrap_or(1).max(1);
    let mut seeds = Vec::with_capacity(batch_limit);
    let mut local_results = Vec::new();
    let stop = || progress.is_cancelled() || result_count.load(Ordering::Acquire) >= max_results;

    while !stop() {
        let chunk_start = cursor.fetch_add(claim_size, Ordering::Relaxed);
        if chunk_start >= options.end_seed_exclusive {
            break;
        }
        let chunk_end = chunk_start
            .saturating_add(claim_size)
            .min(options.end_seed_exclusive);
        fill_range(plan, chunk_start, chunk_end, use_stage_a, &mut seeds);
        if seeds.is_empty() {
            progress.record_tested(chunk_end - chunk_start);
            continue;
        }

        let mut span_cursor = chunk_start;
        let mut stopped_early = false;
        for slice in seeds.chunks(batch_limit) {
            if stop() {
                stopped_early = true;
                break;
            }
            let worlds = generator.generate_batch_gated(slice, generation_depth, plan);
            assert_eq!(
                worlds.len(),
                slice.len(),
                "WorldGenerator::generate_batch_gated must return one entry per seed"
            );
            local_results.clear();
            let mut local_tested = 0_u64;
            for (&seed, world) in slice.iter().zip(worlds) {
                if stop() {
                    stopped_early = true;
                    break;
                }
                local_tested += step_tested(seed, use_stage_a, &mut span_cursor);
                if let Some(world) = world
                    && query.matches_with_gate(&world, Some(plan))
                    && result_count.fetch_add(1, Ordering::AcqRel) < max_results
                {
                    local_results.push(world);
                }
            }
            if local_tested > 0 {
                progress.record_tested(local_tested);
            }
            flush_results(results, &mut local_results);
            if stopped_early {
                break;
            }
        }
        if use_stage_a && !stopped_early && span_cursor < chunk_end && !stop() {
            progress.record_tested(chunk_end - span_cursor);
        }
    }
}

/// Tests one contiguous range for [`super::StreamingSearchHandle`], reusing
/// per-worker buffers and optionally screening Stage-A before world generation.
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
    fill_range(plan, start, end, use_stage_a, seeds);
    if seeds.is_empty() {
        let span = end - start;
        shared.tested.fetch_add(span, Ordering::Relaxed);
        active_chunk.set(None);
        return (span, 0);
    }

    let batch_limit = usize::try_from(shared.chunk_size).unwrap_or(1).max(1);
    let mut span_cursor = start;
    let mut consumed = 0_u64;
    let mut matches = 0_u64;
    let mut stopped = false;
    let mut saturated = false;

    for slice in seeds.chunks(batch_limit) {
        if shared.cancelled.load(Ordering::Acquire)
            || saturated
            || shared.accepted.load(Ordering::Acquire) >= shared.max_results
        {
            stopped = true;
            break;
        }
        let worlds = generator.generate_batch_gated(slice, generation_depth, plan);
        assert_eq!(
            worlds.len(),
            slice.len(),
            "WorldGenerator::generate_batch_gated must return one entry per seed"
        );
        local_results.clear();
        let mut local_tested = 0_u64;
        for (&seed, world) in slice.iter().zip(worlds) {
            if shared.cancelled.load(Ordering::Acquire) {
                stopped = true;
                break;
            }
            let delta = step_tested(seed, use_stage_a, &mut span_cursor);
            local_tested += delta;
            consumed += delta;
            if let Some(world) = world
                && query.matches_with_gate(&world, Some(plan))
            {
                if shared.accepted.fetch_add(1, Ordering::AcqRel) + 1 >= shared.max_results {
                    saturated = true;
                }
                matches += 1;
                local_results.push(world);
            }
        }
        if local_tested > 0 {
            shared.tested.fetch_add(local_tested, Ordering::Relaxed);
        }
        flush_results(&shared.results, local_results);
        if stopped {
            break;
        }
    }
    if use_stage_a && !stopped && span_cursor < end {
        let tail = end - span_cursor;
        shared.tested.fetch_add(tail, Ordering::Relaxed);
        consumed += tail;
    }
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
