//! A GPU whose setup and failures the tests control.

use super::{QUERY, Screening, WINDOW};
use shpd_seedfinder_core::{
    feasibility::QueryPlan,
    flat_abi::FlatSeedBatchHeader,
    json_query,
    search::{FloorGate as _, ScreenOutcome, Screener},
};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fault {
    None,
    /// Every dispatch after the sample fails.
    Lost,
    /// A dispatch returns only once it is stopped.
    Hung,
}

/// A GPU that takes as long to set up as `opened` stays false.
pub(super) struct Mock {
    plan: QueryPlan,
    pub(super) fault: Fault,
    pub(super) opened: Mutex<bool>,
    pub(super) changed: Condvar,
    pub(super) accepted: AtomicBool,
    pub(super) off: AtomicBool,
    pub(super) setups: AtomicUsize,
    pub(super) aborted: AtomicUsize,
    pub(super) batches: AtomicUsize,
}

impl Mock {
    pub(super) fn new(fault: Fault, opened: bool) -> Arc<Self> {
        Self::with_query(QUERY, fault, opened)
    }

    pub(super) fn with_query(query: &str, fault: Fault, opened: bool) -> Arc<Self> {
        let query = json_query::decode(query).unwrap();
        Arc::new(Self {
            plan: QueryPlan::analyze(&query),
            fault,
            opened: Mutex::new(opened),
            changed: Condvar::new(),
            accepted: AtomicBool::new(false),
            off: AtomicBool::new(false),
            setups: AtomicUsize::new(0),
            aborted: AtomicUsize::new(0),
            batches: AtomicUsize::new(0),
        })
    }

    pub(super) fn open(&self) {
        *self.opened.lock().unwrap() = true;
        self.changed.notify_all();
    }

    pub(super) fn screening(self: &Arc<Self>, workers: usize) -> Screening {
        let mock = Arc::clone(self);
        Screening::with_factory(workers, move |_, _| {
            Some(Arc::clone(&mock) as Arc<dyn Screener>)
        })
    }
}

impl Screener for Mock {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        self.setups.fetch_add(1, Ordering::SeqCst);
        let mut opened = self.opened.lock().unwrap();
        while !*opened || self.off.load(Ordering::SeqCst) {
            if stop.load(Ordering::SeqCst) {
                self.aborted.fetch_add(1, Ordering::SeqCst);
                return None;
            }
            opened = self.changed.wait(opened).unwrap();
        }
        Some(WINDOW)
    }

    fn ready_window_size(&self) -> Option<u32> {
        (self.accepted.load(Ordering::SeqCst) && !self.off.load(Ordering::SeqCst)).then_some(WINDOW)
    }

    fn screen_window(&self, start: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        if self.accepted.swap(true, Ordering::SeqCst) {
            self.batches.fetch_add(1, Ordering::SeqCst);
            match self.fault {
                Fault::None => {}
                Fault::Lost => return ScreenOutcome::Fallback,
                Fault::Hung => {
                    let mut guard = self.opened.lock().unwrap();
                    while !stop.load(Ordering::SeqCst) {
                        guard = self.changed.wait(guard).unwrap();
                    }
                    return ScreenOutcome::Fallback;
                }
            }
        }
        let header = FlatSeedBatchHeader::new(
            start,
            count,
            0,
            u32::from(self.plan.generation_depth()),
            self.plan.wants_vault_treasure(),
        );
        let mut offsets = Vec::new();
        let _ = header.eval_preflight_cpu(&self.plan.compile_flat_preflight(), &mut offsets);
        ScreenOutcome::Screened(offsets)
    }

    fn wake(&self) {
        drop(self.opened.lock().unwrap());
        self.changed.notify_all();
    }
}
