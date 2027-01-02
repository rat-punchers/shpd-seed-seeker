//! GPU screening for work assigned by another device.
//!
//! Leases and packets are short, often shorter than compiling a shader. Each
//! recent query therefore keeps its own setup thread and screener here, out of
//! reach of whatever stops a single lease. Workers ask between CPU batches
//! whether the GPU is ready and never wait for its setup.

use shpd_seedfinder_core::{
    query::SearchQuery,
    search::{ScreenOutcome, Screener},
    seed::TOTAL_SEEDS,
};
use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// Creates a screener for a query and worker count, or `None` if the GPU
/// cannot check any part of the query.
pub type ScreenerFactory = fn(&SearchQuery, usize) -> Option<Arc<dyn Screener>>;

/// The session crate owns the GPU and depends on this crate, so it registers
/// itself here when the GPU is configured.
static FACTORY: OnceLock<ScreenerFactory> = OnceLock::new();

/// Lets helpers of this process screen seeds on the GPU. Later calls are ignored.
pub fn set_helper_screener(factory: ScreenerFactory) {
    let _ = FACTORY.set(factory);
}

/// The screener this process would use to help with `query`, if any.
#[must_use]
pub fn helper_screener(query: &SearchQuery, workers: usize) -> Option<Arc<dyn Screener>> {
    FACTORY.get().and_then(|create| create(query, workers))
}

/// Guild packets alternate between searches. Evicting one only costs its
/// setup thread: compiled pipelines stay with the process-wide GPU.
const MAX_QUERIES: usize = 16;
/// Dispatches waiting for the shared GPU. Further workers scan on the CPU
/// meanwhile, which also keeps the queue far below the batch timeout.
const MAX_QUEUED: usize = 4;
/// Below this, a dispatch costs more than it saves.
const MIN_WINDOW: u64 = 256;

type Factory = Box<dyn Fn(&SearchQuery, usize) -> Option<Arc<dyn Screener>> + Send + Sync>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Entry {
    query_json: String,
    workers: usize,
    gpu: Option<Arc<QueryGpu>>,
}

/// The screeners of one helper pool, shared by all of its workers.
pub(crate) struct Screening {
    factory: Factory,
    workers: AtomicUsize,
    entries: Mutex<VecDeque<Entry>>,
}

impl Screening {
    /// Uses the GPU of this process as soon as it is configured.
    pub fn new(workers: usize) -> Self {
        Self::with_factory(workers, helper_screener)
    }

    pub fn with_factory(
        workers: usize,
        factory: impl Fn(&SearchQuery, usize) -> Option<Arc<dyn Screener>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            factory: Box::new(factory),
            workers: AtomicUsize::new(workers.max(1)),
            entries: Mutex::default(),
        }
    }

    /// CPU workers sharing the GPU. They decide whether it is worth using.
    pub fn set_workers(&self, workers: usize) {
        self.workers.store(workers.max(1), Ordering::Relaxed);
    }

    /// The screener for a query, which starts warming up on first use.
    /// `sample` is where the query's share of surviving seeds is measured.
    pub fn open(
        &self,
        query_json: &str,
        query: &SearchQuery,
        sample: u64,
    ) -> Option<Arc<QueryGpu>> {
        let workers = self.workers.load(Ordering::Relaxed);
        let mut entries = lock(&self.entries);
        let found = entries
            .iter()
            .position(|e| e.workers == workers && e.query_json == query_json)
            .and_then(|i| entries.remove(i));
        let entry = found.unwrap_or_else(|| Entry {
            query_json: query_json.to_owned(),
            workers,
            gpu: (self.factory)(query, workers)
                .and_then(|screener| QueryGpu::start(screener, sample)),
        });
        let gpu = entry.gpu.clone();
        entries.push_back(entry);
        if entries.len() > MAX_QUERIES
            && let Some(Entry { gpu: Some(old), .. }) = entries.pop_front()
        {
            old.close();
        }
        gpu
    }

    /// Lets dispatches notice that their lease or packet was stopped.
    pub fn wake(&self) {
        for gpu in lock(&self.entries).iter().filter_map(|e| e.gpu.as_ref()) {
            if gpu.queued.load(Ordering::SeqCst) > 0 {
                gpu.screener.wake();
            }
        }
    }
}

