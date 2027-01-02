//! Headless native helper. Auto-discovers LAN/Tailnet controllers or joins
//! an explicit `--host` address directly without invite links.

use crate::Palette;
use crate::gpu_config::{GpuOptions, parse_helper_flag};
use std::io::{self, IsTerminal as _};
use std::time::{Duration, Instant};

use shpd_seedfinder_cluster::{self as cluster, Snapshot};

use super::cluster_input::{self, Event, Input};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Options {
    host: Option<String>,
    interactive: bool,
    name: String,
    capacity: usize,
    pub(super) gpu: GpuOptions,
}

fn default_name() -> String {
    "Seed Seeker".to_owned()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.encode_utf16().count() <= 40 && !name.chars().any(char::is_control)
}

pub(super) fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut args = arguments.iter().map(String::as_str).peekable();
    let mut gpu = GpuOptions::default();
    let mut worker = false;
    let mut host = None;
    let mut interactive = false;
    let mut name = None;
    let mut workers = None;
    let max = cluster::MAX_WORKERS;
    while let Some(arg) = args.next() {
        if let Some(used) = parse_helper_flag(&mut gpu, arg, args.peek().copied())? {
            args.by_ref().take(used).for_each(drop);
            continue;
        }
        match arg {
            "--cluster-worker" => super::parse_flag(&mut worker, arg)?,
            "--interactive" | "-i" if host.is_none() => super::parse_flag(&mut interactive, arg)?,
            "--host" if host.is_none() && !interactive => {
                let value = args
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .ok_or("--host requires a host address or origin")?;
                host = Some(value.to_owned());
            }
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
                    return Err(format!("--workers must be between 1 and {max}"));
                }
                workers = Some(count);
            }
            _ => {
                return Err(
                    "--cluster-worker accepts --host or --interactive, --name, --workers and --gpu or --no-gpu once each"
                        .to_owned(),
                );
            }
        }
    }
    Ok(Options {
        host,
        interactive,
        name: name.unwrap_or_else(default_name),
        capacity: workers.unwrap_or(1),
        gpu,
    })
}

fn resolve_target(options: &Options) -> Result<Option<(String, Input)>, String> {
    if options.interactive {
        let Some(address) = crate::picker::pick()? else {
            return Ok(None);
        };
        return Ok(Some((address, Input::for_hosted()?)));
    }
    if let Some(host) = &options.host {
        let input = Input::for_hosted()?;
        return Ok(Some((host.clone(), input)));
    }
    if !io::stdin().is_terminal() {
        return cluster_input::prompt_address("Host address");
    }
    let Palette {
        title,
        accent,
        shattered,
        reset,
        ..
    } = Palette::stderr();
    eprintln!("Searching for controllers on {accent}LAN{reset} and {accent}Tailnet{reset}…");
    let hosts: Vec<_> = cluster::discover()
        .into_iter()
        .filter(|h| h.compatible)
        .collect();
    if hosts.len() == 1 {
        let only = &hosts[0];
        eprintln!(
            "Found {title}{}{reset} ({shattered}{}{reset}, {accent}{}{reset}) — joining.",
            only.name, only.origin, only.source
        );
        let input = Input::for_hosted()?;
        return Ok(Some((only.origin.clone(), input)));
    }
    if hosts.len() > 1 {
        eprintln!("{title}Controllers found:{reset}");
        for (i, host) in hosts.iter().enumerate() {
            eprintln!(
                "  {title}{}.{reset} {} ({shattered}{}{reset}, {accent}{}{reset})",
                i + 1,
                host.name,
                host.origin,
                host.source
            );
        }
        let Some((choice, input)) =
            cluster_input::prompt_address("Choose a number or enter a host address")?
        else {
            return Ok(None);
        };
        let trimmed = choice.trim();
        if let Ok(index) = trimmed.parse::<usize>()
            && let Some(selected) = index.checked_sub(1).and_then(|i| hosts.get(i))
        {
            return Ok(Some((selected.origin.clone(), input)));
        }
        return Ok(Some((trimmed.to_owned(), input)));
    }
    crate::terminal::warn("No controllers found automatically.");
    cluster_input::prompt_address("Controller address (e.g. 192.168.1.20:46003)")
}

pub(super) fn run(options: &Options) -> Result<(), String> {
    options.gpu.configure_helper()?;
    let Some((address, input)) = resolve_target(options)? else {
        return Ok(());
    };
    let first = cluster::join(address.trim(), &options.name, options.capacity);
    if let Some(error) = first.error {
        return Err(error);
    }
    let Palette { label, reset, .. } = Palette::stderr();
    eprintln!("Press {label}Ctrl+C{reset} to stop helping.");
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
    let colors = Palette::stderr();
    let Palette {
        title,
        value,
        reset,
        ..
    } = colors;
    let mut last = String::new();
    let mut tested = 0;
    let mut printed = Instant::now();
    loop {
        if input.stopped() {
            eprintln!(
                "{title}Stopped{reset} · {}",
                totals(colors, &cluster::status(), tested, printed.elapsed())
            );
            return Ok(());
        }
        let label = format!(
            "{title}{}{reset} · {} · {value}{}/{}{reset} workers ({value}{}{reset} active)",
            view.name,
            colors.state(view.state),
            view.workers,
            view.capacity,
            view.active
        );
        if label != last || printed.elapsed() >= Duration::from_secs(5) {
            eprintln!(
                "{label} · {}",
                totals(colors, &view, tested, printed.elapsed())
            );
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
                "{title}Stopped{reset} · {}",
                totals(colors, &cluster::status(), tested, printed.elapsed())
            );
            return Ok(());
        }
        view = cluster::status();
    }
}

fn totals(colors: Palette, view: &Snapshot, tested: u64, elapsed: Duration) -> String {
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
    colors.totals(rate, view.tested, view.matches)
}

#[cfg(test)]
mod tests;
