//! The same nonblocking search lifecycle as a standalone native session.
//! A cancelled run freezes its confirmed prefix before a successor can start.

use super::{Controller, Status};
use shpd_seedfinder_core::{
    auto_trinkets::{self, SeedRecipe},
    feasibility::QueryPlan,
    json_query,
    main_world::generate_main_world_with_trinket,
    query::SearchQuery,
    search::{FloorGate, ResumeCoverage, Screener, SearchError, StreamingSearchState as State},
    seed::TOTAL_SEEDS,
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

struct Progress {
    state: State,
    tested: u64,
    prefix: u64,
    results: VecDeque<SeedRecipe>,
}

pub(super) struct Run {
    pub query: String,
    pub search: SearchQuery,
    pub plan: QueryPlan,
    pub start: u64,
    pub len: u64,
    pub workers: usize,
    pub screener: Option<Arc<dyn Screener>>,
    local_enabled: AtomicBool,
    screener_ended: AtomicBool,
    progress: Mutex<Progress>,
}

impl Run {
    pub fn verify_match(&self, recipe: SeedRecipe) -> bool {
        let expected = self.plan.selected_trinket(recipe.seed);
        let allowed = if auto_trinkets::enabled(&self.search) {
            recipe.trinket.is_none() || recipe.trinket == expected
        } else {
            recipe.trinket == expected
        };
        if !allowed {
            return false;
        }
        generate_main_world_with_trinket(
            recipe.seed,
            self.plan.generation_depth(),
            self.search.challenges,
            recipe.trinket,
        )
        .is_ok_and(|world| self.search.matches(&world))
    }
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn running(&self) -> bool {
        self.progress().state == State::Running
    }

    pub fn set_local_enabled(&self, enabled: bool) {
        self.local_enabled.store(enabled, Ordering::Release);
    }

    pub fn end_screener(&self) {
        if !self.screener_ended.swap(true, Ordering::AcqRel)
            && let Some(s) = &self.screener
        {
            s.wake();
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.on_search_end()));
        }
    }

    #[cfg(test)]
    pub fn new_for_test(query: &SearchQuery, start: u64, len: u64, workers: usize) -> Arc<Self> {
        Arc::new(Self {
            query: json_query::encode(query).to_string(),
            search: query.clone(),
            plan: QueryPlan::analyze(query),
            start,
            len,
            workers,
            screener: None,
            local_enabled: AtomicBool::new(true),
            screener_ended: AtomicBool::new(false),
            progress: Mutex::new(Progress {
                state: State::Running,
                tested: 0,
                prefix: 0,
                results: VecDeque::new(),
            }),
        })
    }

    #[cfg(test)]
    pub fn state_for_test(&self) -> State {
        self.progress().state
    }

    pub fn draining(&self) -> bool {
        let progress = self.progress();
        progress.state == State::Completed && !progress.results.is_empty()
    }

    pub fn finish(&self, state: State) {
        {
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
        if state != State::Running
            && let Some(s) = &self.screener
        {
            s.wake();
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
///
/// # Errors
/// Rejects overlapping runs, invalid ranges, invalid queries and oversized messages.
pub fn start_search(
    query: &SearchQuery,
    start: u64,
    len: u64,
    workers: usize,
) -> Result<Option<ClusterSearch>, SearchError> {
    start_search_with_screener(query, start, len, workers, None)
}

/// Start the controller's next search with an optional Stage-A [`Screener`]
/// used only when local scanning is enabled.
///
/// # Errors
/// Rejects overlapping runs, invalid ranges, invalid queries and oversized messages.
pub fn start_search_with_screener(
    query: &SearchQuery,
    start: u64,
    len: u64,
    workers: usize,
    screener: Option<Arc<dyn Screener>>,
) -> Result<Option<ClusterSearch>, SearchError> {
    let Some(controller) = crate::current().controller.clone() else {
        return Ok(None);
    };
    match controller.status() {
        Status::Active => {}
        Status::Observed => return Ok(None),
        Status::Dropped => return Err(SearchError::WorkerPanicked),
    }
    query.validate()?;
    if start >= TOTAL_SEEDS || len > TOTAL_SEEDS || workers == 0 {
        return Err(SearchError::InvalidSeedRange);
    }
    let query_json = json_query::encode(query).to_string();
    if serde_json::to_string(&query_json).map_or(true, |s| s.len() > 510 * 1024) {
        return Err(SearchError::WorkerPanicked);
    }
    let plan = QueryPlan::analyze(query);
    let finished = len == 0 || plan.is_unsatisfiable();
    let run = Arc::new(Run {
        query: query_json,
        search: query.clone(),
        plan,
        start,
        len,
        workers: workers.min(
            crate::wire::MAX_WORKERS
                .max(std::thread::available_parallelism().map_or(1, usize::from)),
        ),
        screener,
        local_enabled: AtomicBool::new(true),
        screener_ended: AtomicBool::new(false),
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
    if finished {
        run.end_screener();
    }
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
        run.set_local_enabled(app.view.local);
        app.view.begin(run.running());
        app.run = Some(Arc::clone(run));
        self.thread.unpark();
        Ok(())
    }
}

impl ClusterSearch {
    #[must_use]
    pub fn local_enabled(&self) -> bool {
        self.0.local_enabled.load(Ordering::Acquire)
    }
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
