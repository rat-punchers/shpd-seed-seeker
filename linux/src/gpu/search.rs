// SPDX-License-Identifier: GPL-3.0-or-later

//! What the current or last search says about the GPU, followed across the
//! several engine sessions one search can take, and the timing of the
//! one-time note.

use std::time::{Duration, Instant};

use shpd_seedfinder_session::gpu::{GpuReason, GpuState, GpuStatus};

/// How long the GPU has to be screening, in full view, before the note.
const INTRO_DELAY: Duration = Duration::from_secs(2);

/// The search's own word on the GPU, for the Performance row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchReport {
    pub state: GpuState,
    pub reason: GpuReason,
    /// The search is over, and this is how it went.
    pub ended: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Phase {
    /// No search since the results were last cleared or imported.
    #[default]
    None,
    /// Started, but not scanning: saved seeds are re-checked on the CPU.
    Preparing,
    Scanning,
    Ended,
}

/// Follows one search from start to end, and past it until the next.
#[derive(Default)]
pub struct SearchGpu {
    phase: Phase,
    latest: Option<(GpuState, GpuReason)>,
    /// The same search went on in a new session, which starts over.
    reopened: bool,
    /// A failure the user asked to try past. The running session keeps
    /// reporting it, as only a new one uses the GPU again.
    forgotten: Option<(GpuState, GpuReason)>,
}

impl SearchGpu {
    pub fn begin(&mut self) {
        *self = Self {
            phase: Phase::Preparing,
            ..Self::default()
        };
    }

    /// Takes in one poll of the running session.
    pub fn poll(&mut self, status: GpuStatus) {
        self.phase = Phase::Scanning;
        let reported = (status.state, status.reason);
        if self.reopened && status.state == GpuState::Starting {
            return;
        }
        self.reopened = false;
        if self.forgotten == Some(reported) {
            return;
        }
        self.forgotten = None;
        self.latest = Some(reported);
    }

    /// The same search continues in a new session. It starts the GPU over,
    /// which is not worth a flicker.
    pub const fn reopen(&mut self) {
        self.reopened = true;
        self.forgotten = None;
    }

    pub fn end(&mut self) {
        if self.phase != Phase::None {
            self.phase = Phase::Ended;
        }
    }

    /// The results are gone, and the search behind them with it.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub const fn forget_failure(&mut self) {
        self.forgotten = self.latest.take();
    }

    pub fn report(&self) -> Option<SearchReport> {
        self.latest.map(|(state, reason)| SearchReport {
            state,
            reason,
            ended: self.phase == Phase::Ended,
        })
    }

    /// Whether the GPU is ruling out seeds right now.
    pub fn is_screening(&self) -> bool {
        self.phase == Phase::Scanning && matches!(self.latest, Some((GpuState::Active, _)))
    }
}

/// Decides when to say, once ever, that the GPU sped a search up.
#[derive(Default)]
pub struct Intro {
    seen: bool,
    since: Option<Instant>,
}

impl Intro {
    pub const fn mark_seen(&mut self) {
        self.seen = true;
    }

