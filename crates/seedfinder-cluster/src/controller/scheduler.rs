//! Local CPU slots and connected helpers lease disjoint portions of the same
//! traversal. A dropped slot releases only its unacknowledged suffix.

use super::{
    App, LOCAL,
    local_gpu::LocalEngine,
    search::Run,
    view::{Stats, View},
};
use crate::{
    ranges::{INITIAL_SIZE, Lease, MAX_LEASE_DURATION, Outcome, Ranges, next_lease_size},
    transport::TIMEOUT,
};
use serde_json::Value;
use shpd_seedfinder_core::{results_export::MAX_RESULTS, search::StreamingSearchState as State};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

mod pace;

pub(super) struct Scan {
    run: Arc<Run>,
    pool: LocalEngine,
    local: Stats,
    ranges: Ranges,
    sizes: HashMap<(String, usize), u64>,
    quarantined: HashMap<String, &'static str>,
    is_cloud: bool,
    pace: Option<pace::Pace>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.pool.shutdown();
        self.run.end_screener();
    }
}

impl Scan {
    fn new(run: Arc<Run>, is_cloud: bool) -> Self {
        Self {
            pool: LocalEngine::new(&run),
            ranges: Ranges::new(run.start, run.len),
            local: Stats::default(),
            sizes: HashMap::new(),
            quarantined: HashMap::new(),
            is_cloud,
            pace: None,
            run,
        }
    }

    /// Calling UI code may have cancelled, disconnected, or started a new
    /// run since the last network event. Stop the old slots before reuse.
    pub fn tick(
        scan: &mut Option<Self>,
        app: &mut App,
        report: Option<(String, Value)>,
    ) -> (Vec<Value>, Vec<Self>) {
        let mut out = std::mem::take(&mut app.outbox);
        let mut retired = Vec::new();
        let view = &mut app.view;
        if scan
            .as_ref()
            .is_some_and(|s| !app.run.as_ref().is_some_and(|r| Arc::ptr_eq(r, &s.run)))
        {
            retired.extend(Self::stop(scan, view, &mut out));
        }
        if let Some(run) = app.run.as_ref() {
            if run.running() {
                let s = scan.get_or_insert_with(|| Self::new(Arc::clone(run), app.is_cloud));
                let now = Instant::now();
                if let Some((id, message)) = report {
                    s.accept(view, &id, &message, now, &mut out);
                }
                s.refresh(view, now, &mut out);
            }
            if !run.running() {
                if let Some(old) = Self::stop(scan, view, &mut out) {
                    retired.push(old);
                } else {
                    run.end_screener();
                }
                view.finish();
                if !run.draining() {
                    app.run = None;
                }
            }
        }
        (out, retired)
    }

    fn stop(scan: &mut Option<Self>, view: &View, out: &mut Vec<Value>) -> Option<Self> {
        let old = scan.take()?;
        view.stop_peers(out);
        Some(old)
    }

    fn quarantine(
        &mut self,
        view: &mut View,
        id: &str,
        reason: &'static str,
        out: &mut Vec<Value>,
    ) {
        self.quarantined.insert(id.to_owned(), reason);
        view.set_error(id, &mut self.local, reason);
        let active: Vec<_> = self
            .ranges
            .active()
            .filter(|l| l.id == id)
            .cloned()
            .collect();
        for lease in active {
            self.withdraw(&lease, out);
        }
    }

    fn accept(
        &mut self,
        view: &mut View,
        id: &str,
        report: &Value,
        now: Instant,
        out: &mut Vec<Value>,
    ) {
        if !self.run.running() || (id != LOCAL && self.quarantined.contains_key(id)) {
            return;
        }
        if id != LOCAL && self.ranges.exceeds_remote_velocity(id, report, now) {
            self.quarantine(view, id, "Invalid progress", out);
            return;
        }
        let limit = self.ranges.match_budget(report, MAX_RESULTS - view.matches);
        match self.ranges.commit(id, report, now, limit, |r| {
            id == LOCAL || self.run.verify_match(r)
        }) {
            Outcome::Stale => {}
            outcome @ (Outcome::Invalid | Outcome::Failed) => {
                let reason = if matches!(outcome, Outcome::Invalid) {
                    "Invalid progress"
                } else {
                    "Scan failed"
                };
                if id != LOCAL && matches!(outcome, Outcome::Invalid) {
                    self.quarantine(view, id, reason, out);
                } else {
                    view.set_error(id, &mut self.local, reason);
                }
                if id == LOCAL && !view.has_healthy_peer() {
                    self.run.finish(State::Failed);
                }
            }
            Outcome::Progress {
                lease,
                tested,
                matches,
            } => {
                let (count, prefix) = (matches.len(), self.ranges.prefix());
                if !self.run.record(prefix, tested, matches) {
                    return;
                }
                view.record_progress(id, &mut self.local, tested, count);
                if view.matches == MAX_RESULTS || prefix == self.run.len {
                    self.run.finish(State::Completed);
                } else if report["to"] != lease.cursor {
                    self.withdraw(&lease, out);
                } else if lease.cursor == lease.end {
                    let size = next_lease_size(id == LOCAL, self.is_cloud, &lease, now);
                    self.sizes.insert((id.to_owned(), lease.slot), size);
                }
            }
        }
    }