impl Drop for Screening {
    fn drop(&mut self) {
        for gpu in lock(&self.entries).drain(..).filter_map(|e| e.gpu) {
            gpu.close();
        }
    }
}

/// One query's screener and the thread that sets it up.
pub(crate) struct QueryGpu {
    screener: Arc<dyn Screener>,
    /// Ends setup. Only [`Self::close`] sets it, never a finished lease.
    closed: AtomicBool,
    wanted: Mutex<bool>,
    changed: Condvar,
    queued: AtomicUsize,
}

impl QueryGpu {
    fn start(screener: Arc<dyn Screener>, sample: u64) -> Option<Arc<Self>> {
        let gpu = Arc::new(Self {
            screener,
            closed: AtomicBool::new(false),
            wanted: Mutex::new(false),
            changed: Condvar::new(),
            queued: AtomicUsize::new(0),
        });
        let shared = Arc::clone(&gpu);
        std::thread::Builder::new()
            .name("seed-helper-gpu".into())
            .spawn(move || {
                let _ = catch_unwind(AssertUnwindSafe(|| shared.keep_ready(sample)));
                let _ = catch_unwind(AssertUnwindSafe(|| shared.screener.on_search_end()));
            })
            .ok()?;
        Some(gpu)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.screener.wake();
        self.request();
    }

    fn request(&self) {
        *lock(&self.wanted) = true;
        self.changed.notify_one();
    }

    /// Sets the GPU up, then again whenever a worker finds it not ready. While
    /// the GPU is off or no faster, this waits inside the screener.
    fn keep_ready(&self, sample: u64) {
        let mut sampled = false;
        while !self.closed.load(Ordering::SeqCst) {
            let Some(size) = self.screener.next_window_size(&self.closed) else {
                continue;
            };
            // Measure the gain on a full window, as a direct search does. The
            // first leases are far too small to judge it.
            if !sampled && self.screener.ready_window_size().is_none() {
                let start = sample.min(TOTAL_SEEDS - u64::from(size));
                let outcome = self.screener.screen_window(start, size, &self.closed);
                if matches!(outcome, ScreenOutcome::Screened(_)) {
                    sampled = true;
                    continue;
                }
            }
            let mut wanted = lock(&self.wanted);
            while !std::mem::take(&mut *wanted) {
                wanted = self
                    .changed
                    .wait(wanted)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// How many of the next `remaining` seeds to screen now, or `None` to
    /// scan a batch on the CPU instead. Never waits.
    pub fn window(&self, remaining: u64) -> Option<u32> {
        if remaining < MIN_WINDOW || self.queued.load(Ordering::SeqCst) >= MAX_QUEUED {
            return None;
        }
        let Some(size) = self.screener.ready_window_size() else {
            self.request();
            return None;
        };
        Some(
            size.max(1)
                .min(u32::try_from(remaining).unwrap_or(u32::MAX)),
        )
    }

    /// Ascending offsets from `start` that the CPU still has to check, or
    /// `None` if the CPU has to scan the whole window.
    pub fn screen(&self, start: u64, count: u32, stop: &AtomicBool) -> Option<Vec<u32>> {
        self.queued.fetch_add(1, Ordering::SeqCst);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            self.screener.screen_window(start, count, stop)
        }));
        self.queued.fetch_sub(1, Ordering::SeqCst);
        match outcome {
            Ok(ScreenOutcome::Screened(offsets))
                if offsets.is_sorted() && offsets.last().is_none_or(|last| *last < count) =>
            {
                Some(offsets)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
