//! One long-lived thread per CPU slot with bounded queues.

use crate::wire::Task;
use serde::Serialize;
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    time::Duration,
};

mod worker;
use worker::scan;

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

struct Assignment {
    task: Task,
    run_id: u64,
}

pub(crate) struct Update {
    slot: usize,
    run_id: u64,
    pub tested: u64,
    pub matches: u64,
    pub message: String,
    last: bool,
}

impl Update {
    fn new(assignment: &Assignment, report: &Report) -> Self {
        let task = &assignment.task;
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
            run_id: assignment.run_id,
            tested,
            matches,
            last,
            message: serde_json::to_string(report).expect("plain JSON report"),
        }
    }
}

pub(crate) const TASK_WATCHDOG: Duration = Duration::from_secs(300);
pub(crate) const LOCAL_FLUSH_INTERVAL: Duration = Duration::from_millis(100);
pub(crate) const CLOUD_FLUSH_INTERVAL: Duration = Duration::from_millis(10_000);

#[derive(Default)]
struct Slot {
    // Only the owner increments run_id. current is zero while idle, including
    // after a stop, and otherwise equals the generation visible to the worker.
    run_id: u64,
    current: Arc<AtomicU64>,
    pending: Arc<Mutex<Option<Assignment>>>,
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
                    let Some(assignment) = pending
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take()
                    else {
                        continue;
                    };
                    let result = std::panic::catch_unwind(|| {
                        scan(
                            &assignment,
                            &current,
                            &output,
                            flush_interval,
                            TASK_WATCHDOG,
                        )
                    });
                    if !matches!(result, Ok(Ok(())))
                        && current.load(Ordering::Relaxed) == assignment.run_id
                    {
                        let report = Report::Failed {
                            job: assignment.task.job,
                        };
                        let _ = output.send(Update::new(&assignment, &report));
                    }
                }
            })
            .map_err(|_| ())?;
        self.wake = Some(wake);
        Ok(())
    }

    fn start(&mut self, task: Task) -> Result<(), ()> {
        let wake = self.wake.as_ref().ok_or(())?;
        let run_id = self.run_id.checked_add(1).ok_or_else(|| self.stop())?;
        self.run_id = run_id;
        self.current.store(run_id, Ordering::Relaxed);
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Assignment { task, run_id });
        // Only wakeups are queued. An outstanding signal will pick up the
        // latest assignment even if several scans were cancelled meanwhile.
        match wake.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => Ok(()),
            Err(TrySendError::Disconnected(())) => {
                self.stop();
                self.wake = None;
                Err(())
            }
        }
    }

    fn stop(&self) {
        self.current.store(0, Ordering::Relaxed);
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = None;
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
    pub(crate) fn mark_active_for_test(&self, slot: usize, run_id: u64) {
        self.slots[slot].current.store(run_id, Ordering::Relaxed);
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
            if slot.current.load(Ordering::Relaxed) == update.run_id {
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
