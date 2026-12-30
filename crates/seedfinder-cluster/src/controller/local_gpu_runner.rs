//! Sub-chunk lease execution for [`super::local_gpu::LocalGpuPool`].

use crate::{
    scan::{Match, Report},
    wire::Task,
};
use shpd_seedfinder_core::{
    auto_trinkets::{self, SeedRecipe},
    catalog::item,
    feasibility::QueryPlan,
    main_world::{CanonicalMainWorldGenerator, ConfiguredMainWorldGenerator},
    query::SearchQuery,
    results_export::MAX_RESULTS,
    search::{
        ScreenOutcome, Screener, SearchOptions, StreamingSearchState as State,
        spawn_partial_streaming_search_with_screener,
    },
    seed::TOTAL_SEEDS,
};
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, Ordering},
        mpsc::{SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

const INITIAL_SUB_CHUNK: u64 = 4_096;
const MIN_SUB_CHUNK: u64 = 64;
const MAX_SUB_CHUNK: u64 = 1_048_576;
const TARGET_SUB_CHUNK_MS: u128 = 250;
const POLL_SLEEP: Duration = Duration::from_millis(5);

pub(super) struct GpuUpdate {
    pub job: i64,
    pub message: String,
    pub last: bool,
}

struct LeaseScreener(Arc<dyn Screener>);

impl Screener for LeaseScreener {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        self.0.next_window_size(stop)
    }

    fn screen_window(&self, start_seed: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        self.0.screen_window(start_seed, count, stop)
    }

    fn wake(&self) {
        self.0.wake();
    }

    fn on_search_end(&self) {}
}

pub(super) fn send_update(
    output: &SyncSender<GpuUpdate>,
    current_job: &AtomicI64,
    job: i64,
    mut update: GpuUpdate,
) -> bool {
    loop {
        match output.try_send(update) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(returned)) => {
                if current_job.load(Ordering::Relaxed) != job {
                    return false;
                }
                update = returned;
                thread::sleep(POLL_SLEEP);
            }
        }
    }
}

struct ChunkOutput {
    confirmed_to: u64,
    matches: Vec<Match>,
}

struct ChunkContext<'a> {
    generator: &'a Arc<ConfiguredMainWorldGenerator>,
    search: &'a SearchQuery,
    plan: &'a QueryPlan,
    options: SearchOptions,
    screener: &'a Arc<dyn Screener>,
    lease_screener: &'a Arc<dyn Screener>,
    current_job: &'a AtomicI64,
    job: i64,
}

fn finalize_sub_chunk(
    cursor: u64,
    mut confirmed_to: u64,
    mut recipes: Vec<SeedRecipe>,
    cap: usize,
) -> ChunkOutput {
    recipes.retain(|r| (cursor..confirmed_to).contains(&r.seed.value()));
    recipes.sort_by_key(|r| r.seed.value());
    recipes.dedup_by_key(|r| r.seed.value());
    if recipes.len() > cap {
        recipes.truncate(cap);
        confirmed_to = recipes.last().map_or(cursor, |r| r.seed.value() + 1);
    }
    let matches = recipes
        .into_iter()
        .map(|recipe| Match {
            code: recipe.seed.to_code(),
            value: recipe.seed.value(),
            selected_trinket: recipe.trinket.map(|id| item(id).stable_id),
        })
        .collect();
    ChunkOutput {
        confirmed_to,
        matches,
    }
}

fn run_sub_chunk(
    ctx: &ChunkContext<'_>,
    cursor: u64,
    sub_len: u64,
) -> Result<Option<ChunkOutput>, ()> {
    let cancelled = || ctx.current_job.load(Ordering::Relaxed) != ctx.job;
    let handle = spawn_partial_streaming_search_with_screener(
        ctx.generator,
        ctx.search.clone(),
        ctx.options,
        cursor,
        sub_len,
        Some(Arc::clone(ctx.lease_screener)),
    )
    .map_err(|_| ())?;
    while !handle.is_finished() {
        if cancelled() {
            handle.cancel();
            ctx.screener.wake();
            drop(handle);
            return Ok(None);
        }
        thread::sleep(POLL_SLEEP);
    }
    if cancelled() {
        drop(handle);
        return Ok(None);
    }
    let worlds = handle.drain_results(usize::MAX);
    match handle.state() {
        State::Completed => {}
        State::Cancelled => return Ok(None),
        State::Failed | State::Running => return Err(()),
    }
    let remaining = handle.resume_coverage().remaining;
    drop(handle);
    let confirmed_to = cursor + sub_len.saturating_sub(remaining);
    if confirmed_to == cursor {
        return Ok(Some(ChunkOutput {
            confirmed_to,
            matches: Vec::new(),
        }));
    }
    let worlds: Vec<_> = worlds
        .into_iter()
        .filter(|w| (cursor..confirmed_to).contains(&w.seed.value()))
        .collect();
    let recipes: Vec<_> =
        auto_trinkets::finish_matches(ctx.generator.as_ref(), ctx.search, ctx.plan, worlds)
            .into_iter()
            .map(|m| m.recipe)
            .collect();
    Ok(Some(finalize_sub_chunk(
        cursor,
        confirmed_to,
        recipes,
        MAX_RESULTS,
    )))
}

