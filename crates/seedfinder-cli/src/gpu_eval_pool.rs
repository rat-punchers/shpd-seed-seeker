//! Persistent scoped worker pool for [`super::VerifyContext`] so OS threads
//! and `thread_local!` `Tier1Pool` scratch buffers are created once per search.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use shpd_seedfinder_core::search::WorldGenerator;
use shpd_seedfinder_core::seed::DungeonSeed;

use super::VerifyContext;

#[derive(Clone)]
pub(super) enum PoolJob {
    Survivors {
        base_seed: u64,
        survivors: Arc<Vec<u32>>,
        wave_start: usize,
        wave_end: usize,
        chunk: usize,
    },
    Range {
        base_seed: u64,
        len: usize,
        chunk: usize,
    },
}

impl PoolJob {
    const fn chunk(&self) -> usize {
        match *self {
            Self::Survivors { chunk, .. } | Self::Range { chunk, .. } => chunk,
        }
    }
}

struct PoolState {
    generation: u64,
    job: Option<PoolJob>,
    remaining: usize,
    shutdown: bool,
    /// A worker thread died, so no later job could ever complete.
    panicked: bool,
}

struct PoolShared {
    state: Mutex<PoolState>,
    cv_work: Condvar,
    cv_done: Condvar,
    cursor: AtomicUsize,
    hits: Mutex<Vec<DungeonSeed>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct ShutdownGuard<'a>(&'a PoolShared);

impl Drop for ShutdownGuard<'_> {
    fn drop(&mut self) {
        let mut st = lock(&self.0.state);
        st.shutdown = true;
        st.job = None;
        self.0.cv_work.notify_all();
    }
}

struct WorkerDoneGuard<'a>(&'a PoolShared);

impl Drop for WorkerDoneGuard<'_> {
    fn drop(&mut self) {
        let mut st = lock(&self.0.state);
        st.panicked |= std::thread::panicking();
        st.remaining = st.remaining.saturating_sub(1);
        if st.remaining == 0 {
            self.0.cv_done.notify_one();
        }
    }
}

/// Persistent scoped worker pool borrowing [`VerifyContext`] for one search.
pub(crate) struct VerifyPool<'pool, 'a, G: WorldGenerator> {
    pub(super) ctx: &'pool VerifyContext<'a, G>,
    shared: Option<&'pool PoolShared>,
    bg_threads: usize,
}

impl<'a, G: WorldGenerator> VerifyContext<'a, G> {
    /// Runs `f` with a persistent scoped worker pool reusing OS threads and
    /// `thread_local!` `Tier1Pool` scratch buffers across all batches and waves.
    pub(crate) fn with_pool<R>(&self, f: impl FnOnce(&VerifyPool<'_, 'a, G>) -> R) -> R {
        let bg_threads = self.workers.get().saturating_sub(1);
        if bg_threads == 0 {
            let pool = VerifyPool {
                ctx: self,
                shared: None,
                bg_threads: 0,
            };
            return f(&pool);
        }
        let shared = PoolShared {
            state: Mutex::new(PoolState {
                generation: 0,
                job: None,
                remaining: 0,
                shutdown: false,
                panicked: false,
            }),
            cv_work: Condvar::new(),
            cv_done: Condvar::new(),
            cursor: AtomicUsize::new(0),
            hits: Mutex::new(Vec::new()),
        };
        std::thread::scope(|scope| {
            for _ in 0..bg_threads {
                let shared = &shared;
                scope.spawn(move || self.worker_loop(shared));
            }
            let _shutdown = ShutdownGuard(&shared);
            let pool = VerifyPool {
                ctx: self,
                shared: Some(&shared),
                bg_threads,
            };
            f(&pool)
        })
    }

