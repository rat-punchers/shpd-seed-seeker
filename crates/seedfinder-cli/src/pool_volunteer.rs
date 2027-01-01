//! Headless Seed Guild volunteer daemon (`seed-seeker volunteer`).

use crate::Palette;
use shpd_seedfinder_cluster::pool::{self, PoolConfig, PoolStats};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Options {
    pub origin: String,
    pub workers: usize,
}

fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

pub(super) fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut args = arguments.iter().map(String::as_str);
    let mut seen_cmd = false;
    let mut workers = None;
    let mut origin = None;
    let max = shpd_seedfinder_cluster::MAX_WORKERS;
    while let Some(arg) = args.next() {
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
                let value = args.next().unwrap_or_default().trim();
                if value.is_empty() || value.starts_with('-') {
                    return Err("--url requires an http(s) origin".to_owned());
                }
                pool::pool_ws_url(value).map_err(str::to_owned)?;
                origin = Some(value.to_owned());
            }
            _ => {
                return Err("volunteer accepts only [--workers N] [--url URL]".to_owned());
            }
        }
    }
    Ok(Options {
        origin: origin.unwrap_or_else(|| pool::DEFAULT_ORIGIN.to_owned()),
        workers: workers.unwrap_or_else(default_workers),
    })
}

pub(super) fn run(options: &Options) -> Result<(), String> {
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
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        eprintln!(
            "\n{title}Seed Guild volunteer{reset}  ·  {value}{workers}{reset} worker{plural}\n{accent}{origin}{reset}  ·  {label}Ctrl+C{reset} to stop\n"
        );
    } else {
        eprintln!(
            "Seed Guild volunteer · {workers} worker{plural} · {origin} · Press Ctrl+C to stop."
        );
    }
    let cfg = PoolConfig {
        origin: options.origin.clone(),
        workers: options.workers,
        proof: None,
    };
    let mut last_state = "";
    let mut last_print = Instant::now();
    let result = pool::run_volunteer(&cfg, &stop, |stats: &PoolStats| {
        if stats.error.is_some()
            || stats.state != last_state
            || last_print.elapsed() >= Duration::from_secs(5)
        {
            eprintln!("{}", status(stats, colors));
            last_state = stats.state;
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
mod tests {
    use super::{Options, Palette, PoolStats, status};
    use crate::{Command, help, parse_args};

    #[test]
    fn volunteer_output_sanitizes_remote_errors_before_styling() {
        let mut stats = PoolStats {
            state: "standby",
            volunteers: 1,
            matches: 1, // Guild test packets can produce a match.
            ..Default::default()
        };
        assert_eq!(
            status(&stats, Palette::default()),
            "Seed Guild · standby · 1 volunteer · 0.0 seeds/s · 0 tested"
        );
        assert!(!status(&stats, Palette::new(true)).contains("match"));
        stats.error = Some("\x1b[31mOffline\x1b[0m".into());
        let text = status(&stats, Palette::new(true));
        assert!(!text.contains("\x1b[31m"));
        assert!(text.contains("reconnecting"));
        assert!(text.contains("Offline"));
    }

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().copied().map(str::to_owned))
    }

    #[test]
    fn parses_volunteer_defaults_and_options() {
        let Ok(Command::Volunteer(opts)) = parse(&["volunteer", "--workers", "4"]) else {
            panic!("expected volunteer command");
        };
        assert_eq!(
            opts,
            Options {
                origin: shpd_seedfinder_cluster::pool::DEFAULT_ORIGIN.to_owned(),
                workers: 4,
            }
        );
        let Ok(Command::Volunteer(custom)) = parse(&[
            "volunteer",
            "--url",
            "http://127.0.0.1:46000",
            "--workers",
            "2",
        ]) else {
            panic!("expected custom volunteer command");
        };
        assert_eq!(custom.origin, "http://127.0.0.1:46000");
        assert_eq!(custom.workers, 2);
        assert!(help().contains("seed-seeker volunteer"));
    }

    #[test]
    fn rejects_invalid_volunteer_args() {
        assert!(parse(&["volunteer", "--workers", "0"]).is_err());
        assert!(parse(&["volunteer", "--url", "http://example.com"]).is_err());
        assert!(parse(&["volunteer", "--unknown"]).is_err());
    }
}
