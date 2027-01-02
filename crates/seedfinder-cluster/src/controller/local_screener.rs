//! Shares one [`Screener`] between the consecutive leases of a local search.
//!
//! Preparing a GPU can take longer than a lease, and starts over whenever its
//! stop flag interrupts it. Setup therefore runs on its own thread, which only
//! a withdrawn lease stops, while the CPU workers go from lease to lease.

use shpd_seedfinder_core::search::{ScreenOutcome, Screener};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Setup {
    Idle,
    Wanted,
    Running,
    Ready(u32),
    Closed,
}

pub(super) struct LocalScreener {
    inner: Arc<dyn Screener>,
    /// Setup succeeded, so leases can ask `inner` directly.
    ready: AtomicBool,
    halted: AtomicBool,
    setup: Mutex<Setup>,
    changed: Condvar,
}

impl LocalScreener {
    pub fn new(inner: Arc<dyn Screener>) -> Self {
        Self {
            inner,
            ready: AtomicBool::new(false),
            halted: AtomicBool::new(false),
            setup: Mutex::new(Setup::Idle),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Setup> {
        self.setup.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, setup: MutexGuard<'a, Setup>) -> MutexGuard<'a, Setup> {
        self.changed
            .wait(setup)
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn resume(&self) {
        self.halted.store(false, Ordering::Release);
        let _setup = self.lock();
        self.changed.notify_all();
    }

    /// Interrupts setup until the next lease starts.
    pub fn halt(&self) {
        self.halted.store(true, Ordering::Release);
        self.wake();
    }

    pub fn close(&self) {
        *self.lock() = Setup::Closed;
        self.halt();
    }

    /// Body of the setup thread. Returns after [`Self::close`].
    pub fn run_setup(&self) {
        loop {
            let mut setup = self.lock();
            while *setup != Setup::Closed
                && (*setup != Setup::Wanted || self.halted.load(Ordering::Acquire))
            {
                setup = self.wait(setup);
            }
            if *setup == Setup::Closed {
                return;
            }
            *setup = Setup::Running;
            drop(setup);
            let result = catch_unwind(AssertUnwindSafe(|| {
                self.inner.next_window_size(&self.halted)
            }));
            let mut setup = self.lock();
            if *setup == Setup::Running {
                *setup = match result {
                    Ok(Some(window)) => Setup::Ready(window),
                    Ok(None) => Setup::Idle,
                    // Leave the rest of the search to the CPU workers.
                    Err(_) => Setup::Closed,
                };
            }
            self.changed.notify_all();
        }
    }
}

impl Screener for LocalScreener {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        if self.ready.load(Ordering::Acquire) {
            let window = self.inner.next_window_size(stop);
            if window.is_none() {
                self.ready.store(false, Ordering::Release);
            }
            return window;
        }
        let mut setup = self.lock();
        while !stop.load(Ordering::Acquire) {
            match *setup {
                Setup::Ready(window) => {
                    *setup = Setup::Idle;
                    self.ready.store(true, Ordering::Release);
                    return Some(window);
                }
                Setup::Idle => {
                    *setup = Setup::Wanted;
                    self.changed.notify_all();
                }
                Setup::Wanted | Setup::Running | Setup::Closed => {}
            }
            setup = self.wait(setup);
        }
        None
    }

    fn screen_window(&self, start_seed: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        self.inner.screen_window(start_seed, count, stop)
    }

    fn wake(&self) {
        self.inner.wake();
        let _setup = self.lock();
        self.changed.notify_all();
    }

    // `Run::end_screener` reports the end of the whole search.
    fn on_search_end(&self) {}
}
