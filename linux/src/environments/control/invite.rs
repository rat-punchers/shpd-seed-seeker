// SPDX-License-Identifier: GPL-3.0-or-later

//! Invitation request guard and clipboard handoff for the controller panel.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;

use super::super::Monitor;
use super::super::controller::{Request, State};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct InviteGuard {
    requesting: Cell<Option<Instant>>,
}

impl InviteGuard {
    pub(super) fn begin(&self) {
        self.requesting.set(Some(Instant::now()));
    }

    pub(super) fn clear(&self) {
        self.requesting.set(None);
    }

    pub(super) fn in_flight(&self, online: bool, has_invite: bool) -> bool {
        let next = in_flight_at(self.requesting.get(), online, has_invite, Instant::now());
        self.requesting.set(next);
        next.is_some()
    }
}

fn in_flight_at(
    started: Option<Instant>,
    online: bool,
    has_invite: bool,
    now: Instant,
) -> Option<Instant> {
    let since = started?;
    (online && !has_invite && now.saturating_duration_since(since) < REQUEST_TIMEOUT)
        .then_some(since)
}

pub(super) fn copy(monitor: &Rc<Monitor>, button: &gtk::Button) {
    let copied = if let Ok(view) = (monitor.command)(Request::Controller)
        && view.state == State::Online
        && let Some((link, _)) = view.invitation()
    {
        button.clipboard().set_text(link);
        "One-use helper link copied"
    } else {
        monitor.send(Request::Controller);
        "Link unavailable. Pair a device to get a new link."
    };
    if let Some(dialog) = button
        .ancestor(adw::PreferencesDialog::static_type())
        .and_downcast::<adw::PreferencesDialog>()
    {
        dialog.add_toast(adw::Toast::new(copied));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_survives_polls_until_invite_offline_revoke_or_timeout() {
        let start = Instant::now();
        assert_eq!(in_flight_at(None, true, false, start), None);
        assert_eq!(
            in_flight_at(Some(start), true, false, start + Duration::from_secs(1)),
            Some(start)
        );
        assert_eq!(
            in_flight_at(Some(start), true, false, start + Duration::from_secs(9)),
            Some(start)
        );
        assert_eq!(
            in_flight_at(Some(start), true, true, start + Duration::from_secs(1)),
            None
        );
        assert_eq!(
            in_flight_at(Some(start), false, false, start + Duration::from_secs(1)),
            None
        );
        assert_eq!(
            in_flight_at(Some(start), true, false, start + REQUEST_TIMEOUT),
            None
        );

        let guard = InviteGuard::default();
        guard.begin();
        assert!(guard.in_flight(true, false));
        guard.clear();
        assert!(!guard.in_flight(true, false));
    }
}