    /// Whether to show the note now. `in_view` is whether the GPU is
    /// screening with the results on screen in the active window; the wait
    /// starts over whenever it is not. True at most once.
    pub fn is_due(&mut self, in_view: bool, now: Instant) -> bool {
        if self.seen || !in_view {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        self.seen = now.duration_since(since) >= INTRO_DELAY;
        self.seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn status(state: GpuState, reason: GpuReason) -> GpuStatus {
        GpuStatus {
            state,
            reason,
            screened: 0,
            passed: 0,
        }
    }

    const STARTING: GpuStatus = status(GpuState::Starting, GpuReason::None);
    const ACTIVE: GpuStatus = status(GpuState::Active, GpuReason::None);
    const LOST: GpuStatus = status(GpuState::Failed, GpuReason::DeviceLost);

    fn scanning(polls: &[GpuStatus]) -> SearchGpu {
        let mut search = SearchGpu::default();
        search.begin();
        for poll in polls {
            search.poll(*poll);
        }
        search
    }

    fn state(search: &SearchGpu) -> Option<(GpuState, bool)> {
        search.report().map(|report| (report.state, report.ended))
    }

    #[test]
    fn only_an_active_scan_is_screening() {
        let mut search = SearchGpu::default();
        assert!(!search.is_screening());
        search.begin();
        assert!(!search.is_screening());
        assert_eq!(search.report(), None);
        for (poll, screening) in [
            (STARTING, false),
            (ACTIVE, true),
            (status(GpuState::Idle, GpuReason::LowGain), false),
            (ACTIVE, true),
            (LOST, false),
            (status(GpuState::Off, GpuReason::None), false),
            (status(GpuState::Unavailable, GpuReason::NoAdapter), false),
        ] {
            search.poll(poll);
            assert_eq!(search.is_screening(), screening, "{poll:?}");
        }
    }

    #[test]
    fn the_last_report_outlives_the_search_until_the_next_or_a_clear() {
        let mut search = scanning(&[STARTING, ACTIVE]);
        search.end();
        assert!(!search.is_screening());
        assert_eq!(state(&search), Some((GpuState::Active, true)));
        // Refining re-checks saved seeds on the CPU before it scans again.
        search.begin();
        assert_eq!(search.report(), None);
        assert!(!search.is_screening());
        search.poll(ACTIVE);
        search.end();
        search.reset();
        assert_eq!(search.report(), None);
        // An ended import or clear is still nothing to report.
        search.end();
        assert_eq!(search.report(), None);
    }

    #[test]
    fn a_reopened_session_does_not_blink_while_it_starts() {
        let mut search = scanning(&[ACTIVE]);
        search.reopen();
        assert!(search.is_screening());
        search.poll(STARTING);
        search.poll(STARTING);
        assert!(search.is_screening());
        // Whatever it settles on counts, and so does a later start, which
        // then comes from the switch.
        search.poll(status(GpuState::Off, GpuReason::None));
        assert!(!search.is_screening());
        search.poll(STARTING);
        assert_eq!(state(&search), Some((GpuState::Starting, false)));
    }

    #[test]
    fn a_forgotten_failure_stays_forgotten_for_its_session_only() {
        let mut search = scanning(&[LOST]);
        search.forget_failure();
        search.poll(LOST);
        assert_eq!(search.report(), None);
        // The next session failing the same way is news.
        search.reopen();
        search.poll(LOST);
        assert_eq!(state(&search), Some((GpuState::Failed, false)));
        search.forget_failure();
        search.begin();
        search.poll(LOST);
        assert_eq!(state(&search), Some((GpuState::Failed, false)));
    }

    #[test]
    fn the_note_comes_once_after_two_seconds_in_view() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut intro = Intro::default();
        assert!(!intro.is_due(true, at(0)));
        assert!(!intro.is_due(true, at(1_999)));
        assert!(intro.is_due(true, at(2_000)));
        assert!(!intro.is_due(true, at(2_100)));
        assert!(!intro.is_due(true, at(60_000)));
    }

    #[test]
    fn an_interruption_starts_the_wait_over() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut intro = Intro::default();
        assert!(!intro.is_due(true, at(0)));
        assert!(!intro.is_due(false, at(1_900)));
        assert!(!intro.is_due(true, at(2_000)));
        assert!(!intro.is_due(true, at(3_900)));
        assert!(intro.is_due(true, at(4_000)));
    }

    #[test]
    fn a_seen_note_never_comes_back() {
        let start = Instant::now();
        let mut intro = Intro::default();
        assert!(!intro.is_due(true, start));
        intro.mark_seen();
        assert!(!intro.is_due(true, start + INTRO_DELAY));
        assert!(!intro.is_due(true, start + INTRO_DELAY * 3));
    }
}
