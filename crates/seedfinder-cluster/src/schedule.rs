//! Local-time recurring schedule windows for Seed Guild volunteering.

use chrono::{Datelike as _, Local, Timelike as _, Weekday};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

mod parse;
use parse::{format_days, parse_time_minutes};
pub use parse::{format_minutes, parse_days_spec, parse_hours_spec};

const MINUTES_PER_DAY: u16 = 24 * 60;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DayOfWeek {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl DayOfWeek {
    pub const ALL: [Self; 7] = [
        Self::Mon,
        Self::Tue,
        Self::Wed,
        Self::Thu,
        Self::Fri,
        Self::Sat,
        Self::Sun,
    ];
    pub const WEEKDAYS: [Self; 5] = [Self::Mon, Self::Tue, Self::Wed, Self::Thu, Self::Fri];
    pub const WEEKENDS: [Self; 2] = [Self::Sat, Self::Sun];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Mon => 0,
            Self::Tue => 1,
            Self::Wed => 2,
            Self::Thu => 3,
            Self::Fri => 4,
            Self::Sat => 5,
            Self::Sun => 6,
        }
    }

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        Self::ALL[index % 7]
    }

    #[must_use]
    pub const fn prev(self) -> Self {
        Self::ALL[(self.index() + 6) % 7]
    }

    #[must_use]
    pub const fn add_days(self, offset: usize) -> Self {
        Self::ALL[(self.index() + offset) % 7]
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Mon => "Mon",
            Self::Tue => "Tue",
            Self::Wed => "Wed",
            Self::Thu => "Thu",
            Self::Fri => "Fri",
            Self::Sat => "Sat",
            Self::Sun => "Sun",
        }
    }

    #[must_use]
    pub const fn from_chrono(weekday: Weekday) -> Self {
        match weekday {
            Weekday::Mon => Self::Mon,
            Weekday::Tue => Self::Tue,
            Weekday::Wed => Self::Wed,
            Weekday::Thu => Self::Thu,
            Weekday::Fri => Self::Fri,
            Weekday::Sat => Self::Sat,
            Weekday::Sun => Self::Sun,
        }
    }
}

/// Local wall-clock day and time-of-day used to evaluate [`VolunteerSchedule`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalWallClock {
    pub day: DayOfWeek,
    pub minute: u16,
}

impl LocalWallClock {
    #[must_use]
    pub fn now() -> Self {
        let local = Local::now();
        let minute = u16::try_from(local.hour() * 60 + local.minute()).unwrap_or(0);
        Self {
            day: DayOfWeek::from_chrono(local.weekday()),
            minute: minute.min(MINUTES_PER_DAY - 1),
        }
    }
}

/// Recurring local-time volunteering window.
///
/// When `enabled` is `false`, volunteering runs continuously. When `enabled` is
/// `true`:
/// - `start < end` runs `[start, end)` on each selected day.
/// - `start == end` runs all 24 hours on each selected day.
/// - `start > end` wraps overnight: from `start` on a selected day through
///   `end` on the following morning.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VolunteerSchedule {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_days")]
    pub days: Vec<DayOfWeek>,
    #[serde(default = "default_start")]
    pub start: String,
    #[serde(default = "default_end")]
    pub end: String,
}

fn default_days() -> Vec<DayOfWeek> {
    DayOfWeek::ALL.to_vec()
}

fn default_start() -> String {
    "22:00".to_owned()
}

fn default_end() -> String {
    "06:00".to_owned()
}

impl Default for VolunteerSchedule {
    fn default() -> Self {
        Self {
            enabled: false,
            days: default_days(),
            start: default_start(),
            end: default_end(),
        }
    }
}

impl VolunteerSchedule {
    /// Validates and canonicalizes days and `HH:MM` timestamps.
    ///
    /// # Errors
    /// Returns an error if `start`/`end` are invalid times or if `enabled` is
    /// `true` with no days selected.
    pub fn validated(self) -> Result<Self, String> {
        let start = parse_time_minutes(&self.start)
            .ok_or_else(|| "Schedule start time must be HH:MM (00:00–23:59).".to_owned())?;
        let end = parse_time_minutes(&self.end)
            .ok_or_else(|| "Schedule end time must be HH:MM (00:00–23:59).".to_owned())?;
        let mut days = self.days;
        days.sort_unstable();
        days.dedup();
        if self.enabled && days.is_empty() {
            return Err("Select at least one day for the volunteer schedule.".to_owned());
        }
        Ok(Self {
            enabled: self.enabled,
            days,
            start: format_minutes(start),
            end: format_minutes(end),
        })
    }

    #[must_use]
    pub fn is_active_now(&self) -> bool {
        self.is_active_at(LocalWallClock::now())
    }

    #[must_use]
    pub fn is_active_at(&self, now: LocalWallClock) -> bool {
        if !self.enabled {
            return true;
        }
        if self.days.is_empty() {
            return false;
        }
        let (Some(start), Some(end)) = (
            parse_time_minutes(&self.start),
            parse_time_minutes(&self.end),
        ) else {
            return false;
        };
        match start.cmp(&end) {
            Ordering::Equal => self.days.contains(&now.day),
            Ordering::Less => {
                self.days.contains(&now.day) && now.minute >= start && now.minute < end
            }
            Ordering::Greater => {
                (self.days.contains(&now.day) && now.minute >= start)
                    || (self.days.contains(&now.day.prev()) && now.minute < end)
            }
        }
    }

    /// Returns the next local `(day, start_minute)` when volunteering resumes,
    /// or `None` if already active (or misconfigured with no days).
    #[must_use]
    pub fn next_open_at(&self, now: LocalWallClock) -> Option<(DayOfWeek, u16)> {
        if !self.enabled || self.days.is_empty() || self.is_active_at(now) {
            return None;
        }
        let start = parse_time_minutes(&self.start)?;
        let end = parse_time_minutes(&self.end)?;
        let open_minute = if start == end { 0 } else { start };
        if self.days.contains(&now.day) && now.minute < open_minute {
            return Some((now.day, open_minute));
        }
        for offset in 1..=7 {
            let day = now.day.add_days(offset);
            if self.days.contains(&day) {
                return Some((day, open_minute));
            }
        }
        None
    }

    /// Human-readable label for the next active window, e.g. `"22:00"` or
    /// `"Mon 22:00"`.
    #[must_use]
    pub fn next_open_label_at(&self, now: LocalWallClock) -> Option<String> {
        let (day, open_minute) = self.next_open_at(now)?;
        let time = format_minutes(open_minute);
        if day == now.day && now.minute < open_minute {
            Some(time)
        } else {
            Some(format!("{} {time}", day.short_label()))
        }
    }

    #[must_use]
    pub fn next_open_label_now(&self) -> Option<String> {
        self.next_open_label_at(LocalWallClock::now())
    }

    #[must_use]
    pub fn summary(&self) -> String {
        if !self.enabled {
            return "Always on".to_owned();
        }
        let days = format_days(&self.days);
        if self.start == self.end {
            format!("{days} · all day")
        } else {
            format!("{days} · {}–{}", self.start, self.end)
        }
    }
}

#[cfg(test)]
mod tests;
