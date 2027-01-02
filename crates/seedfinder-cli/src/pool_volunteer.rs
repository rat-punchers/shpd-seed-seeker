//! Headless Seed Guild volunteer daemon (`seed-seeker volunteer`).

use crate::Palette;
use crate::gpu_config::{GpuOptions, parse_helper_flag};
use shpd_seedfinder_cluster::pool::{self, PoolConfig, PoolStats};
use shpd_seedfinder_cluster::schedule::{self, DayOfWeek, VolunteerSchedule};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Options {
    pub origin: String,
    pub workers: usize,
    pub schedule: VolunteerSchedule,
    pub gpu: GpuOptions,
}

fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

fn next_value<'a>(
    args: &mut impl Iterator<Item = &'a str>,
    err: &'static str,
) -> Result<&'a str, String> {
    let value = args.next().unwrap_or_default().trim();
    if value.is_empty() || value.starts_with('-') {
        return Err(err.to_owned());
    }
    Ok(value)
}

pub(super) fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut args = arguments.iter().map(String::as_str).peekable();
    let mut gpu = GpuOptions::default();
    let (mut seen_cmd, mut workers, mut origin, mut days, mut hours) =
        (false, None, None, None, None);
    let max = shpd_seedfinder_cluster::MAX_WORKERS;
    while let Some(arg) = args.next() {
        if let Some(used) = parse_helper_flag(&mut gpu, arg, args.peek().copied())? {
            args.by_ref().take(used).for_each(drop);
            continue;
        }
        match arg {
            "volunteer" | "--volunteer" if !seen_cmd => seen_cmd = true,
            "--workers" if workers.is_none() => {
                let value = args.next().unwrap_or_default();
                let count = super::parse_worker_count(value)?.get();
                if count > max || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(format!("--workers must be between 1 and {max}"));
                }
                workers = Some(count);
            }
            "--url" if origin.is_none() => {
                let value = next_value(&mut args, "--url requires an http(s) origin")?;
                pool::pool_ws_url(value).map_err(str::to_owned)?;
                origin = Some(value.to_owned());
            }
            "--days" if days.is_none() => {
                let value = next_value(
                    &mut args,
                    "--days requires a day list such as mon-fri or sat,sun",
                )?;
                days = Some(schedule::parse_days_spec(value)?);
            }
            "--hours" if hours.is_none() => {
                let value = next_value(
                    &mut args,
                    "--hours requires a 24h START-END window such as 22:00-06:00",
                )?;
                hours = Some(schedule::parse_hours_spec(value)?);
            }
            _ => {
                return Err(
                    "volunteer accepts only [--workers N] [--url URL] [--days SPEC] [--hours START-END] [--gpu [MODE] | --no-gpu]"
                        .to_owned(),
                );
            }
        }
    }
    let schedule = match (days, hours) {
        (None, None) => VolunteerSchedule::default(),
        (days, hours) => {
            let (start, end) = hours.unwrap_or_else(|| ("00:00".to_owned(), "00:00".to_owned()));
            VolunteerSchedule {
                enabled: true,
                days: days.unwrap_or_else(|| DayOfWeek::ALL.to_vec()),
                start,
                end,
            }
            .validated()?
        }
    };
    Ok(Options {
        origin: origin.unwrap_or_else(|| pool::DEFAULT_ORIGIN.to_owned()),
        workers: workers.unwrap_or_else(default_workers),
        schedule,
        gpu,
    })
}

pub(super) fn run(options: &Options) -> Result<(), String> {
    options.gpu.configure_helper()?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    ctrlc::set_handler(move || {
        flag.store(true, Ordering::Relaxed);
    })
    .map_err(|e| format!("could not install shutdown handler: {e}"))?;

    let colors = Palette::stderr();
    let Palette {
        title,
        label,
        value,
        accent,
        reset,
        ..
    } = colors;
    let plural = if options.workers == 1 { "" } else { "s" };
    let origin = pool::sanitize_remote_text(&options.origin, 200);
    let workers = options.workers;
    let sched_text = options
        .schedule
        .enabled
        .then(|| format!("{} local", options.schedule.summary()));
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        let sched = sched_text.as_deref().map_or(String::new(), |s| {
            format!("  ·  {label}Schedule:{reset} {value}{s}{reset}")
        });
        eprintln!(
            "\n{title}Seed Guild volunteer{reset}  ·  {value}{workers}{reset} worker{plural}\n{accent}{origin}{reset}{sched}  ·  {label}Ctrl+C{reset} to stop\n"
        );
    } else {
        let sched = sched_text
            .as_deref()
            .map_or(String::new(), |s| format!(" · Schedule: {s}"));
        eprintln!(
            "Seed Guild volunteer · {workers} worker{plural} · {origin}{sched} · Press Ctrl+C to stop."
        );
    }
    let cfg = PoolConfig {
        origin: options.origin.clone(),
        workers: options.workers,
        proof: None,
        schedule: options.schedule.clone(),
    };
    let mut last_state = "";
    let mut last_next: Option<String> = None;
    let mut last_print = Instant::now();
    let result = pool::run_volunteer(&cfg, &stop, |stats: &PoolStats| {
        let interval = if stats.state == "scheduled" {
            Duration::from_secs(60)
        } else {
            Duration::from_secs(5)
        };
        if stats.error.is_some()
            || stats.state != last_state
            || stats.next_window != last_next
            || last_print.elapsed() >= interval
        {
            eprintln!("{}", status(stats, colors));
            last_state = stats.state;
            last_next.clone_from(&stats.next_window);
            last_print = Instant::now();
        }
    });
    eprintln!("{label}Volunteer stopped.{reset}");
    result.map_err(|message| pool::sanitize_remote_text(&message, 200))
}

fn status(stats: &PoolStats, colors: Palette) -> String {
    let Palette {
        label,
        value,
        reset,
        ..
    } = colors;
    let details = if let Some(message) = &stats.error {
        colors.paint(colors.warning, pool::sanitize_remote_text(message, 200))
    } else if stats.state == "scheduled" {
        let until = stats.next_window.as_deref().map_or_else(
            || "outside schedule".to_owned(),
            |window| format!("resumes {value}{window}{reset} local"),
        );
        format!("{until} · {value}{}{reset} tested", stats.tested)
    } else {
        let plural = if stats.volunteers == 1 { "" } else { "s" };
        format!(
            "{value}{}{reset} volunteer{plural} · {}",
            stats.volunteers,
            colors.progress(stats.rate, stats.tested)
        )
    };
    let phase = if stats.error.is_some() {
        "reconnecting"
    } else {
        stats.state
    };
    format!(
        "{label}Seed Guild{reset} · {} · {details}",
        colors.state(phase)
    )
}

#[cfg(test)]
#[path = "pool_volunteer_tests.rs"]
mod tests;
