//! The same nonblocking search lifecycle as a standalone native session.
//! A cancelled run freezes its confirmed prefix before a successor can start.

use super::Controller;
use shpd_seedfinder_core::{
    auto_trinkets::SeedRecipe,
    feasibility::QueryPlan,
    json_query,
    query::SearchQuery,
    search::{ResumeCoverage, SearchError, StreamingSearchState as State},
    seed::TOTAL_SEEDS,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
};

struct Progress {
    state: State,
    tested: u64,
    prefix: u64,
    results: VecDeque<SeedRecipe>,
}

pub(super) struct Run {
    pub query: String,
    pub start: u64,
    pub len: u64,
    pub workers: usize,
    progress: Mutex<Progress>,
}

impl Run {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn running(&self) -> bool {
        self.progress().state == State::Running
    }

    pub fn draining(&self) -> bool {
        let progress = self.progress();
        progress.state == State::Completed && !progress.results.is_empty()
    }

    pub fn finish(&self, state: State) {
        let mut progress = self.progress();
        // Until the UI receives the last match it still sees a running search.
        // Remember a stop during that interval so a capped pass cannot reopen.
        if progress.state == State::Running
            || (progress.state == State::Completed
                && !progress.results.is_empty()
                && state != State::Completed)
        {
            progress.state = state;
        }
    }

    /// The resume hint, count and matching recipes must agree even when
    /// the frontend cancels concurrently with receipt of a remote batch.
    pub fn record(&self, prefix: u64, count: u64, recipes: Vec<SeedRecipe>) -> bool {
        let mut progress = self.progress();
        if progress.state != State::Running {
            return false;
        }
        progress.tested += count;
        progress.prefix = prefix;
        progress.results.extend(recipes);
        true
    }
}

/// A distributed native Find traversal. Drop or cancel to release all slots.
pub struct ClusterSearch(Arc<Run>);

/// Start the controller's next search, or return `None` for normal local Find.
/// The host only routes work. It never has to store a query or results.
///
/// # Errors
/// Rejects overlapping runs, invalid ranges, invalid queries and messages
/// too large to send safely to helpers.
pub fn start_search(
    query: &SearchQuery,
    start: u64,
    len: u64,
    workers: usize,
) -> Result<Option<ClusterSearch>, SearchError> {
    let Some(controller) = crate::current()
        .controller
        .as_ref()
        .filter(|c| c.active())
        .cloned()
    else {
        return Ok(None);
    };
    query.validate()?;
    if start >= TOTAL_SEEDS || len > TOTAL_SEEDS || workers == 0 {
        return Err(SearchError::InvalidSeedRange);
    }
    let query_json = json_query::encode(query).to_string();
    if serde_json::to_string(&query_json).map_or(true, |s| s.len() > 510 * 1024) {
        return Err(SearchError::WorkerPanicked);
    }
    let finished = len == 0 || QueryPlan::analyze(query).is_unsatisfiable();
    let run = Arc::new(Run {
        query: query_json,
        start,
        len,
        workers: workers.min(std::thread::available_parallelism().map_or(1, usize::from)),
        progress: Mutex::new(Progress {
            state: if finished {
                State::Completed
            } else {
                State::Running
            },
            tested: 0,
            prefix: 0,
            results: VecDeque::new(),
        }),
    });
    controller.attach(&run)?;
    Ok(Some(ClusterSearch(run)))
}

impl Controller {
    fn attach(&self, run: &Arc<Run>) -> Result<(), SearchError> {
        let mut app = self.shared.lock();
        if app.stopped || app.view.state == "error" {
            return Err(SearchError::WorkerPanicked);
        }
        if app.run.as_ref().is_some_and(|r| r.running()) {
            return Err(SearchError::AlreadyJoined);
        }
        app.view.begin(run.running());
        app.run = Some(Arc::clone(run));
        self.thread.unpark();
        Ok(())
    }
}

impl ClusterSearch {
    #[must_use]
    pub fn state(&self) -> State {
        let progress = self.0.progress();
        // Polling frontends stop draining at the first terminal status.
        if progress.results.is_empty() {
            progress.state
        } else {
            State::Running
        }
    }

    #[must_use]
    pub fn tested(&self) -> u64 {
        self.0.progress().tested
    }

    #[must_use]
    pub fn total(&self) -> u64 {
        self.0.len
    }

    #[must_use]
    pub fn resume_coverage(&self) -> ResumeCoverage {
        let prefix = self.0.progress().prefix;
        ResumeCoverage {
            position: (self.0.start + prefix) % TOTAL_SEEDS,
            remaining: self.0.len - prefix,
        }
    }

    #[must_use]
    pub fn drain_recipes(&self, maximum: usize) -> Vec<SeedRecipe> {
        let mut progress = self.0.progress();
        let count = maximum.min(progress.results.len());
        progress.results.drain(..count).collect()
    }

    pub fn cancel(&self) {
        self.0.finish(State::Cancelled);
    }

    #[must_use]
    pub fn is_finished(&self) -> bool {
        !self.0.running()
    }
}

impl Drop for ClusterSearch {
    fn drop(&mut self) {
        self.cancel();
    }
}
