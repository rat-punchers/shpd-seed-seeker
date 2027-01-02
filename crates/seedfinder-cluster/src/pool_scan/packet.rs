//! Shares one packet between CPU workers, with the GPU screening ahead of them.

use super::MAX_PACKET_MATCHES;
use crate::{scan::Match, screening::QueryGpu};
use shpd_seedfinder_core::{
    auto_trinkets, catalog::item, feasibility::QueryPlan, main_world::CanonicalMainWorldGenerator,
    query::SearchQuery, seed::DungeonSeed,
};
use std::{
    collections::VecDeque,
    ops::Range,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_BATCH: usize = 256;
/// The next window is screened while each worker still has a batch this large.
const READY_PER_WORKER: usize = 64;

enum Claim {
    Scan(Range<u64>),
    Check(Vec<u64>),
    Screen { start: u64, count: u32 },
    Wait,
    Done,
}

struct State {
    /// Everything before this was claimed, in order, and is being finished.
    cursor: u64,
    survivors: VecDeque<u64>,
    /// Windows the GPU gave up on.
    unscreened: VecDeque<Range<u64>>,
    screening: bool,
    found: Vec<Match>,
    /// The last seed worth reporting, once there are enough matches.
    cutoff: Option<u64>,
    /// Claimed seeds after the cutoff were dropped without being checked.
    skipped: bool,
    failed: bool,
}

pub(super) struct Packet<'a> {
    from: u64,
    to: u64,
    workers: usize,
    gpu: Option<Arc<QueryGpu>>,
    cancel: &'a AtomicBool,
    deadline: Instant,
    state: Mutex<State>,
    changed: Condvar,
}

impl State {
    fn add(&mut self, mut matches: Vec<Match>) {
        if matches.is_empty() {
            return;
        }
        self.found.append(&mut matches);
        if self.found.len() >= MAX_PACKET_MATCHES {
            self.found.sort_by_key(|m| m.value);
            self.cutoff = Some(self.found[MAX_PACKET_MATCHES - 1].value);
        }
    }

    /// Takes claimed work first: it comes before anything at the cursor.
    fn take(&mut self, batch: usize) -> Option<Claim> {
        // Only seeds before the cutoff can still change the report.
        let cutoff = self.cutoff.unwrap_or(u64::MAX);
        let waiting = self.unscreened.len();
        self.unscreened.retain(|range| range.start < cutoff);
        self.skipped |= self.unscreened.len() < waiting;
        if let Some(range) = self.unscreened.front_mut() {
            let end = (range.start + batch as u64).min(range.end);
            let part = range.start..end;
            range.start = end;
            if range.is_empty() {
                self.unscreened.pop_front();
            }
            return Some(Claim::Scan(part));
        }
        if self.survivors.front().is_some_and(|seed| *seed > cutoff) {
            self.survivors.clear();
            self.skipped = true;
        }
        let count = batch.min(self.survivors.len());
        (count > 0).then(|| Claim::Check(self.survivors.drain(..count).collect()))
    }
}

impl<'a> Packet<'a> {
    pub fn new(
        range: Range<u64>,
        workers: usize,
        gpu: Option<Arc<QueryGpu>>,
        cancel: &'a AtomicBool,
        deadline: Instant,
    ) -> Self {
        Self {
            from: range.start,
            to: range.end,
            workers,
            gpu,
            cancel,
            deadline,
            state: Mutex::new(State {
                cursor: range.start,
                survivors: VecDeque::new(),
                unscreened: VecDeque::new(),
                screening: false,
                found: Vec::new(),
                cutoff: None,
                skipped: false,
                failed: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn fail(&self) {
        self.lock().failed = true;
        self.changed.notify_all();
    }

    fn claim(&self, plain: usize, screened: usize) -> Claim {
        let mut state = self.lock();
        if state.failed {
            return Claim::Done;
        }
        let open = state.cutoff.is_none() && state.cursor < self.to;
        if open
            && !state.screening
            && state.survivors.len() < READY_PER_WORKER * self.workers
            && let Some(gpu) = &self.gpu
            && let Some(count) = gpu.window(self.to - state.cursor)
        {
            let start = state.cursor;
            state.cursor += u64::from(count);
            state.screening = true;
            return Claim::Screen { start, count };
        }
        let batch = if state.unscreened.is_empty() {
            screened
        } else {
            plain
        };
        if let Some(claim) = state.take(batch) {
            return claim;
        }
        if open {
            let start = state.cursor;
            state.cursor = (start + plain as u64).min(self.to);
            return Claim::Scan(start..state.cursor);
        }
        if state.screening {
            // Its survivors are still to come. The timeout notices a stop.
            drop(self.changed.wait_timeout(state, Duration::from_millis(5)));
            return Claim::Wait;
        }
        Claim::Done
    }

    fn screen(&self, start: u64, count: u32) {
        let offsets = self
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.screen(start, count, self.cancel));
        let mut state = self.lock();
        match offsets {
            Some(offsets) => state
                .survivors
                .extend(offsets.into_iter().map(|offset| start + u64::from(offset))),
            None => state.unscreened.push_back(start..start + u64::from(count)),
        }
        state.screening = false;
        drop(state);
        self.changed.notify_all();
    }

    pub fn work(&self, query: &SearchQuery, plan: &QueryPlan) -> Result<(), ()> {
        let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
        // A survivor costs far more than an average seed.
        let (mut batch_size, mut screened_size) = (16, 16);
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(());
            }
            if Instant::now() >= self.deadline {
                self.fail();
                return Err(());
            }
            let (seeds, batch) = match self.claim(batch_size, screened_size) {
                Claim::Scan(range) => (range.collect::<Vec<_>>(), &mut batch_size),
                Claim::Check(seeds) => (seeds, &mut screened_size),
                Claim::Screen { start, count } => {
                    self.screen(start, count);
                    continue;
                }
                Claim::Wait => continue,
                Claim::Done => return Ok(()),
            };
            let seeds: Vec<_> = seeds
                .into_iter()
                .map(DungeonSeed::new)
                .collect::<Result<_, _>>()
                .map_err(|_| self.fail())?;
            let started = Instant::now();
            let hits = auto_trinkets::search_batch(&generator, query, plan, &seeds);
            match started.elapsed().as_millis() {
                0..10 => *batch = (*batch * 2).min(MAX_BATCH),
                41.. => *batch = (*batch / 2).max(1),
                _ => {}
            }
            let matches = hits
                .into_iter()
                .flatten()
                .map(|hit| Match {
                    code: hit.recipe.seed.to_code(),
                    value: hit.recipe.seed.value(),
                    selected_trinket: hit.recipe.trinket.map(|id| item(id).stable_id),
                })
                .collect::<Vec<_>>();
            if !matches.is_empty() {
                self.lock().add(matches);
            }
        }
    }

    /// The end of the scanned prefix and its matches, in seed order.
    pub fn finish(self) -> Result<(u64, Vec<Match>), ()> {
        let state = self
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        if self.cancel.load(Ordering::Relaxed) || state.failed || state.cursor <= self.from {
            return Err(());
        }
        let mut found = state.found;
        found.sort_by_key(|m| m.value);
        match state.cutoff {
            Some(cutoff) if state.skipped || found.len() > MAX_PACKET_MATCHES => {
                found.truncate(MAX_PACKET_MATCHES);
                Ok((cutoff + 1, found))
            }
            _ => Ok((state.cursor, found)),
        }
    }
}
