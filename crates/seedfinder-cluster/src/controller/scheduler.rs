//! Local CPU slots and connected helpers lease disjoint portions of the same
//! traversal. A dropped slot releases only its unacknowledged suffix.

use super::{
    App, LOCAL,
    search::Run,
    view::{Stats, View},
};
use crate::{
    ranges::{INITIAL_SIZE, Lease, Outcome, Ranges},
    scan::Pool,
    transport::TIMEOUT,
    wire::{Range, Task},
};
use serde_json::{Value, json};
use shpd_seedfinder_core::{results_export::MAX_RESULTS, search::StreamingSearchState as State};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

pub(super) struct Scan {
    run: Arc<Run>,
    pool: Pool,
    local: Stats,
    ranges: Ranges,
    sizes: HashMap<(String, usize), u64>,
}

impl Scan {
    fn new(run: Arc<Run>) -> Self {
        Self {
            pool: Pool::new(run.workers),
            ranges: Ranges::new(run.start, run.len),
            local: Stats::default(),
            sizes: HashMap::new(),
            run,
        }
    }

    /// Calling UI code may have cancelled, disconnected, or started a new
    /// run since the last network event. Stop the old slots before reuse.
    pub fn tick(
        scan: &mut Option<Self>,
        app: &mut App,
        report: Option<(String, Value)>,
    ) -> Vec<Value> {
        let mut out = std::mem::take(&mut app.outbox);
        let view = &mut app.view;
        if scan
            .as_ref()
            .is_some_and(|s| !app.run.as_ref().is_some_and(|r| Arc::ptr_eq(r, &s.run)))
        {
            Self::stop(scan, view, &mut out);
        }
        if let Some(run) = app.run.as_ref() {
            if run.running() {
                let s = scan.get_or_insert_with(|| Self::new(Arc::clone(run)));
                let now = Instant::now();
                if let Some((id, message)) = report {
                    s.accept(view, &id, &message, now, &mut out);
                }
                s.refresh(view, now, &mut out);
            }
            if !run.running() {
                Self::stop(scan, view, &mut out);
                view.finish();
                if !run.draining() {
                    app.run = None;
                }
            }
        }
        out
    }

    fn stop(scan: &mut Option<Self>, view: &View, out: &mut Vec<Value>) {
        if scan.take().is_some() {
            for peer in view.peers.iter().filter(|p| p.online) {
                out.push(json!({"type":"send","id":peer.id,"command":{"type":"stop"}}));
            }
        }
    }

