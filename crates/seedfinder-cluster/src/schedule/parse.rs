//! Parsing and formatting helpers for [`super::VolunteerSchedule`].

use super::{DayOfWeek, MINUTES_PER_DAY};

impl DayOfWeek {
    fn parse_token(token: &str) -> Result<Self, String> {
        match token.trim().to_ascii_lowercase().as_str() {
            "mon" | "monday" => Ok(Self::Mon),
            "tue" | "tues" | "tuesday" => Ok(Self::Tue),
            "wed" | "weds" | "wednesday" => Ok(Self::Wed),
            "thu" | "thur" | "thurs" | "thursday" => Ok(Self::Thu),
            "fri" | "friday" => Ok(Self::Fri),
            "sat" | "saturday" => Ok(Self::Sat),
            "sun" | "sunday" => Ok(Self::Sun),
            _ => Err(format!(
                "Unknown day '{token}'. Use mon..sun, weekdays, weekends, or all."
            )),
        }
    }
}

/// Parses a CLI `--days` specification such as `mon-fri`, `sat,sun`, `weekdays`,
/// `weekends`, or `all`.
///
/// # Errors
/// Returns an error if the specification is empty or contains an unknown day.
pub fn parse_days_spec(spec: &str) -> Result<Vec<DayOfWeek>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("--days requires a day list such as mon-fri or sat,sun".to_owned());
    }
    let mut days = Vec::new();
    for part in trimmed.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("Invalid empty entry in --days.".to_owned());
        }
        match part.to_ascii_lowercase().as_str() {
            "all" | "everyday" | "daily" => days.extend(DayOfWeek::ALL),
            "weekdays" | "weekday" => days.extend(DayOfWeek::WEEKDAYS),
            "weekends" | "weekend" => days.extend(DayOfWeek::WEEKENDS),
            _ => {
                if let Some((start, end)) = part.split_once('-') {
                    let from = DayOfWeek::parse_token(start)?;
                    let to = DayOfWeek::parse_token(end)?;
                    let mut idx = from.index();
                    loop {
                        days.push(DayOfWeek::from_index(idx));
                        if idx == to.index() {
                            break;
                        }
                        idx = (idx + 1) % 7;
                    }
                } else {
                    days.push(DayOfWeek::parse_token(part)?);
                }
            }
        }
    }
    days.sort_unstable();
    days.dedup();
    if days.is_empty() {
        return Err("Select at least one day in --days.".to_owned());
    }
    Ok(days)
}

/// Parses a CLI `--hours` specification (`HH:MM-HH:MM` or shorthand `H-H`).
///
/// # Errors
/// Returns an error if either endpoint is missing or out of `00:00..=23:59`.
pub fn parse_hours_spec(spec: &str) -> Result<(String, String), String> {
    let trimmed = spec.trim();
    let Some((raw_start, raw_end)) = trimmed.split_once('-') else {
        return Err("--hours expects START-END in 24h time, e.g. 22:00-06:00".to_owned());
    };
    if raw_end.contains('-') {
        return Err("--hours expects a single START-END range, e.g. 22:00-06:00".to_owned());
    }
    let start = parse_flexible_time(raw_start)
        .ok_or_else(|| format!("Invalid start time '{raw_start}'. Use 24h HH:MM (00:00–23:59)."))?;
    let end = parse_flexible_time(raw_end)
        .ok_or_else(|| format!("Invalid end time '{raw_end}'. Use 24h HH:MM (00:00–23:59)."))?;
    Ok((format_minutes(start), format_minutes(end)))
}

pub(crate) fn parse_time_minutes(value: &str) -> Option<u16> {
    let trimmed = value.trim();
    let (h, m) = trimmed.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    if !h.bytes().all(|b| b.is_ascii_digit()) || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u16 = h.parse().ok()?;
    let minute: u16 = m.parse().ok()?;
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn parse_flexible_time(value: &str) -> Option<u16> {
    let trimmed = value.trim();
    if let Some((h, m)) = trimmed.split_once(':') {
        if !(1..=2).contains(&h.len())
            || m.len() != 2
            || !h.bytes().all(|b| b.is_ascii_digit())
            || !m.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let hour: u16 = h.parse().ok()?;
        let minute: u16 = m.parse().ok()?;
        (hour < 24 && minute < 60).then_some(hour * 60 + minute)
    } else {
        if !(1..=2).contains(&trimmed.len()) || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let hour: u16 = trimmed.parse().ok()?;
        (hour < 24).then_some(hour * 60)
    }
}

#[must_use]
pub fn format_minutes(minutes: u16) -> String {
    let clamped = minutes % MINUTES_PER_DAY;
    format!("{:02}:{:02}", clamped / 60, clamped % 60)
}

pub(super) fn format_days(days: &[DayOfWeek]) -> String {
    if days.len() == 7 {
        return "Every day".to_owned();
    }
    if days == DayOfWeek::WEEKDAYS {
        return "Mon–Fri".to_owned();
    }
    if days == DayOfWeek::WEEKENDS {
        return "Sat–Sun".to_owned();
    }
    days.iter()
        .map(|d| d.short_label())
        .collect::<Vec<_>>()
        .join(", ")
}