pub(super) fn run_lease(
    task: &Task,
    current_job: &AtomicI64,
    output: &SyncSender<GpuUpdate>,
    screener: &Arc<dyn Screener>,
    search: &SearchQuery,
    plan: &QueryPlan,
    workers: usize,
) -> Result<(), ()> {
    let cancelled = || current_job.load(Ordering::Relaxed) != task.job;
    if cancelled() {
        return Ok(());
    }
    let end = task.range.end_seed_exclusive;
    let mut cursor = task.range.start_seed;
    if plan.is_unsatisfiable() {
        let message = serde_json::to_string(&Report::Progress {
            job: task.job,
            from: cursor,
            to: end,
            matches: Vec::new(),
        })
        .expect("plain JSON report");
        let _ = send_update(
            output,
            current_job,
            task.job,
            GpuUpdate {
                job: task.job,
                message,
                last: true,
            },
        );
        return Ok(());
    }
    let generator = Arc::new(CanonicalMainWorldGenerator::with_challenges(
        search.challenges,
    ));
    let lease_screener: Arc<dyn Screener> = Arc::new(LeaseScreener(Arc::clone(screener)));
    let ctx = ChunkContext {
        generator: &generator,
        search,
        plan,
        options: SearchOptions {
            start_seed: 0,
            end_seed_exclusive: TOTAL_SEEDS,
            workers: NonZeroUsize::new(workers.max(1)).expect("at least one worker"),
            chunk_size: NonZeroUsize::new(4).expect("nonzero chunk size"),
            max_results: NonZeroUsize::new(MAX_RESULTS).expect("nonzero max results"),
        },
        screener,
        lease_screener: &lease_screener,
        current_job,
        job: task.job,
    };
    let mut sub_chunk = INITIAL_SUB_CHUNK;
    while cursor < end && !cancelled() {
        let sub_end = (cursor + sub_chunk).min(end);
        let sub_len = sub_end - cursor;
        let started = Instant::now();
        let Some(chunk) = run_sub_chunk(&ctx, cursor, sub_len)? else {
            return Ok(());
        };
        if chunk.confirmed_to == cursor {
            sub_chunk = (sub_chunk / 2).max(1);
            continue;
        }
        if cancelled() {
            return Ok(());
        }
        let saturated = chunk.confirmed_to < sub_end && chunk.matches.len() >= MAX_RESULTS;
        let message = serde_json::to_string(&Report::Progress {
            job: task.job,
            from: cursor,
            to: chunk.confirmed_to,
            matches: chunk.matches,
        })
        .expect("plain JSON report");
        if !send_update(
            output,
            current_job,
            task.job,
            GpuUpdate {
                job: task.job,
                message,
                last: chunk.confirmed_to == end || saturated,
            },
        ) {
            return Ok(());
        }
        cursor = chunk.confirmed_to;
        if saturated {
            break;
        }
        if chunk.confirmed_to < sub_end {
            sub_chunk = (sub_chunk / 2).max(1);
        } else if sub_len == sub_chunk {
            let elapsed = started.elapsed().as_millis().max(1);
            let target = u128::from(sub_len) * TARGET_SUB_CHUNK_MS / elapsed;
            sub_chunk =
                u64::try_from(target.clamp(u128::from(MIN_SUB_CHUNK), u128::from(MAX_SUB_CHUNK)))
                    .unwrap_or(INITIAL_SUB_CHUNK);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