    fn stats<'a>(&'a mut self, view: &'a mut View, id: &str) -> Option<&'a mut Stats> {
        if id == LOCAL {
            Some(&mut self.local)
        } else {
            view.peers
                .iter_mut()
                .find(|p| p.id == id)
                .map(|p| &mut p.stats)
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
        if !self.run.running() {
            return;
        }
        let limit = self.ranges.match_budget(report, MAX_RESULTS - view.matches);
        match self.ranges.commit(id, report, now, limit) {
            Outcome::Stale => {}
            outcome @ (Outcome::Invalid | Outcome::Failed) => {
                if let Some(stats) = self.stats(view, id) {
                    stats.error = Some(if matches!(outcome, Outcome::Invalid) {
                        "Invalid progress"
                    } else {
                        "Scan failed"
                    });
                }
            }
            Outcome::Progress {
                lease,
                tested,
                matches,
            } => {
                let count = matches.len();
                let prefix = self.ranges.prefix();
                if !self.run.record(prefix, tested, matches) {
                    return;
                }
                view.tested += tested;
                view.matches += count;
                if let Some(stats) = self.stats(view, id) {
                    stats.tested += tested;
                    stats.matches += count;
                }
                if id == LOCAL {
                    view.local_tested = self.local.tested;
                    view.local_matches = self.local.matches;
                }
                if view.matches == MAX_RESULTS || prefix == self.run.len {
                    self.run.finish(State::Completed);
                } else if report["to"] != lease.cursor {
                    // The opening block still owns the remaining result slots.
                    // Retire this job before it reports beyond our saved cursor.
                    self.withdraw(&lease, out);
                } else if lease.cursor == lease.end {
                    // Target about two seconds of work per round trip.
                    let elapsed = now.duration_since(lease.started).as_millis().max(1);
                    let estimate = u128::from(lease.end - lease.start) * 2000 / elapsed;
                    let size = u64::try_from(estimate.clamp(8, 16_777_216)).unwrap_or(INITIAL_SIZE);
                    self.sizes.insert((id.to_owned(), lease.slot), size);
                }
            }
        }
    }

    fn refresh(&mut self, view: &mut View, now: Instant, out: &mut Vec<Value>) {
        for _ in 0..self.run.workers * 2 {
            let Some(update) = self.pool.next() else {
                break;
            };
            let Ok(report) = serde_json::from_str(&update.message) else {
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
            .filter(|l| now.duration_since(l.updated) > TIMEOUT)
            .map(|l| l.id.clone())
            .collect();
        for id in expired {
            if let Some(stats) = self.stats(view, &id) {
                stats.error = Some("No progress");
            }
        }
        let mut slots = Vec::new();
        if !view.local {
            self.local.error = None;
        } else if self.local.error.is_none() {
            slots.push((LOCAL.to_owned(), self.run.workers));
        }
        for peer in &mut view.peers {
            if !peer.online || !peer.enabled {
                peer.stats.error = None;
            } else if peer.stats.error.is_none() {
                slots.push((peer.id.clone(), peer.workers));
            }
        }
        self.reconcile(&slots, now, out, MAX_RESULTS - view.matches);
        self.publish(view, now);
    }

    fn withdraw(&mut self, lease: &Lease, out: &mut Vec<Value>) {
        self.ranges.release(lease.job);
        if lease.id == LOCAL {
            self.pool.stop(Some(lease.slot));
        } else {
            out.push(
                json!({"type":"send","id":lease.id,"command":{"type":"stop","slot":lease.slot}}),
            );
        }
    }

    fn reconcile(
        &mut self,
        slots: &[(String, usize)],
        now: Instant,
        out: &mut Vec<Value>,
        available: usize,
    ) {
        let mut busy = HashSet::new();
        let mut withdrawn = Vec::new();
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
            .retain(|(id, slot), _| slots.iter().any(|(key, n)| id == key && slot < n));
        for (id, count) in slots {
            for slot in 0..*count {
                let key = (id.clone(), slot);
                if busy.contains(&key) {
                    continue;
                }
                // Do not clone a large query for every remote slot at once.
                // The next network tick picks up any remaining idle slots.
                if id != LOCAL && (out.len() + 1) * self.run.query.len() > 1024 * 1024 {
                    return;
                }
                if !self.ranges.can_assign(available) {
                    return;
                }
                let size = self.sizes.get(&key).copied().unwrap_or(INITIAL_SIZE);
                let Some(lease) = self.ranges.take(id, slot, size, now) else {
                    return;
                };
                self.assign(&lease, out);
            }
        }
    }

    fn assign(&mut self, lease: &Lease, out: &mut Vec<Value>) {
        if lease.id == LOCAL {
            let task = Task {
                query_json: self.run.query.clone(),
                job: lease.job,
                slot: lease.slot,
                range: Range {
                    start_seed: lease.start,
                    end_seed_exclusive: lease.end,
                },
            };
            if self.pool.start(task).is_err() {
                self.run.finish(State::Failed);
            }
        } else {
            out.push(json!({
                "type":"send","id":lease.id,
                "command":{"type":"scan","slot":lease.slot,"job":lease.job,
                    "queryJson":self.run.query,
                    "range":{"startSeed":lease.start,"endSeedExclusive":lease.end}}
            }));
        }
    }

    fn publish(&mut self, view: &mut View, now: Instant) {
        let mut active = HashMap::new();
        for lease in self.ranges.active() {
            *active.entry(lease.id.as_str()).or_insert(0) += 1;
        }
        view.waiting = active.is_empty();
        self.local.active = active.get(LOCAL).copied().unwrap_or(0);
        self.local.sample(now);
        view.local_rate = self.local.rate;
        view.error = self.local.error;
        view.rate = self.local.rate;
        for peer in &mut view.peers {
            peer.stats.active = active.get(peer.id.as_str()).copied().unwrap_or(0);
            peer.stats.sample(now);
            view.rate += peer.stats.rate;
        }
    }
}
