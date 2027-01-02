use super::{Assignment, Match, Report, Rules, Update};
use crate::{pacing, screening::QueryGpu, wire::valid_query_size};
use shpd_seedfinder_core::{
    auto_trinkets, catalog::item, feasibility::QueryPlan, json_query,
    main_world::CanonicalMainWorldGenerator, query::SearchQuery, seed::DungeonSeed,
};
use std::{
    ops::Range,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::SyncSender,
    },
    time::{Duration, Instant},
};

const MAX_REQUIREMENTS: usize = 64;
/// Controllers stop at 1,024 results, so only a hostile one keeps going.
const MAX_TASK_MATCHES: usize = 2_048;

/// Seeds of a screened window that the CPU has not checked yet.
struct Survivors {
    start: u64,
    end: u64,
    offsets: Vec<u32>,
    next: usize,
}

/// Adapts to keep a batch between 10 and 40 ms, so stops are noticed.
struct Batch(usize);

impl Batch {
    fn adapt(&mut self, elapsed: Duration) {
        if elapsed > Duration::from_millis(40) {
            self.0 = (self.0 / 2).max(1);
        } else if elapsed < Duration::from_millis(10) {
            self.0 = (self.0 * 2).min(256);
        }
    }
}

/// The seeds to check next and the end of the prefix they complete.
struct Step {
    seeds: Vec<u64>,
    to: u64,
    screened: bool,
}

/// Splits a lease into batches, skipping seeds the GPU has ruled out.
struct Feed<'a> {
    gpu: Option<&'a QueryGpu>,
    left: Range<u64>,
    survivors: Option<Survivors>,
    // A survivor costs far more than an average seed.
    plain: Batch,
    screened: Batch,
}

impl Feed<'_> {
    fn next(&mut self, assignment: &Assignment) -> Option<Step> {
        let Range { start, end } = self.left;
        if start == end {
            return None;
        }
        if self.survivors.is_none()
            && let Some(gpu) = self.gpu
            && let Some(count) = gpu.window(end - start)
        {
            self.survivors = gpu
                .screen(start, count, &assignment.stop)
                .map(|offsets| Survivors {
                    start,
                    end: start + u64::from(count),
                    offsets,
                    next: 0,
                });
        }
        let Some(window) = &mut self.survivors else {
            let to = (start + self.plain.0 as u64).min(end);
            self.left.start = to;
            return Some(Step {
                seeds: (start..to).collect(),
                to,
                screened: false,
            });
        };
        let seed = |offset: &u32| window.start + u64::from(*offset);
        let last = (window.next + self.screened.0).min(window.offsets.len());
        let seeds = window.offsets[window.next..last].iter().map(seed).collect();
        let to = window.offsets.get(last).map_or(window.end, seed);
        window.next = last;
        if to == window.end {
            self.survivors = None;
        }
        self.left.start = to;
        Some(Step {
            seeds,
            to,
            screened: true,
        })
    }
}

fn decode(query_json: &str) -> Result<SearchQuery, ()> {
    if !valid_query_size(query_json) {
        return Err(());
    }
    let query = json_query::decode_unvalidated(query_json).map_err(|_| ())?;
    if query.requirements.len() > MAX_REQUIREMENTS || query.validate().is_err() {
        return Err(());
    }
    Ok(query)
}

pub(super) fn scan(
    assignment: &Assignment,
    current: &AtomicU64,
    output: &SyncSender<Update>,
    rules: &Rules,
) -> Result<(), ()> {
    let task = &assignment.task;
    let cancelled = || current.load(Ordering::Relaxed) != assignment.run_id;
    if cancelled() {
        return Ok(());
    }
    let query = decode(&task.query_json)?;
    if cancelled() {
        return Ok(());
    }
    let (start, end) = (task.range.start_seed, task.range.end_seed_exclusive);
    // Hosts only doubt the speed of leases without a match.
    let pace = |to: u64| {
        rules.helper.is_none() || pacing::wait(assignment.received, to - start, cancelled)
    };
    let paced = |to: u64| {
        rules.helper.is_none() || assignment.received.elapsed() >= pacing::min_elapsed(to - start)
    };
    let send = |from, to, matches| {
        let report = Report::Progress {
            job: task.job,
            from,
            to,
            matches,
        };
        output.send(Update::new(assignment, &report)).is_ok()
    };
    let plan = QueryPlan::analyze(&query);
    if plan.is_unsatisfiable() {
        if !cancelled() && pace(end) {
            send(start, end, Vec::new());
        }
        return Ok(());
    }
    let gpu = rules
        .helper
        .as_ref()
        .and_then(|screening| screening.open(&task.query_json, &query, start));
    let mut feed = Feed {
        gpu: gpu.as_deref(),
        left: start..end,
        survivors: None,
        plain: Batch(8),
        screened: Batch(8),
    };
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let deadline = Instant::now() + rules.watchdog;
    let mut from = start;
    let mut matches = Vec::new();
    let mut total_matches = 0_usize;
    let mut flushed = Instant::now();
    while !cancelled() {
        if Instant::now() >= deadline {
            return Err(());
        }
        let Some(step) = feed.next(assignment) else {
            break;
        };
        let to = step.to;
        let seeds = step
            .seeds
            .into_iter()
            .map(DungeonSeed::new)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ())?;
        let started = Instant::now();
        let results = auto_trinkets::search_batch(&generator, &query, &plan, &seeds);
        if cancelled() {
            break;
        }
        let batch = if step.screened {
            &mut feed.screened
        } else {
            &mut feed.plain
        };
        batch.adapt(started.elapsed());
        let pending = matches.len();
        matches.extend(results.into_iter().flatten().map(|result| Match {
            code: result.recipe.seed.to_code(),
            value: result.recipe.seed.value(),
            selected_trinket: result.recipe.trinket.map(|id| item(id).stable_id),
        }));
        total_matches += matches.len() - pending;
        // Fail before reporting: never claim seeds whose matches were dropped.
        if total_matches > MAX_TASK_MATCHES {
            return Err(());
        }
        // A report with a match is never doubted, so it goes out at once. An
        // empty one can wait while there is still something to scan.
        let due = if to == end {
            !matches.is_empty() || pace(to)
        } else {
            matches.len() >= 512
                || (flushed.elapsed() >= rules.flush_interval && (!matches.is_empty() || paced(to)))
        };
        if due {
            if !send(from, to, std::mem::take(&mut matches)) {
                break;
            }
            from = to;
            flushed = Instant::now();
        }
    }
    Ok(())
}
