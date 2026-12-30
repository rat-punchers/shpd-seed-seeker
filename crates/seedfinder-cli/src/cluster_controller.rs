//! One controller connection and one explicitly started CPU search per invocation.

mod options;
mod status;

use std::collections::VecDeque;
use std::io::{self, Write as _};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use serde_json::json;
use shpd_seedfinder_cluster::{self as cluster, ClusterSearch};
use shpd_seedfinder_core::auto_trinkets::SeedRecipe;
use shpd_seedfinder_core::catalog::item;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::results_export::MAX_RESULTS;
use shpd_seedfinder_core::search::StreamingSearchState as State;

pub(super) use self::options::{Options, parse};
use self::status::{COMMANDS, Snapshot, request};
use super::cluster_input::{self, Event, Input, Role};
use super::{SearchStatistics, load_query, stderr_supports_color};

pub(super) fn run(options: &Options) -> Result<(), String> {
    let query = load_query(&options.items)?;
    let (first, input) = if let Some(host) = &options.host {
        let input = Input::for_hosted()?;
        let first = request(&json!({"type":"host","host":host,"port":options.port}));
        (first, input)
    } else {
        let Some((link, input)) = cluster_input::prompt(Role::Controller)? else {
            return Ok(());
        };
        let first = request(&json!({"type":"control","link":link.trim()}));
        drop(link);
        (first, input)
    };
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
    let mut invite_requested_at: Option<Instant> = None;
    let mut ready = false;
    let mut early = VecDeque::new();
    input.read_commands();
    loop {
        if input.stopped() {
            return Ok(());
        }
        let status = view.summary();
        if status != last {
            eprintln!("{status}");
            last = status;
        }
        if !ready && view.state == "online" {
            eprintln!("{COMMANDS}");
            ready = true;
        }
        if let Some(message) = view.poll_invite(&mut invite_requested_at, Instant::now()) {
            eprintln!("{message}");
        }
        let wait = if invite_requested_at.is_some() || !ready {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(1)
        };
        let event = next_event(input, ready, &mut early, search.as_mut(), wait)?;
        if input.stopped() {
            return Ok(());
        }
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
            "invite" if invite_requested_at.is_some() => eprintln!("Invitation pending."),
            command => match view.action(command) {
                Ok(action) => {
                    view = request(&action)?;
                    match command {
                        "invite" if view.at_peer_limit() => {
                            eprintln!("Forget a helper before inviting another.");
                        }
                        "invite" => invite_requested_at = Some(Instant::now()),
                        "revoke" => {
                            invite_requested_at = None;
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
    input: &Input,
    ready: bool,
    early: &mut VecDeque<Event>,
    mut run: Option<&mut Run>,
    wait: Duration,
) -> Result<Option<Event>, String> {
    if input.stopped() {
        return Ok(Some(Event::Stop));
    }
    if ready && !early.is_empty() {
        return Ok(early.pop_front());
    }
    let deadline = Instant::now() + wait;
    loop {
        if input.stopped() {
            return Ok(Some(Event::Stop));
        }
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
        match input.events.recv_timeout(delay) {
            Ok(_) | Err(RecvTimeoutError::Timeout) if input.stopped() => {
                return Ok(Some(Event::Stop));
            }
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
