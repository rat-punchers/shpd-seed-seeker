use super::{Assignment, Match, Report, Update};
use crate::wire::valid_query_size;
use shpd_seedfinder_core::{
    auto_trinkets, catalog::item, feasibility::QueryPlan, json_query,
    main_world::CanonicalMainWorldGenerator, seed::DungeonSeed,
};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::SyncSender,
    },
    time::{Duration, Instant},
};

const MAX_REQUIREMENTS: usize = 64;
/// Controllers stop at 1,024 results, so only a hostile one keeps going.
const MAX_TASK_MATCHES: usize = 2_048;

pub(super) fn scan(
    assignment: &Assignment,
    current: &AtomicU64,
    output: &SyncSender<Update>,
    flush_interval: Duration,
    watchdog: Duration,
) -> Result<(), ()> {
    let task = &assignment.task;
    let cancelled = || current.load(Ordering::Relaxed) != assignment.run_id;
    if cancelled() {
        return Ok(());
    }
    if !valid_query_size(&task.query_json) {
        return Err(());
    }
    let query = json_query::decode_unvalidated(&task.query_json).map_err(|_| ())?;
    if query.requirements.len() > MAX_REQUIREMENTS || query.validate().is_err() {
        return Err(());
    }
    if cancelled() {
        return Ok(());
    }
    let plan = QueryPlan::analyze(&query);
    let (mut from, end) = (task.range.start_seed, task.range.end_seed_exclusive);
    if plan.is_unsatisfiable() {
        if !cancelled() {
            let report = Report::Progress {
                job: task.job,
                from,
                to: end,
                matches: Vec::new(),
            };
            let _ = output.send(Update::new(assignment, &report));
        }
        return Ok(());
    }
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let deadline = Instant::now() + watchdog;
    let mut to = from;
    let mut matches = Vec::new();
    let mut total_matches = 0_usize;
    let mut sent = Instant::now();
    let mut batch = 8;
    while to < end && !cancelled() {
        if Instant::now() >= deadline {
            return Err(());
        }
        let next = (to + batch).min(end);
        let seeds = (to..next)
            .map(DungeonSeed::new)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ())?;
        let started = Instant::now();
        let results = auto_trinkets::search_batch(&generator, &query, &plan, &seeds);
        if cancelled() {
            break;
        }
        if started.elapsed() > Duration::from_millis(40) {
            batch = (batch / 2).max(1);
        } else if started.elapsed() < Duration::from_millis(10) {
            batch = (batch * 2).min(256);
        }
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
        to = next;
        if to == end || matches.len() >= 512 || sent.elapsed() >= flush_interval {
            let report = Report::Progress {
                job: task.job,
                from,
                to,
                matches: std::mem::take(&mut matches),
            };
            if output.send(Update::new(assignment, &report)).is_err() {
                break;
            }
            from = to;
            sent = Instant::now();
        }
    }
    Ok(())
}
