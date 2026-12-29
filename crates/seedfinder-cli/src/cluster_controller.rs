//! One controller connection and one explicitly started CPU search per invocation.

mod status;

use std::collections::VecDeque;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::json;
use shpd_seedfinder_cluster::{self as cluster, ClusterSearch};
use shpd_seedfinder_core::auto_trinkets::SeedRecipe;
use shpd_seedfinder_core::catalog::item;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::results_export::MAX_RESULTS;
use shpd_seedfinder_core::search::{SearchOptions, StreamingSearchState as State};
use shpd_seedfinder_core::seed::TOTAL_SEEDS;

use self::status::{COMMANDS, Snapshot, request};
use super::cluster_input::{self, Event, Input, Role};
use super::{SearchStatistics, load_query, parse_flag, parse_worker_count, stderr_supports_color};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Options {
    items: PathBuf,
    workers: usize,
    seeds: u64,
    remote_only: bool,
}

pub(super) fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut args = arguments.iter().map(String::as_str);
    let mut controller = false;
    let mut items = None;
    let mut workers = None;
    let mut seeds = None;
    let mut remote_only = false;
    while let Some(arg) = args.next() {
        match arg {
            "--cluster-controller" => parse_flag(&mut controller, arg)?,
            "--remote-only" => parse_flag(&mut remote_only, arg)?,
            "--items" | "-i" if items.is_none() => {
                let path = args
                    .next()
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .ok_or("--items requires a JSON file path")?;
                items = Some(PathBuf::from(path));
            }
            "--workers" if workers.is_none() => {
                workers = Some(parse_worker_count(args.next().unwrap_or_default())?);
            }
            "--seeds" if seeds.is_none() => {
                seeds = Some(
                    args.next()
                        .and_then(|s| s.parse().ok())
                        .filter(|n| (1..=TOTAL_SEEDS).contains(n))
                        .ok_or_else(|| format!("--seeds must be between 1 and {TOTAL_SEEDS}"))?,
                );
            }
            _ => {
                return Err(
                    "--cluster-controller accepts --items, --workers, --seeds and --remote-only once each"
                        .to_owned(),
                );
            }
        }
    }
    Ok(Options {
        items: items.ok_or("--cluster-controller requires --items FILE")?,
        workers: workers
            .unwrap_or_else(SearchOptions::available_parallelism)
            .get(),
        seeds: seeds.unwrap_or(TOTAL_SEEDS),
        remote_only,
    })
}

pub(super) fn run(options: &Options) -> Result<(), String> {
    let query = load_query(&options.items)?;
    let Some((link, input)) = cluster_input::prompt(Role::Controller)? else {
        return Ok(());
    };
    let first = request(&json!({"type":"control","link":link.trim()}));
    drop(link);
    let mut search = None;
    let result = first.and_then(|view| monitor(view, &input, options, &query, &mut search));
    // Always flush confirmed matches, including when a snapshot or stdin failed.
    // Preserve the original controller error even if it cancelled the search.
    let finished = search.map_or(Ok(()), Run::finish);
    let _ = cluster::shutdown();
    result.and(finished)
}

