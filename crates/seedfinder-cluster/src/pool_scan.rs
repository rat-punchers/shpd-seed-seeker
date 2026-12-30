//! Bounded multi-threaded packet execution for the native Seed Guild volunteer.

use crate::scan::Match;
use shpd_seedfinder_core::{
    auto_trinkets,
    catalog::item,
    feasibility::QueryPlan,
    json_query,
    main_world::CanonicalMainWorldGenerator,
    seed::{DungeonSeed, TOTAL_SEEDS},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) const MAX_QUERY_BYTES: usize = 64 * 1024;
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

type PendingPacket = (String, u64, u64, u64, String, Arc<AtomicBool>);

/// Coordinator thread running at most one packet at a time across scoped workers.
pub(crate) struct PacketRunner {
    pending: Arc<Mutex<Option<PendingPacket>>>,
    wake: Option<SyncSender<()>>,
    outcomes: Receiver<PacketOutcome>,
    worker: Option<JoinHandle<()>>,
    active: Option<(String, u64, Arc<AtomicBool>)>,
}

impl PacketRunner {
    pub(crate) fn new(workers: usize) -> Self {
        let pending: Arc<Mutex<Option<PendingPacket>>> = Arc::new(Mutex::new(None));
        let (wake, signals) = mpsc::sync_channel::<()>(1);
        let (tx, rx) = mpsc::sync_channel::<PacketOutcome>(2);
        let shared = Arc::clone(&pending);
        let worker = thread::Builder::new()
            .name("seed-pool-runner".into())
            .spawn(move || {
                for () in signals {
                    while let Some((job_id, lease_id, from, to, query_json, cancel)) =
                        shared.lock().unwrap_or_else(PoisonError::into_inner).take()
                    {
                        let started = Instant::now();
                        let run = || {
                            execute_packet(&query_json, from, to, workers, &cancel, PACKET_WATCHDOG)
                        };
                        let res = catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(()));
                        let elapsed_ms = u64::try_from(started.elapsed().as_millis())
                            .unwrap_or(u64::MAX)
                            .max(1);
                        let outcome = match res {
                            Ok((to, matches)) => PacketOutcome::Done {
                                job_id,
                                lease_id,
                                from,
                                to,
                                elapsed_ms,
                                matches,
                            },
                            Err(()) => PacketOutcome::Failed { job_id, lease_id },
                        };
                        if !cancel.load(Ordering::Relaxed) && tx.send(outcome).is_err() {
                            return;
                        }
                    }
                }
            })
            .expect("spawn pool packet runner");
        Self {
            pending,
            wake: Some(wake),
            outcomes: rx,
            worker: Some(worker),
            active: None,
        }
    }

    pub(crate) fn active_job_id(&self) -> Option<&str> {
        self.active.as_ref().map(|(id, _, _)| id.as_str())
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn start(
        &mut self,
        job_id: String,
        lease_id: u64,
        from: u64,
        to: u64,
        query_json: String,
    ) {
        self.cancel_all();
        let cancel = Arc::new(AtomicBool::new(false));
        self.active = Some((job_id.clone(), lease_id, Arc::clone(&cancel)));
        let pkt = (job_id, lease_id, from, to, query_json, cancel);
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(pkt);
        if self
            .wake
            .as_ref()
            .is_some_and(|w| matches!(w.try_send(()), Err(TrySendError::Disconnected(()))))
        {
            self.active = None;
        }
    }

    pub(crate) fn cancel_job(&mut self, job_id: &str) {
        if self.active_job_id() == Some(job_id) {
            self.cancel_all();
        }
    }

    pub(crate) fn cancel_all(&mut self) {
        if let Some((_, _, cancel)) = self.active.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) fn try_recv(&mut self) -> Option<PacketOutcome> {
        while let Ok(outcome) = self.outcomes.try_recv() {
            let (jid, lid) = match &outcome {
                PacketOutcome::Done {
                    job_id, lease_id, ..
                }
                | PacketOutcome::Failed { job_id, lease_id } => (job_id.as_str(), *lease_id),
            };
            if self
                .active
                .as_ref()
                .is_some_and(|(id, l, _)| id == jid && *l == lid)
            {
                self.active = None;
                return Some(outcome);
            }
        }
        None
    }
}

impl Drop for PacketRunner {
    fn drop(&mut self) {
        self.cancel_all();
        self.wake.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) fn execute_packet(
    query_json: &str,
    from: u64,
    to: u64,
    workers: usize,
    cancel: &AtomicBool,
    watchdog: Duration,
) -> Result<(u64, Vec<Match>), ()> {
    if query_json.len() > MAX_QUERY_BYTES
        || from >= to
        || to > TOTAL_SEEDS
        || to - from > MAX_POOL_PACKET_SEEDS
    {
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
                scope.spawn(move || {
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
            })
            .collect();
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
