// SPDX-License-Identifier: GPL-3.0-or-later

//! One Find can span verification, several capped sessions and a final
//! drain. Its choice of workers and a Stop request outlive any one session.

use gtk::prelude::WidgetExt;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::SearchError;
use shpd_seedfinder_session::{NativeSession, STATE_CANCELLED, STATE_COMPLETED, STATE_FAILED};

use super::ResultsPane;
use crate::environments;

pub(super) const ROUTE_CHANGED_TOAST: &str =
    "Search stopped because the cluster connection changed";

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum Run {
    #[default]
    Idle,
    Local,
    Distributed,
    Stopping,
}

impl Run {
    fn permits(self, controller_active: Option<bool>) -> bool {
        matches!(
            (self, controller_active),
            (Self::Local, Some(false)) | (Self::Distributed, Some(true))
        )
    }

    pub(super) fn terminal(self, status: i64, goal_reached: bool) -> i64 {
        if status == STATE_FAILED {
            STATE_FAILED
        } else if self == Self::Stopping {
            // Cancel can arrive after the session has frozen its completed
            // status but before all queued matches have been drained.
            STATE_CANCELLED
        } else if status == STATE_CANCELLED && goal_reached {
            STATE_COMPLETED
        } else {
            status
        }
    }
}

impl ResultsPane {
    pub fn is_running(&self) -> bool {
        self.run.get() != Run::Idle
    }

    #[must_use]
    pub fn is_local_run(&self) -> bool {
        self.run.get() == Run::Local
    }

    /// Only a live controller supplies a rate. Losing it while checking the
    /// saved pool must stop the Find even though no native session exists.
    pub fn controller_update(&self, rate: Option<f64>) {
        self.controller_rate.set(rate);
        if rate.is_none() && self.run.get() == Run::Distributed {
            self.cancel();
        }
    }

    pub(super) fn begin_run(&self) {
        self.run.set(if self.controller_rate.get().is_some() {
            self.controller_rate.set(Some(0.0));
            Run::Distributed
        } else {
            Run::Local
        });
    }

    pub fn cancel(&self) {
        if let Some(active) = self.active.borrow().as_ref() {
            self.run.set(Run::Stopping);
            active.session.cancel();
        } else if self.pending_refine.take().is_some() {
            self.refine_stopped();
        }
    }

    pub(super) fn refine_stopped(&self) {
        self.progress_line.set_visible(false);
        self.restore_count_subtitle();
        self.stats_line
            .set_label("Refine stopped · previous results unchanged");
        self.finish();
    }

    pub(super) fn refine_route_changed(&self) {
        self.toasts.add_toast(adw::Toast::new(ROUTE_CHANGED_TOAST));
        self.refine_stopped();
    }

    // GTK blocks all control requests until Find finishes. If the controller
    // is still active it must be the one this run started with.
    pub(super) fn same_route(&self) -> bool {
        self.run.get().permits(environments::controller_active())
    }

    /// The native factory selects its backend from the current controller.
    /// Recheck at every handoff, including after the factory returns, since
    /// a takeover can happen on the socket thread between GTK polls.
    pub(super) fn new_session(
        &self,
        query: &SearchQuery,
        window: Option<(u64, u64)>,
    ) -> Result<Option<NativeSession>, SearchError> {
        if !self.same_route() {
            return Ok(None);
        }
        let result = if let Some((position, remaining)) = window {
            NativeSession::production_resumed(
                query.clone(),
                position,
                remaining,
                self.workers.get(),
            )
        } else {
            NativeSession::production(query.clone(), self.workers.get())
        };
        if !self.same_route() {
            if let Ok(session) = result {
                session.cancel();
            }
            return Ok(None);
        }
        result.map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_sessions_require_the_original_route() {
        assert!(Run::Local.permits(Some(false)));
        assert!(Run::Distributed.permits(Some(true)));
        assert!(!Run::Local.permits(Some(true)));
        assert!(!Run::Distributed.permits(Some(false)));
        for run in [Run::Local, Run::Distributed, Run::Idle, Run::Stopping] {
            assert!(!run.permits(None));
        }
        assert!(!Run::Stopping.permits(Some(true)));
        assert!(!Run::Stopping.permits(Some(false)));
    }

    #[test]
    fn stop_during_a_completed_session_drain_cannot_trigger_a_top_up() {
        for run in [Run::Local, Run::Distributed] {
            assert_eq!(run.terminal(STATE_COMPLETED, false), STATE_COMPLETED);
            assert_eq!(run.terminal(STATE_CANCELLED, true), STATE_COMPLETED);
        }
        for goal in [false, true] {
            assert_eq!(
                Run::Stopping.terminal(STATE_COMPLETED, goal),
                STATE_CANCELLED
            );
            assert_eq!(
                Run::Stopping.terminal(STATE_CANCELLED, goal),
                STATE_CANCELLED
            );
            assert_eq!(Run::Stopping.terminal(STATE_FAILED, goal), STATE_FAILED);
        }
    }
}
