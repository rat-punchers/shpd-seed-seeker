//! One long-lived thread per CPU slot with bounded queues.

use crate::wire::Task;
use serde::Serialize;
use shpd_seedfinder_core::{
    auto_trinkets, catalog::item, feasibility::QueryPlan, json_query,
    main_world::CanonicalMainWorldGenerator, seed::DungeonSeed,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Match {
    pub code: String,
    pub value: u64,
    pub selected_trinket: Option<&'static str>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Report {
    Progress {
        job: i64,
        from: u64,
        to: u64,
        matches: Vec<Match>,
    },
    Failed {
        job: i64,
    },
}

pub(crate) struct Update {
    slot: usize,
    job: i64,
    pub tested: u64,
    pub matches: u64,
    pub message: String,
    last: bool,
}

impl Update {
    fn new(task: &Task, report: &Report) -> Self {
        let (tested, matches, last) = match report {
            Report::Failed { .. } => (0, 0, true),
            Report::Progress {
                from, to, matches, ..
            } => (
                to - from,
                matches.len() as u64,
                *to == task.range.end_seed_exclusive,
            ),
        };
        Self {
            slot: task.slot,
            job: task.job,
            tested,
            matches,
            last,
            message: serde_json::to_string(report).expect("plain JSON report"),
        }
    }
}

const MAX_QUERY_BYTES: usize = 64 * 1024;
const MAX_REQUIREMENTS: usize = 64;
pub(crate) const TASK_WATCHDOG: Duration = Duration::from_secs(300);
pub(crate) const LOCAL_FLUSH_INTERVAL: Duration = Duration::from_millis(100);
pub(crate) const CLOUD_FLUSH_INTERVAL: Duration = Duration::from_millis(2_000);

fn scan(
    task: &Task,
    current: &AtomicI64,
    output: &SyncSender<Update>,
    flush_interval: Duration,
    watchdog: Duration,
) -> Result<(), ()> {
    let cancelled = || current.load(Ordering::Relaxed) != task.job;
    if cancelled() {
        return Ok(());
    }
    if task.query_json.len() > MAX_QUERY_BYTES {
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
            let _ = output.send(Update::new(task, &report));
        }
        return Ok(());
    }
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let deadline = Instant::now() + watchdog;
    let mut to = from;
    let mut matches = Vec::new();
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
        matches.extend(results.into_iter().flatten().map(|result| Match {
            code: result.recipe.seed.to_code(),
            value: result.recipe.seed.value(),
            selected_trinket: result.recipe.trinket.map(|id| item(id).stable_id),
        }));
        to = next;
        if to == end || matches.len() >= 512 || sent.elapsed() >= flush_interval {
            let report = Report::Progress {
                job: task.job,
                from,
                to,
                matches: std::mem::take(&mut matches),
            };
            if output.send(Update::new(task, &report)).is_err() {
                break;
            }
            from = to;
            sent = Instant::now();
        }
    }
    Ok(())
}

#[derive(Default)]
struct Slot {
    current: Arc<AtomicI64>,
    pending: Arc<Mutex<Option<Task>>>,
    wake: Option<SyncSender<()>>,
}

impl Slot {
    fn open(&mut self, output: SyncSender<Update>, flush_interval: Duration) -> Result<(), ()> {
        let (wake, signals) = mpsc::sync_channel(1);
        let current = Arc::clone(&self.current);
        let pending = Arc::clone(&self.pending);
        std::thread::Builder::new()
            .name("seed-helper".into())
            .spawn(move || {
                for () in signals {
                    let Some(task) = pending.lock().unwrap().take() else {
                        continue;
                    };
                    let result = std::panic::catch_unwind(|| {
                        scan(&task, &current, &output, flush_interval, TASK_WATCHDOG)
                    });
                    if !matches!(result, Ok(Ok(()))) && current.load(Ordering::Relaxed) == task.job
                    {
                        let _ = output.send(Update::new(&task, &Report::Failed { job: task.job }));
                    }
                }
            })
            .map_err(|_| ())?;
        self.wake = Some(wake);
        Ok(())
    }

    fn start(&self, task: Task) -> Result<(), ()> {
        let wake = self.wake.as_ref().ok_or(())?;
        self.current.store(task.job, Ordering::Relaxed);
        *self.pending.lock().unwrap() = Some(task);
        // Only wakeups are queued. An outstanding signal will pick up the
        // latest assignment even if several scans were cancelled meanwhile.
        match wake.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => Ok(()),
            Err(TrySendError::Disconnected(())) => {
                self.stop();
                Err(())
            }
        }
    }

    fn stop(&self) {
        self.current.store(0, Ordering::Relaxed);
        *self.pending.lock().unwrap() = None;
    }
}

pub(crate) struct Pool {
    slots: Vec<Slot>,
    reports: Receiver<Update>,
    output: SyncSender<Update>,
    flush_interval: Duration,
}

impl Pool {
    pub fn new(capacity: usize) -> Self {
        Self::with_flush_interval(capacity, LOCAL_FLUSH_INTERVAL)
    }

    pub fn with_flush_interval(capacity: usize, flush_interval: Duration) -> Self {
        let (output, reports) = mpsc::sync_channel(2 * capacity);
        Self {
            slots: (0..capacity).map(|_| Slot::default()).collect(),
            reports,
            output,
            flush_interval,
        }
    }

    pub fn active(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| s.current.load(Ordering::Relaxed) != 0)
            .count()
    }

    #[cfg(test)]
    pub(crate) fn mark_active_for_test(&self, slot: usize, job: i64) {
        self.slots[slot].current.store(job, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn disconnect_slot_for_test(&mut self, slot: usize) {
        let (wake, signals) = mpsc::sync_channel(1);
        drop(signals);
        self.slots[slot].wake = Some(wake);
    }

    pub fn start(&mut self, task: Task) -> Result<(), ()> {
        let slot = self.slots.get_mut(task.slot).ok_or(())?;
        if slot.wake.is_none() {
            slot.open(self.output.clone(), self.flush_interval)?;
        }
        slot.start(task)
    }

    pub fn stop(&self, slot: Option<usize>) {
        match slot {
            Some(index) => {
                if let Some(slot) = self.slots.get(index) {
                    slot.stop();
                }
            }
            None => self.limit(0),
        }
    }

    pub fn limit(&self, workers: usize) {
        self.slots.iter().skip(workers).for_each(Slot::stop);
    }

    pub fn next(&self) -> Option<Update> {
        while let Ok(update) = self.reports.try_recv() {
            let slot = &self.slots[update.slot];
            if slot.current.load(Ordering::Relaxed) == update.job {
                if update.last {
                    slot.stop();
                }
                return Some(update);
            }
        }
        None
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.stop(None);
    }
}

#[cfg(test)]
mod tests;
