//! Headless native helper. Pairing and all network/engine work belong to the
//! shared helper. The CLI only owns its lifetime and displays its snapshots.

use std::time::{Duration, Instant};

use shpd_seedfinder_cluster::{self as cluster, Snapshot};
use shpd_seedfinder_core::search::SearchOptions;

use super::cluster_input::{self, Event, Input, Role};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Options {
    name: String,
    capacity: usize,
}

fn default_name() -> String {
    let host = std::process::Command::new("hostname")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    let name = host.trim().split('.').next().unwrap_or_default();
    if valid_name(name) {
        name.to_owned()
    } else {
        "Seed Seeker".to_owned()
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.encode_utf16().count() <= 40 && !name.chars().any(char::is_control)
}

pub(super) fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut args = arguments.iter().map(String::as_str);
    let mut worker = false;
    let mut name = None;
    let mut workers = None;
    let max = SearchOptions::available_parallelism().get().min(32);
    while let Some(arg) = args.next() {
        match arg {
            "--cluster-worker" => super::parse_flag(&mut worker, arg)?,
            "--name" if name.is_none() => {
                let label = args.next().unwrap_or_default().trim();
                if label.starts_with('-') || !valid_name(label) {
                    return Err("--name requires a label of 1 to 40 UTF-16 code units".to_owned());
                }
                name = Some(label.to_owned());
            }
            "--workers" if workers.is_none() => {
                let value = args.next().unwrap_or_default();
                let count = super::parse_worker_count(value)?.get();
                if count > max || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(format!(
                        "--workers must be between 1 and {max} on this machine"
                    ));
                }
                workers = Some(count);
            }
            // Avoid echoing arguments that may contain an invitation.
            _ => {
                return Err("--cluster-worker accepts only one --name and one --workers".to_owned());
            }
        }
    }
    Ok(Options {
        name: name.unwrap_or_else(default_name),
        capacity: workers.unwrap_or(1),
    })
}

pub(super) fn run(options: &Options) -> Result<(), String> {
    let Some((link, input)) = cluster_input::prompt(Role::Helper)? else {
        return Ok(());
    };
    let first = cluster::join(link.trim(), &options.name, options.capacity);
    drop(link);
    if let Some(error) = first.error {
        return Err(error);
    }
    eprintln!("Press Ctrl+C to stop and unpair.");
    let result = monitor(first, &input);
    let _ = cluster::shutdown();
    result
}

fn wait_for_stop(input: &Input, wait: Duration) -> bool {
    if input.stopped() {
        return true;
    }
    matches!(input.events.recv_timeout(wait), Ok(Event::Stop)) || input.stopped()
}

fn monitor(mut view: Snapshot, input: &Input) -> Result<(), String> {
    let mut last = String::new();
    let mut tested = 0;
    let mut printed = Instant::now();
    loop {
        if input.stopped() {
            eprintln!(
                "Stopped · {}",
                totals(&cluster::status(), tested, printed.elapsed())
            );
            return Ok(());
        }
        let label = format!(
            "{} · {} · {}/{} workers ({} active)",
            view.name, view.state, view.workers, view.capacity, view.active
        );
        if label != last || printed.elapsed() >= Duration::from_secs(5) {
            eprintln!("{label} · {}", totals(&view, tested, printed.elapsed()));
            last = label;
            tested = view.tested;
            printed = Instant::now();
        }
        if let Some(error) = view.error {
            return Err(error);
        }
        if view.state == "idle" {
            return Ok(());
        }
        if wait_for_stop(input, Duration::from_secs(1)) {
            eprintln!(
                "Stopped · {}",
                totals(&cluster::status(), tested, printed.elapsed())
            );
            return Ok(());
        }
        view = cluster::status();
    }
}

fn totals(view: &Snapshot, tested: u64, elapsed: Duration) -> String {
    // A short assignment can finish before the shared helper samples its first rate.
    #[allow(clippy::cast_precision_loss)]
    let rate = if matches!(view.state, "ready" | "searching")
        && view.rate == 0.0
        && view.tested > tested
        && !elapsed.is_zero()
    {
        (view.tested - tested) as f64 / elapsed.as_secs_f64()
    } else {
        view.rate
    };
    format!(
        "{rate:.1} seeds/s · {} tested · {} matches",
        view.tested, view.matches
    )
}