    fn worker_loop(&self, shared: &PoolShared) {
        let mut seen_gen = 0_u64;
        let mut seeds = Vec::with_capacity(32);
        let mut local_hits = Vec::new();
        loop {
            let job = {
                let mut st = lock(&shared.state);
                while !st.shutdown && st.generation == seen_gen {
                    st = shared
                        .cv_work
                        .wait(st)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                if st.shutdown {
                    return;
                }
                seen_gen = st.generation;
                st.job.clone()
            };
            let _done = WorkerDoneGuard(shared);
            if let Some(job) = job {
                local_hits.clear();
                self.run_job(&job, &shared.cursor, &mut seeds, &mut local_hits);
                if !local_hits.is_empty() {
                    lock(&shared.hits).append(&mut local_hits);
                }
            }
        }
    }

    fn run_job(
        &self,
        job: &PoolJob,
        cursor: &AtomicUsize,
        seeds: &mut Vec<DungeonSeed>,
        hits: &mut Vec<DungeonSeed>,
    ) {
        match job {
            PoolJob::Survivors {
                base_seed,
                survivors,
                wave_start,
                wave_end,
                chunk,
            } => {
                let wave = &survivors[*wave_start..*wave_end];
                while !self.progress.is_cancelled() {
                    let start = cursor.fetch_add(*chunk, Ordering::Relaxed);
                    if start >= wave.len() {
                        break;
                    }
                    let end = (start + *chunk).min(wave.len());
                    self.eval_slice(*base_seed, &wave[start..end], seeds, hits);
                }
            }
            PoolJob::Range {
                base_seed,
                len,
                chunk,
            } => {
                while !self.progress.is_cancelled() {
                    let start = cursor.fetch_add(*chunk, Ordering::Relaxed);
                    if start >= *len {
                        break;
                    }
                    let end = (start + *chunk).min(*len);
                    let s = base_seed + start as u64;
                    let e = base_seed + end as u64;
                    self.generator
                        .for_each_gated(s, e, self.gen_depth, self.plan, |world| {
                            if let Some(world) = world
                                && self.query.matches(&world)
                            {
                                hits.push(world.seed);
                            }
                            true
                        });
                }
            }
        }
    }

    fn eval_slice(
        &self,
        base_seed: u64,
        offsets: &[u32],
        seeds: &mut Vec<DungeonSeed>,
        out: &mut Vec<DungeonSeed>,
    ) {
        seeds.clear();
        seeds.extend(offsets.iter().map(|&off| {
            DungeonSeed::new(base_seed + u64::from(off)).expect("valid survivor seed")
        }));
        for world in self
            .generator
            .generate_batch_gated(seeds, self.gen_depth, self.plan)
            .into_iter()
            .flatten()
        {
            if self.query.matches(&world) {
                out.push(world.seed);
            }
        }
    }
}

impl<G: WorldGenerator> VerifyPool<'_, '_, G> {
    pub(super) fn dispatch(&self, job: &PoolJob, total_len: usize) -> (Vec<DungeonSeed>, usize) {
        let active_threads = (self.bg_threads + 1).min(total_len.div_ceil(job.chunk()));
        let Some(shared) = self.shared.filter(|_| active_threads > 1) else {
            let mut seeds = Vec::with_capacity(job.chunk());
            let mut hits = Vec::new();
            let cursor = AtomicUsize::new(0);
            self.ctx.run_job(job, &cursor, &mut seeds, &mut hits);
            return (hits, cursor.load(Ordering::Relaxed).min(total_len));
        };
        shared.cursor.store(0, Ordering::Release);
        lock(&shared.hits).clear();
        {
            let mut st = lock(&shared.state);
            st.remaining = self.bg_threads;
            st.job = Some(job.clone());
            st.generation = st.generation.wrapping_add(1);
            shared.cv_work.notify_all();
        }
        let mut seeds = Vec::with_capacity(job.chunk());
        let mut hits = Vec::new();
        self.ctx.run_job(job, &shared.cursor, &mut seeds, &mut hits);
        {
            let mut st = lock(&shared.state);
            while st.remaining > 0 {
                st = shared
                    .cv_done
                    .wait(st)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            st.job = None;
            // The worker's seeds went unchecked, and it is missing from the
            // next job's count. Unwind, as joining a per-wave thread would.
            assert!(!st.panicked, "a GPU verification worker panicked");
        }
        hits.append(&mut *lock(&shared.hits));
        let done = shared.cursor.load(Ordering::Acquire).min(total_len);
        (hits, done)
    }
}

#[cfg(test)]
#[path = "gpu_eval_pool_tests.rs"]
mod tests;
