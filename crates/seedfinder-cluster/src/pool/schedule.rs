//! Interruptible waiting helpers for scheduled Seed Guild volunteering.

use super::{POLL, PoolSettings, PoolStats};
use crate::schedule::LocalWallClock;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

const SCHEDULE_POLL: Duration = Duration::from_secs(1);

pub(super) fn wait_for_window(
    settings: &Mutex<PoolSettings>,
    stop: &AtomicBool,
    clock: &mut impl FnMut() -> LocalWallClock,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) {
    while !stop.load(Ordering::Relaxed) {
        thread::park_timeout(SCHEDULE_POLL);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let current = read_settings(settings);
        let now = clock();
        if current.schedule.is_active_at(now) {
            break;
        }
        let next_window = current.schedule.next_open_label_at(now);
        if current.workers != stats.workers
            || current.schedule != stats.schedule
            || next_window != stats.next_window
        {
            stats.workers = current.workers;
            stats.schedule = current.schedule;
            stats.next_window = next_window;
            on_stats(stats);
        }
    }
}

pub(super) fn sleep_interruptible(
    duration: Duration,
    settings: &Mutex<PoolSettings>,
    stop: &AtomicBool,
    clock: &mut impl FnMut() -> LocalWallClock,
) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        if !read_settings(settings).schedule.is_active_at(clock()) {
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        thread::park_timeout(remaining.min(POLL));
    }
}

pub(super) fn read_settings(settings: &Mutex<PoolSettings>) -> PoolSettings {
    settings
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}
