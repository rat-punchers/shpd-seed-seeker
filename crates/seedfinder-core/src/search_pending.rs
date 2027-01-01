//! Shared pending-window queue coordinated between an optional external
//! [`super::Screener`] feeder and CPU streaming search workers.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use super::search_screener::ScreenOutcome;
use super::{NO_PENDING_CHUNK, StreamingShared};

const MAX_READY_WINDOWS: usize = 2;
const MAX_QUEUED_SURVIVORS: usize = 8_192;

#[derive(Debug)]
enum WindowPhase {
    Screening,
    /// `(offsets, offset_pos, span_cursor)`
    Screened(Vec<u32>, usize, u64),
    Unscreened(u64),
}

#[derive(Debug)]
struct PendingWindow {
    id: u64,
    logical_start: u64,
    logical_end: u64,
    phase: WindowPhase,
}

impl PendingWindow {
    const fn low_water(&self) -> u64 {
        match &self.phase {
            WindowPhase::Screening => self.logical_start,
            WindowPhase::Screened(_, _, span_cursor) => *span_cursor,
            WindowPhase::Unscreened(next) => *next,
        }
    }

    const fn is_ready(&self) -> bool {
        !matches!(self.phase, WindowPhase::Screening)
    }

    fn take_chunk(
        &mut self,
        unscreened_chunk: u64,
        survivor_chunk: u64,
        low_water: &AtomicU64,
    ) -> Option<(PendingWork, bool)> {
        match &mut self.phase {
            WindowPhase::Screening => None,
            WindowPhase::Screened(offsets, offset_pos, span_cursor) => {
                let step = usize::try_from(survivor_chunk).unwrap_or(1).max(1);
                let end_idx = (*offset_pos).saturating_add(step).min(offsets.len());
                let slice = offsets[*offset_pos..end_idx].to_vec();
                let (span_start, is_last) = (*span_cursor, end_idx == offsets.len());
                let span_end = if is_last {
                    self.logical_end
                } else {
                    self.logical_start + u64::from(slice[slice.len() - 1]) + 1
                };
                low_water.store(span_start, Ordering::Release);
                (*offset_pos, *span_cursor) = (end_idx, span_end);
                let work = PendingWork::SurvivorChunk {
                    logical_start: self.logical_start,
                    span_start,
                    span_end,
                    offsets: slice,
                };
                Some((work, is_last))
            }
            WindowPhase::Unscreened(next) => {
                let start = *next;
                let end = start.saturating_add(unscreened_chunk).min(self.logical_end);
                low_water.store(start, Ordering::Release);
                *next = end;
                Some((
                    PendingWork::UnscreenedChunk(start, end),
                    end >= self.logical_end,
                ))
            }
        }
    }
}

#[derive(Debug, Default)]
struct PendingState {
    next_id: u64,
    windows: VecDeque<PendingWindow>,
}

#[derive(Debug, Default)]
pub(super) struct PendingQueue {
    has_windows: AtomicBool,
    state: Mutex<PendingState>,
    condvar: Condvar,
}

pub(super) enum PendingWork {
    SurvivorChunk {
        logical_start: u64,
        span_start: u64,
        span_end: u64,
        offsets: Vec<u32>,
    },
    UnscreenedChunk(u64, u64),
}

pub(super) enum WorkerStep {
    Pending(PendingWork),
    ClaimCursor,
    Exit,
}

