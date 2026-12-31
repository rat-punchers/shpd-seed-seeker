//! Bounded multi-threaded packet execution for the native Seed Guild volunteer.

use crate::scan::Match;
use crate::wire::valid_query_size;
use shpd_seedfinder_core::{
    auto_trinkets,
    catalog::item,
    feasibility::QueryPlan,
    json_query,
    main_world::CanonicalMainWorldGenerator,
    seed::{DungeonSeed, TOTAL_SEEDS},
};
use std::{
    sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

mod runner;
pub(crate) use runner::PacketRunner;

const MAX_REQUIREMENTS: usize = 64;
pub(crate) const MAX_POOL_PACKET_SEEDS: u64 = 2_097_152;
pub(crate) const MAX_PACKET_MATCHES: usize = 256;
const PACKET_WATCHDOG: Duration = Duration::from_secs(120);

pub(crate) enum PacketOutcome {
    Done {
        job_id: String,
        lease_id: u64,
        from: u64,
        to: u64,
        elapsed_ms: u64,
        matches: Vec<Match>,
    },
    Failed {
        job_id: String,
        lease_id: u64,
    },
}

pub(crate) fn valid_packet_range(from: u64, to: u64) -> bool {
    from < to && to <= TOTAL_SEEDS && to - from <= MAX_POOL_PACKET_SEEDS
}

pub(crate) fn execute_packet(
    query_json: &str,
    from: u64,
    to: u64,
    workers: usize,
    cancel: &AtomicBool,
    watchdog: Duration,
) -> Result<(u64, Vec<Match>), ()> {
    if !valid_query_size(query_json) || !valid_packet_range(from, to) {
        return Err(());
    }
    let query = json_query::decode_unvalidated(query_json).map_err(|_| ())?;
    if query.requirements.len() > MAX_REQUIREMENTS || query.validate().is_err() {
        return Err(());
    }
    let plan = QueryPlan::analyze(&query);
    if plan.is_unsatisfiable() {
        return Ok((to, Vec::new()));
    }
    let total = to - from;
    let count = usize::try_from(total.min(workers.max(1) as u64)).unwrap_or(1);
    let deadline = Instant::now() + watchdog;
    let cursor = AtomicU64::new(from);
    let found_total = AtomicUsize::new(0);
    let cap_hit = AtomicBool::new(false);
    let timed_out = AtomicBool::new(false);
    let (mut scanned_to, mut all) = thread::scope(|scope| {
        let handles: Vec<_> = (0..count)
            .map(|_| {
                let (q, p, cursor, found_total, cap_hit, timed_out) =
                    (&query, &plan, &cursor, &found_total, &cap_hit, &timed_out);
                thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let generator = CanonicalMainWorldGenerator::with_challenges(q.challenges);
                        let (mut found, mut max_end, mut batch) = (Vec::new(), from, 16_u64);
                        while !cancel.load(Ordering::Relaxed)
                            && !timed_out.load(Ordering::Relaxed)
                            && !cap_hit.load(Ordering::Relaxed)
                        {
                            if Instant::now() >= deadline {
                                timed_out.store(true, Ordering::Relaxed);
                                return Err(());
                            }
                            let cur = cursor.fetch_add(batch, Ordering::Relaxed);
                            if cur >= to {
                                break;
                            }
                            let next = cur.saturating_add(batch).min(to);
                            let seeds: Vec<_> = (cur..next)
                                .map(DungeonSeed::new)
                                .collect::<Result<_, _>>()
                                .map_err(|_| ())?;
                            let started = Instant::now();
                            let hits = auto_trinkets::search_batch(&generator, q, p, &seeds);
                            if cancel.load(Ordering::Relaxed) {
                                return Err(());
                            }
                            let ms = started.elapsed().as_millis();
                            batch = if ms > 40 {
                                (batch / 2).max(1)
                            } else if ms < 10 {
                                (batch * 2).min(64)
                            } else {
                                batch
                            };
                            let before = found.len();
                            found.extend(hits.into_iter().flatten().map(|hit| Match {
                                code: hit.recipe.seed.to_code(),
                                value: hit.recipe.seed.value(),
                                selected_trinket: hit.recipe.trinket.map(|id| item(id).stable_id),
                            }));
                            let added = found.len() - before;
                            if added > 0
                                && found_total.fetch_add(added, Ordering::Relaxed) + added
                                    >= MAX_PACKET_MATCHES
                            {
                                cap_hit.store(true, Ordering::Relaxed);
                            }
                            max_end = max_end.max(next);
                        }
                        Ok::<_, ()>((max_end, found))
                    })
                    .map_err(|_| timed_out.store(true, Ordering::Relaxed))
            })
            .collect::<Result<_, _>>()?;
        let (mut max_end, mut all) = (from, Vec::new());
        for handle in handles {
            let (end, found) = handle.join().map_err(|_| ())??;
            max_end = max_end.max(end);
            all.extend(found);
        }
        Ok::<_, ()>((max_end, all))
    })?;
    if cancel.load(Ordering::Relaxed) || timed_out.load(Ordering::Relaxed) || scanned_to <= from {
        return Err(());
    }
    all.sort_by_key(|m| m.value);
    if all.len() > MAX_PACKET_MATCHES {
        scanned_to = all[MAX_PACKET_MATCHES - 1].value + 1;
        all.truncate(MAX_PACKET_MATCHES);
    }
    Ok((scanned_to, all))
}

#[cfg(test)]
mod tests;
