//! Seeds per GPU batch: fixed, or enlarged once on a GPU fast enough to need it.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// Batches timed together, more than can be in flight at once, so a delayed
/// readback followed by a finished one does not pass for a fast GPU.
const BATCHES_PER_CHECK: u32 = 8;
/// Submitting and reading back a batch costs ~0.1–1.2 ms of fixed host/GPU
/// synchronization overhead regardless of size. Fast Stage-A shaders (trinket
/// jumps, early decks, deep feelings) finish a default batch well under 4 ms
/// on both discrete GPUs and desktop iGPUs like Apple Silicon, gaining 20–130%
/// by graduating to larger batches once 8 consecutive batches prove fast.
const FAST_BATCH: Duration = Duration::from_millis(4);

/// The size of the next batch, shared by the range iterator and the screener.
pub(crate) struct BatchWindow {
    seeds: Cell<u32>,
    larger: Cell<Option<u32>>,
    finished: Cell<u32>,
    since: Cell<Option<Instant>>,
}

impl BatchWindow {
    /// Starts at `seeds` and moves to `larger`, if given, on a fast GPU.
    pub(crate) fn new(seeds: u32, larger: Option<u32>) -> Self {
        Self {
            seeds: Cell::new(seeds),
            larger: Cell::new(larger.filter(|&larger| larger > seeds)),
            finished: Cell::new(0),
            since: Cell::new(None),
        }
    }

    pub(crate) fn seeds(&self) -> u32 {
        self.seeds.get()
    }

    /// Records a finished batch. The time between batches includes checking
    /// survivors on the CPU: when that is the slow part, size does not matter.
    pub(crate) fn finished(&self, now: Instant) {
        let Some(larger) = self.larger.get() else {
            return;
        };
        let Some(since) = self.since.get() else {
            // The first batch also pays for allocating its buffers.
            self.since.set(Some(now));
            return;
        };
        self.finished.set(self.finished.get() + 1);
        if self.finished.get() < BATCHES_PER_CHECK {
            return;
        }
        if now.duration_since(since) < FAST_BATCH * BATCHES_PER_CHECK {
            self.seeds.set(larger);
            self.larger.set(None);
        }
        self.finished.set(0);
        self.since.set(Some(now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(window: &BatchWindow, start: Instant, batches: u32, each: Duration) -> Instant {
        (0..batches).fold(start, |now, _| {
            window.finished(now + each);
            now + each
        })
    }

    #[test]
    fn grows_once_on_a_fast_gpu() {
        let window = BatchWindow::new(100, Some(400));
        let now = run(&window, Instant::now(), 8, Duration::from_micros(170));
        assert_eq!(window.seeds(), 100);
        let now = run(&window, now, 1, Duration::from_micros(170));
        assert_eq!(window.seeds(), 400);
        run(&window, now, 50, Duration::from_micros(10));
        assert_eq!(window.seeds(), 400);
    }

    #[test]
    fn keeps_its_size_on_slower_gpus_and_when_fixed() {
        let slow = BatchWindow::new(100, Some(400));
        run(&slow, Instant::now(), 100, Duration::from_millis(6));
        assert_eq!(slow.seeds(), 100);
        for fixed in [
            BatchWindow::new(100, None),
            BatchWindow::new(400, Some(400)),
        ] {
            run(&fixed, Instant::now(), 100, Duration::from_micros(10));
            assert!(fixed.larger.get().is_none());
        }
    }

    #[test]
    fn a_short_burst_after_a_stall_is_not_a_fast_gpu() {
        let window = BatchWindow::new(100, Some(400));
        let mut now = Instant::now();
        for _ in 0..20 {
            now = run(&window, now, 1, Duration::from_millis(20));
            now = run(&window, now, 1, Duration::from_micros(10));
        }
        assert_eq!(window.seeds(), 100);
    }
}
