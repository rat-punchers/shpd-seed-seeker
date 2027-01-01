// SPDX-License-Identifier: GPL-3.0-or-later

//! Process-wide Seed Guild pool volunteer helpers.
//!
//! Wraps `shpd_seedfinder_cluster::guild` directly with local persistence for
//! the Linux GTK4/libadwaita frontend.

use shpd_seedfinder_cluster::{GuildSnapshot, VolunteerSchedule, guild};
use shpd_seedfinder_session::available_workers;

use crate::persist;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuildState {
    Idle,
    Scheduled,
    Connecting,
    Standby,
    Working,
    Reconnecting,
    Error,
}

impl GuildState {
    #[must_use]
    pub fn parse(state: &str) -> Self {
        match state {
            "scheduled" => Self::Scheduled,
            "connecting" => Self::Connecting,
            "standby" => Self::Standby,
            "working" => Self::Working,
            "reconnecting" => Self::Reconnecting,
            "error" => Self::Error,
            _ => Self::Idle,
        }
    }

    #[must_use]
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle | Self::Error)
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Scheduled => "Scheduled (paused)",
            Self::Connecting => "Connecting…",
            Self::Standby => "Standing by",
            Self::Working => "Boosting searches",
            Self::Reconnecting => "Reconnecting…",
            Self::Error => "Unable to volunteer",
        }
    }
}

/// Start volunteering for Seed Guild with the given origin, worker count, and schedule.
#[must_use]
pub fn start(origin: Option<&str>, workers: usize, schedule: &VolunteerSchedule) -> GuildSnapshot {
    let clamped = workers.clamp(1, available_workers().max(1));
    let next = match schedule.clone().validated() {
        Ok(clean) => {
            persist::save_guild_workers(clamped);
            persist::save_volunteer_schedule(&clean);
            clean
        }
        Err(_) => schedule.clone(),
    };
    guild::start(origin, clamped, Some(next))
}

/// Update workers and/or schedule on disk and live if Seed Guild is active.
#[must_use]
pub fn configure(workers: Option<usize>, schedule: Option<&VolunteerSchedule>) -> GuildSnapshot {
    let clamped = workers.map(|w| w.clamp(1, available_workers().max(1)));
    if let Some(count) = clamped {
        persist::save_guild_workers(count);
    }
    let next = schedule.map(|raw| match raw.clone().validated() {
        Ok(clean) => {
            persist::save_volunteer_schedule(&clean);
            clean
        }
        Err(_) => raw.clone(),
    });
    guild::configure(clamped, next)
}

#[must_use]
pub fn status() -> GuildSnapshot {
    guild::status()
}

#[must_use]
pub fn stop() -> GuildSnapshot {
    guild::stop()
}

#[must_use]
pub fn active() -> bool {
    GuildState::parse(status().state).is_active()
}

#[must_use]
pub fn load_schedule() -> VolunteerSchedule {
    persist::load_volunteer_schedule()
}

pub fn save_schedule(schedule: &VolunteerSchedule) {
    if let Ok(clean) = schedule.clone().validated() {
        persist::save_volunteer_schedule(&clean);
    }
}

#[must_use]
pub fn load_workers() -> usize {
    persist::load_guild_workers()
}

pub fn save_workers(workers: usize) {
    persist::save_guild_workers(workers);
}

#[must_use]
pub fn status_detail(snap: &GuildSnapshot) -> String {
    match GuildState::parse(snap.state) {
        GuildState::Scheduled => match snap.next_window.as_deref() {
            Some(window) => format!("Paused outside schedule · resumes {window}"),
            None => "Paused outside schedule".to_owned(),
        },
        GuildState::Standby => {
            let v = if snap.volunteers == 1 {
                "1 volunteer".to_owned()
            } else {
                format!("{} volunteers", snap.volunteers)
            };
            format!("Standing by · {v}")
        }
        GuildState::Working => format!("Boosting · {:.1} seeds/s", snap.rate),
        GuildState::Reconnecting => snap
            .error
            .clone()
            .unwrap_or_else(|| "Reconnecting to Seed Guild…".to_owned()),
        other => other.label().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_guild_states_and_active_flag() {
        for (raw, expected, active) in [
            ("idle", GuildState::Idle, false),
            ("scheduled", GuildState::Scheduled, true),
            ("connecting", GuildState::Connecting, true),
            ("standby", GuildState::Standby, true),
            ("working", GuildState::Working, true),
            ("reconnecting", GuildState::Reconnecting, true),
            ("error", GuildState::Error, false),
        ] {
            let parsed = GuildState::parse(raw);
            assert_eq!(parsed, expected);
            assert_eq!(parsed.is_active(), active);
        }
    }

    #[test]
    fn guild_status_and_stop_round_trip() {
        let initial = status();
        assert_eq!(GuildState::parse(initial.state), GuildState::Idle);
        let stopped = stop();
        assert_eq!(GuildState::parse(stopped.state), GuildState::Idle);
    }

    #[test]
    fn status_detail_formats_scheduled_window_without_matches() {
        let snap = GuildSnapshot {
            state: "scheduled",
            origin: "https://seedseeker.nerdcoder.xyz".to_owned(),
            workers: 2,
            volunteers: 0,
            searches: 0,
            tested: 400,
            packets: 2,
            rate: 0.0,
            schedule: VolunteerSchedule::default(),
            next_window: Some("Mon 22:00".to_owned()),
            error: None,
        };
        assert_eq!(
            status_detail(&snap),
            "Paused outside schedule · resumes Mon 22:00"
        );
    }
}