fn monitor(
    mut view: Snapshot,
    input: &Input,
    options: &Options,
    query: &SearchQuery,
    search: &mut Option<Run>,
) -> Result<(), String> {
    if options.remote_only {
        view = request(&json!({"type":"local","enabled":false}))?;
    }
    let mut last = String::new();
    let mut invite_pending = false;
    let mut ready = false;
    let mut early = VecDeque::new();
    input.read_commands();
    loop {
        let status = view.summary();
        if status != last {
            eprintln!("{status}");
            last = status;
        }
        if !ready && view.state == "online" {
            eprintln!("{COMMANDS}");
            ready = true;
        }
        if invite_pending {
            if let Some(invite) = &view.invite {
                eprintln!("Invitation: {}", invite.link);
                invite_pending = false;
            } else if view.state != "online" {
                invite_pending = false;
            }
        }
        let wait = if invite_pending || !ready {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(1)
        };
        let event = if ready && !early.is_empty() {
            early.pop_front()
        } else {
            next_event(&input.events, search.as_mut(), wait)?
        };
        let line = match event {
            Some(Event::Line(line)) => line.map_err(|_| "could not read controller command")?,
            Some(Event::Stop) => "stop".to_owned(),
            None => String::new(),
        };
        match line.trim() {
            "" => {
                view = request(&json!({"type":"controller"}))?;
                if let Some(run) = search {
                    if run.search.state() != State::Running {
                        eprintln!("{}", view.summary());
                        return Ok(());
                    }
                }
            }
            "stop" => return Ok(()),
            // Honor stop and EOF during the handshake, but hold commands
            // piped alongside the link until the first roster arrives.
            _ if !ready => {
                if early.len() == 8 {
                    return Err("too many commands before the controller connected".to_owned());
                }
                early.push_back(Event::Line(Ok(line)));
            }
            "list" => {
                last.clear();
                view = request(&json!({"type":"controller"}))?;
            }
            "help" => eprintln!("{COMMANDS}"),
            _ if view.state != "online" => eprintln!("Wait for the controller to reconnect."),
            "start" if search.is_none() => *search = Some(Run::start(options, query)?),
            "start" => eprintln!("Search already started."),
            "invite" if invite_pending => eprintln!("Invitation pending."),
            command => match view.action(command) {
                Ok(action) => {
                    view = request(&action)?;
                    match command {
                        "invite" => invite_pending = true,
                        "revoke" => {
                            invite_pending = false;
                            eprintln!("Revocation requested.");
                        }
                        _ => {}
                    }
                }
                Err(message) => eprintln!("{message}"),
            },
        }
    }
}

// Poll snapshots once a second, but drain results promptly even with idle stdin.
fn next_event(
    events: &Receiver<Event>,
    mut run: Option<&mut Run>,
    wait: Duration,
) -> Result<Option<Event>, String> {
    let deadline = Instant::now() + wait;
    loop {
        let mut delay = deadline.saturating_duration_since(Instant::now());
        if let Some(run) = &mut run {
            let full = run.drain()?;
            if run.search.state() != State::Running {
                return Ok(None);
            }
            delay = if full {
                Duration::ZERO
            } else {
                delay.min(Duration::from_millis(50))
            };
        }
        match events.recv_timeout(delay) {
            Ok(event) => return Ok(Some(event)),
            Err(RecvTimeoutError::Disconnected) => return Ok(Some(Event::Stop)),
            Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

struct Run {
    search: ClusterSearch,
    started: Instant,
    matches: usize,
}

impl Run {
    fn start(options: &Options, query: &SearchQuery) -> Result<Self, String> {
        let started = Instant::now();
        let search = cluster::start_search(query, 0, options.seeds, options.workers)
            .map_err(|e| format!("could not start search: {e:?}"))?
            .ok_or("controller disconnected before the search started")?;
        eprintln!("Searching {} seeds from AAA-AAA-AAA", search.total());
        Ok(Self {
            search,
            started,
            matches: 0,
        })
    }

    fn drain(&mut self) -> Result<bool, String> {
        const BATCH: usize = 1024;
        let recipes = self.search.drain_recipes(BATCH);
        if recipes.is_empty() {
            return Ok(false);
        }
        let mut output = io::stdout().lock();
        for recipe in &recipes {
            write_recipe(&mut output, *recipe)
                .map_err(|e| format!("could not write matching seed: {e}"))?;
        }
        output
            .flush()
            .map_err(|e| format!("could not flush matching seeds: {e}"))?;
        self.matches += recipes.len();
        Ok(recipes.len() == BATCH)
    }

    fn finish(mut self) -> Result<(), String> {
        if !self.search.is_finished() {
            self.search.cancel();
        }
        while self.drain()? {}
        if self.matches == MAX_RESULTS && self.search.tested() < self.search.total() {
            eprintln!("Stopped at the limit of {MAX_RESULTS} matches.");
        }
        let stats = SearchStatistics {
            elapsed: self.started.elapsed(),
            seeds: self.search.tested(),
            matches: self.matches,
        };
        eprintln!("{}", stats.report(stderr_supports_color()));
        match self.search.state() {
            State::Completed | State::Cancelled => Ok(()),
            _ => Err("cluster search failed".to_owned()),
        }
    }
}

fn write_recipe(output: &mut impl io::Write, recipe: SeedRecipe) -> io::Result<()> {
    match recipe.trinket {
        Some(id) => writeln!(output, "{}\t{}", recipe.seed, item(id).stable_id),
        None => writeln!(output, "{}", recipe.seed),
    }
}

#[cfg(test)]
mod tests;
