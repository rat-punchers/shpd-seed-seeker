//! Runs each lease of [`super::local_gpu::LocalGpuPool`] as one multicore search
//! and reports its contiguous confirmed prefix while the search goes on.

use super::local_screener::LocalScreener;
use crate::{
    scan::{LOCAL_FLUSH_INTERVAL, Match, Report},
    wire::Task,
};
use shpd_seedfinder_core::{
    auto_trinkets::{self, SeedRecipe},
    catalog::item,
    feasibility::QueryPlan,
    main_world::{CanonicalMainWorldGenerator, ConfiguredMainWorldGenerator},
    model::GeneratedWorld,
    query::SearchQuery,
    results_export::MAX_RESULTS,
    search::{
        Screener, SearchOptions, StreamingSearchState as State,
        spawn_partial_streaming_search_with_screener,
    },
    seed::TOTAL_SEEDS,
};
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
        mpsc::{SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

const POLL_SLEEP: Duration = Duration::from_millis(5);
const MIN_CHUNK: u64 = 4;
const MAX_CHUNK: u64 = 1_024;
/// Leases aim for two seconds, which makes a chunk about 8 ms of work.
const CHUNKS_PER_WORKER: u64 = 256;

pub(super) struct GpuUpdate {
    pub job: i64,
    pub message: String,
    pub last: bool,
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

struct Confirmed {
    confirmed_to: u64,
    matches: Vec<Match>,
}

fn finalize_progress(
    cursor: u64,
    mut confirmed_to: u64,
    mut recipes: Vec<SeedRecipe>,
    cap: usize,
) -> Confirmed {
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
    Confirmed {
        confirmed_to,
        matches,
    }
}

/// Lease sizes follow the measured speed. Fast searches get chunks large enough
/// to keep workers off the shared cursor. Slow ones get small chunks, so that
/// the confirmed prefix keeps moving and a cancellation loses little work.
fn chunk_size(seeds: u64, workers: usize) -> NonZeroUsize {
    let chunks = (workers as u64).saturating_mul(CHUNKS_PER_WORKER);
    let chunk = (seeds / chunks).clamp(MIN_CHUNK, MAX_CHUNK);
    usize::try_from(chunk)
        .ok()
        .and_then(NonZeroUsize::new)
        .expect("between the chunk limits")
}

struct LeaseRun<'a> {
    task: &'a Task,
    current_job: &'a AtomicI64,
    output: &'a SyncSender<GpuUpdate>,
    query: &'a SearchQuery,
    plan: &'a QueryPlan,
    workers: NonZeroUsize,
    generator: Arc<ConfiguredMainWorldGenerator>,
    /// Every seed of the lease before this one has been reported.
    cursor: u64,
    matches: usize,
}

impl LeaseRun<'_> {
    fn cancelled(&self) -> bool {
        self.current_job.load(Ordering::Relaxed) != self.task.job
    }

    /// Reports the seeds up to `to`. Returns `false` once the lease is over.
    fn report(&mut self, to: u64, recipes: Vec<SeedRecipe>) -> bool {
        let cap = MAX_RESULTS - self.matches;
        let confirmed = finalize_progress(self.cursor, to, recipes, cap);
        self.matches += confirmed.matches.len();
        let message = serde_json::to_string(&Report::Progress {
            job: self.task.job,
            from: self.cursor,
            to: confirmed.confirmed_to,
            matches: confirmed.matches,
        })
        .expect("plain JSON report");
        self.cursor = confirmed.confirmed_to;
        let last = self.cursor == self.task.range.end_seed_exclusive || self.matches == MAX_RESULTS;
        let job = self.task.job;
        let update = GpuUpdate { job, message, last };
        send_update(self.output, self.current_job, job, update) && !last
    }

    /// Searches the rest of the lease, or until the result cap. Returns `false`
    /// once the lease is over. Dropping the search stops its workers.
    fn search(&mut self, screener: Option<Arc<dyn Screener>>) -> Result<bool, ()> {
        let end = self.task.range.end_seed_exclusive;
        let options = SearchOptions {
            start_seed: 0,
            end_seed_exclusive: TOTAL_SEEDS,
            workers: self.workers,
            chunk_size: chunk_size(end - self.cursor, self.workers.get()),
            max_results: NonZeroUsize::new(MAX_RESULTS).expect("nonzero max results"),
        };
        let search = spawn_partial_streaming_search_with_screener(
            &self.generator,
            self.query.clone(),
            options,
            self.cursor,
            end - self.cursor,
            screener,
        )
        .map_err(|_| ())?;
        let mut flushed = Instant::now();
        // Matches found beyond the confirmed prefix.
        let mut ahead: Vec<GeneratedWorld> = Vec::new();
        loop {
            if self.cancelled() {
                return Ok(false);
            }
            let finished = search.is_finished();
            if !finished && flushed.elapsed() < LOCAL_FLUSH_INTERVAL {
                thread::sleep(POLL_SLEEP);
                continue;
            }
            flushed = Instant::now();
            // Read the prefix first: every match inside it is then available.
            let confirmed = end - search.resume_coverage().remaining;
            ahead.extend(search.drain_results(usize::MAX));
            if finished && search.state() != State::Completed {
                return Err(());
            }
            if confirmed > self.cursor {
                let (ready, rest) = ahead
                    .into_iter()
                    .partition(|world| world.seed.value() < confirmed);
                ahead = rest;
                let recipes = auto_trinkets::finish_matches(
                    self.generator.as_ref(),
                    self.query,
                    self.plan,
                    ready,
                )
                .into_iter()
                .map(|found| found.recipe)
                .collect();
                if self.cancelled() || !self.report(confirmed, recipes) {
                    return Ok(false);
                }
            }
            if finished {
                return Ok(true);
            }
        }
    }
}

pub(super) fn run_lease(
    task: &Task,
    current_job: &AtomicI64,
    output: &SyncSender<GpuUpdate>,
    screener: &Arc<LocalScreener>,
    query: &SearchQuery,
    plan: &QueryPlan,
    workers: usize,
) -> Result<(), ()> {
    let mut run = LeaseRun {
        task,
        current_job,
        output,
        query,
        plan,
        workers: NonZeroUsize::new(workers).unwrap_or(NonZeroUsize::MIN),
        generator: Arc::new(CanonicalMainWorldGenerator::with_challenges(
            query.challenges,
        )),
        cursor: task.range.start_seed,
        matches: 0,
    };
    let end = task.range.end_seed_exclusive;
    if plan.is_unsatisfiable() {
        if !run.cancelled() {
            run.report(end, Vec::new());
        }
        return Ok(());
    }
    let mut screener = Some(Arc::clone(screener) as Arc<dyn Screener>);
    while run.cursor < end && run.search(screener.take())? {
        // The result cap stopped this search, and a window still being screened
        // can leave most of its matches unconfirmed. Matches this common need no
        // screening, and workers on their own confirm every chunk they claim.
    }
    Ok(())
}

#[cfg(test)]
mod lease_tests;
#[cfg(test)]
mod tests;