    fn refresh(&mut self, view: &mut View, now: Instant, out: &mut Vec<Value>) {
        for _ in 0..self.run.workers * 2 {
            let Some(message) = self.pool.next() else {
                break;
            };
            let Ok(report) = serde_json::from_str(&message) else {
                self.run.finish(State::Failed);
                return;
            };
            self.accept(view, LOCAL, &report, now, out);
        }
        if !self.run.running() {
            return;
        }
        let expired: Vec<_> = self
            .ranges
            .active()
            .filter_map(|l| {
                let hard = l.id != LOCAL && now.duration_since(l.started) > MAX_LEASE_DURATION;
                (hard || now.duration_since(l.updated) > TIMEOUT).then(|| (l.id.clone(), hard))
            })
            .collect();
        let mut local_expired = false;
        for (id, hard) in expired {
            local_expired |= id == LOCAL;
            if hard {
                self.quarantine(view, &id, "No progress", out);
            } else {
                view.set_error(&id, &mut self.local, "No progress");
            }
        }
        if local_expired && !view.has_healthy_peer() {
            self.run.finish(State::Failed);
            return;
        }
        self.check_pace(now, out);
        let slots = view.ready_slots(
            &mut self.local,
            self.pool.slot_count(self.run.workers),
            &mut self.quarantined,
        );
        self.reconcile(&slots, now, out, MAX_RESULTS - view.matches);
        if self.run.running() {
            self.publish(view, now);
        }
    }

    fn withdraw(&mut self, lease: &Lease, out: &mut Vec<Value>) {
        self.ranges.release(lease.job);
        if lease.id == LOCAL {
            self.pool.stop(Some(lease.slot));
        } else {
            out.push(View::stop_slot(&lease.id, lease.slot));
        }
    }

    fn reconcile(
        &mut self,
        slots: &[(String, usize)],
        now: Instant,
        out: &mut Vec<Value>,
        available: usize,
    ) {
        let (mut busy, mut withdrawn) = (HashSet::new(), Vec::new());
        for lease in self.ranges.active() {
            if slots
                .iter()
                .any(|(id, n)| *id == lease.id && *n > lease.slot)
            {
                busy.insert((lease.id.clone(), lease.slot));
            } else {
                withdrawn.push(lease.clone());
            }
        }
        for lease in withdrawn {
            self.withdraw(&lease, out);
        }
        self.sizes
            .retain(|(id, slot), _| slots.iter().any(|(k, n)| id == k && slot < n));
        for (id, count) in slots {
            for slot in 0..*count {
                let key = (id.clone(), slot);
                if busy.contains(&key) {
                    continue;
                }
                if (id != LOCAL && (out.len() + 1) * self.run.query.len() > 1024 * 1024)
                    || !self.ranges.can_assign(available)
                {
                    return;
                }
                let default_size = if id == LOCAL {
                    self.pool.initial_size()
                } else {
                    INITIAL_SIZE
                };
                let size = self.sizes.get(&key).copied().unwrap_or(default_size);
                let Some(lease) = self.ranges.take(id, slot, size, now) else {
                    return;
                };
                if lease.id != LOCAL {
                    out.push(View::scan_command(&lease, &self.run.query));
                } else if self.pool.start_lease(&self.run.query, &lease).is_err() {
                    self.ranges.release(lease.job);
                    self.run.finish(State::Failed);
                    return;
                }
            }
        }
    }

    fn publish(&mut self, view: &mut View, now: Instant) {
        let mut active = HashMap::new();
        for lease in self.ranges.active() {
            *active.entry(lease.id.as_str()).or_insert(0) += 1;
        }
        view.publish(&active, &mut self.local, now);
    }
}

#[cfg(test)]
mod tests;