impl PendingQueue {
    fn lock(&self) -> MutexGuard<'_, PendingState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, g: MutexGuard<'a, PendingState>) -> MutexGuard<'a, PendingState> {
        self.condvar.wait(g).unwrap_or_else(PoisonError::into_inner)
    }

    fn sync_has_windows(&self, state: &PendingState) {
        self.has_windows
            .store(!state.windows.is_empty(), Ordering::Release);
    }

    pub(super) fn notify_all(&self) {
        let _guard = self.lock();
        self.condvar.notify_all();
    }

    pub(super) fn min_low_water(&self) -> u64 {
        self.lock()
            .windows
            .iter()
            .map(PendingWindow::low_water)
            .min()
            .unwrap_or(NO_PENDING_CHUNK)
    }

    /// Waits for backpressure headroom, then claims one contiguous physical window.
    pub(super) fn claim_window(
        &self,
        shared: &StreamingShared,
        desired_len: u64,
    ) -> Option<(u64, u64, u64)> {
        let before_wrap = shared.end_seed_exclusive - shared.traversal_start;
        let mut state = self.lock();
        loop {
            if shared.feeder_should_stop() {
                return None;
            }
            let (mut ready, mut surv) = (0usize, 0usize);
            for w in &state.windows {
                match &w.phase {
                    WindowPhase::Screening => {}
                    WindowPhase::Screened(offsets, offset_pos, _) => {
                        ready += 1;
                        surv += offsets.len().saturating_sub(*offset_pos);
                    }
                    WindowPhase::Unscreened(_) => ready += 1,
                }
            }
            if ready < MAX_READY_WINDOWS && surv < MAX_QUEUED_SURVIVORS {
                break;
            }
            state = self.wait(state);
        }
        let len = desired_len.max(1);
        let mut claimed = None;
        #[allow(deprecated)]
        let _ = shared
            .cursor
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
                if cur >= shared.total {
                    return None;
                }
                let boundary = if cur < before_wrap {
                    before_wrap.min(shared.total)
                } else {
                    shared.total
                };
                let end = cur.saturating_add(len).min(boundary);
                claimed = Some((cur, end));
                Some(end)
            });
        let (logical_start, logical_end) = claimed?;
        let id = state.next_id;
        state.next_id = state.next_id.wrapping_add(1);
        state.windows.push_back(PendingWindow {
            id,
            logical_start,
            logical_end,
            phase: WindowPhase::Screening,
        });
        self.has_windows.store(true, Ordering::Release);
        Some((id, logical_start, logical_end))
    }

    /// Transitions a `Screening` window to `Screened` or `Unscreened` (left intact on stop).
    pub(super) fn finish_screening(
        &self,
        id: u64,
        outcome: ScreenOutcome,
        shared: &StreamingShared,
    ) {
        let mut state = self.lock();
        let Some(pos) = state.windows.iter().position(|w| w.id == id) else {
            return;
        };
        if is_stopped(shared) {
            self.condvar.notify_all();
            return;
        }
        let start = state.windows[pos].logical_start;
        let span = state.windows[pos].logical_end - start;
        match outcome {
            ScreenOutcome::Screened(mut offsets) => {
                offsets.retain(|&off| u64::from(off) < span);
                if !offsets.is_sorted() {
                    offsets.sort_unstable();
                }
                offsets.dedup();
                if offsets.is_empty() {
                    state.windows.remove(pos);
                    self.sync_has_windows(&state);
                    shared.tested.fetch_add(span, Ordering::Relaxed);
                } else {
                    state.windows[pos].phase = WindowPhase::Screened(offsets, 0, start);
                }
            }
            ScreenOutcome::Fallback => state.windows[pos].phase = WindowPhase::Unscreened(start),
        }
        self.condvar.notify_all();
    }

    pub(super) fn fallback_all_screening(&self) {
        let mut state = self.lock();
        for w in &mut state.windows {
            if matches!(w.phase, WindowPhase::Screening) {
                w.phase = WindowPhase::Unscreened(w.logical_start);
            }
        }
        self.condvar.notify_all();
    }

    pub(super) fn worker_step(
        &self,
        shared: &StreamingShared,
        low_water: &AtomicU64,
    ) -> WorkerStep {
        // Fast path when no windows are queued; never exits while `cursor >= total`.
        if !self.has_windows.load(Ordering::Acquire) {
            if is_stopped(shared) {
                return WorkerStep::Exit;
            }
            if shared.cursor.load(Ordering::Acquire) < shared.total {
                return WorkerStep::ClaimCursor;
            }
        }
        let mut state = self.lock();
        loop {
            if is_stopped(shared) {
                return WorkerStep::Exit;
            }
            if let Some(pos) = state.windows.iter().position(PendingWindow::is_ready)
                && let Some((work, remove)) = state.windows[pos].take_chunk(
                    shared.chunk_size,
                    shared.survivor_chunk_size,
                    low_water,
                )
            {
                if remove {
                    state.windows.remove(pos);
                    self.sync_has_windows(&state);
                }
                self.condvar.notify_all();
                return WorkerStep::Pending(work);
            }
            if shared.cursor.load(Ordering::Acquire) < shared.total {
                return WorkerStep::ClaimCursor;
            }
            if state.windows.is_empty() {
                return WorkerStep::Exit;
            }
            state = self.wait(state);
        }
    }
}

fn is_stopped(shared: &StreamingShared) -> bool {
    shared.cancelled.load(Ordering::Acquire)
        || shared.accepted.load(Ordering::Acquire) >= shared.max_results
}