#[cfg(test)]
mod tests {
    use super::{Duration, Options, SearchOptions, Snapshot, totals, valid_name};
    use crate::{Command, help, parse_args};

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().copied().map(str::to_owned))
    }

    #[test]
    fn reports_short_scans_before_the_first_rate_sample() {
        let mut view = Snapshot {
            state: "ready",
            name: "Desk".to_owned(),
            workers: 1,
            capacity: 2,
            active: 0,
            tested: 132,
            matches: 6,
            rate: 0.0,
            error: None,
        };
        assert_eq!(
            totals(&view, 100, Duration::from_secs(2)),
            "16.0 seeds/s · 132 tested · 6 matches"
        );
        view.rate = 19.5;
        assert!(totals(&view, 100, Duration::from_secs(2)).starts_with("19.5 seeds/s"));
        view.state = "disabled";
        view.rate = 0.0;
        assert!(totals(&view, 100, Duration::from_secs(2)).starts_with("0.0 seeds/s"));
    }

    #[test]
    fn defaults_to_one_worker_and_accepts_options_in_any_order() {
        let Ok(Command::ClusterWorker(default)) = parse(&["--cluster-worker"]) else {
            panic!("expected a cluster worker");
        };
        assert_eq!(default.capacity, 1);
        assert!(valid_name(&default.name));
        let capacity = SearchOptions::available_parallelism().get().min(32);
        let label = "🌱".repeat(20);
        assert_eq!(
            parse(&[
                "--workers",
                &capacity.to_string(),
                "--cluster-worker",
                "--name",
                &format!(" {label} ")
            ]),
            Ok(Command::ClusterWorker(Options {
                name: label,
                capacity
            }))
        );
        assert!(help().contains("--cluster-worker [--name LABEL] [--workers WORKERS]"));
        assert!(help().contains("link from Environments on stdin"));
    }

    #[test]
    fn rejects_invalid_labels_counts_and_conflicting_modes() {
        assert!(parse(&["--name", "Desk"]).is_err());
        for args in [
            &["--cluster-worker"][..],
            &["--name"],
            &["--name", "   "],
            &["--name", "two\nlines"],
            &["--name", &"🌱".repeat(21)],
            &["--name", "a", "--name", "b"],
            &["--workers"],
            &["--workers", "0"],
            &["--workers", "+1"],
            &["--workers", "1.5"],
            &["--workers", "33"],
            &["--workers", "1", "--workers", "2"],
            &["--daily"],
            &["--scout", "ABC-DEF-GHI"],
            &["--items", "query.json"],
            &["--benchmark"],
            &["--output", "file"],
            &["--json"],
            &["--random-start"],
            &["--gpu"],
            &["--no-gpu"],
            &["--gpu-batch", "1"],
            &["--gpu-info"],
            &["-h"],
            &["-V"],
        ] {
            let args = [&["--cluster-worker"][..], args].concat();
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn never_quotes_misplaced_links() {
        let link = "http://127.0.0.1/join#join=private";
        for args in [
            vec![link],
            vec!["--cluster-worker", link],
            vec!["--cluster-worker", "--name", link],
            vec!["--gpu", link, "--cluster-worker"],
            vec!["--cluster-worker=private"],
            vec!["--cluster-worker", "--link=private"],
        ] {
            let error = parse(&args).unwrap_err();
            assert!(!error.contains("private"));
        }
    }

    #[test]
    fn stop_flag_preempts_worker_wait() {
        use std::sync::{Arc, atomic::AtomicBool, mpsc};
        let (sender, events) = mpsc::sync_channel(1);
        sender
            .try_send(super::Event::Line(Ok("ignored\n".to_owned())))
            .unwrap();
        let stopped = Arc::new(AtomicBool::new(true));
        let input = super::Input::for_test(events, sender, stopped);
        assert!(super::wait_for_stop(&input, Duration::from_secs(10)));
        assert!(input.stopped());
    }
}
