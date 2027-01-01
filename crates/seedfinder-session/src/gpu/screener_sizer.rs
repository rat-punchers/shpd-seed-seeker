//! Bounded adaptive GPU window sizer balancing GPU latency and CPU verification load.

use std::time::Duration;

const INITIAL_WINDOW_SEEDS: u32 = 65_536;
const MIN_WINDOW_SEEDS: u32 = 4_096;
const MAX_WINDOW_SEEDS: u32 = 2_097_152;
const TARGET_GPU_MS: f64 = 12.0;
const CPU_BUDGET_PER_WORKER: f64 = 500.0;

pub(super) struct WindowSizer {
    pub(super) current: u32,
    max_chunk: u32,
    workers: usize,
}

impl WindowSizer {
    pub(super) fn new(max_chunk: u32, workers: usize) -> Self {
        let cap = max_chunk.clamp(1, MAX_WINDOW_SEEDS);
        Self {
            current: INITIAL_WINDOW_SEEDS.min(cap),
            max_chunk: cap,
            workers: workers.max(1),
        }
    }

    pub(super) fn set_max_chunk(&mut self, max_chunk: u32) {
        self.max_chunk = max_chunk.clamp(1, MAX_WINDOW_SEEDS);
        self.current = self.current.clamp(1, self.max_chunk);
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn observe(&mut self, count: u32, survivors: usize, gpu_elapsed: Duration) {
        let lo = f64::from(MIN_WINDOW_SEEDS.min(self.max_chunk).max(1));
        let hi = f64::from(self.max_chunk);
        let gpu_ms = (gpu_elapsed.as_secs_f64() * 1_000.0).max(0.25);
        let gpu_target = (f64::from(count) * (TARGET_GPU_MS / gpu_ms)).clamp(lo, hi);
        let survival = (survivors as f64 + 1.0) / f64::from(count.max(1));
        let cpu_target = ((self.workers as f64 * CPU_BUDGET_PER_WORKER) / survival).clamp(lo, hi);
        let prev = f64::from(self.current.max(MIN_WINDOW_SEEDS.min(self.max_chunk)));
        let blended = (prev * 0.5 + gpu_target.min(cpu_target) * 0.5).clamp(prev * 0.5, prev * 2.0);
        self.current = (blended as u32).clamp(lo as u32, self.max_chunk);
    }
}
