//! A standalone search queues generated worlds. The controller queues
//! finished recipes, including the outcome of automatic trinket verification.

use super::PollError;
use shpd_seedfinder_cluster::ClusterSearch;
use shpd_seedfinder_core::{
    auto_trinkets::{self, SeedRecipe, TrinketSearchMatch},
    feasibility::QueryPlan,
    main_world::generate_main_world_with_trinket,
    model::GeneratedWorld,
    query::SearchQuery,
    search::{ResumeCoverage, StreamingSearchHandle, StreamingSearchState, WorldGenerator},
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

type FinishMatches = dyn Fn(Vec<GeneratedWorld>) -> Vec<TrinketSearchMatch> + Send + Sync;

pub(super) trait ClusterSource: Send + Sync {
    fn state(&self) -> StreamingSearchState;
    fn local_enabled(&self) -> bool;
    fn tested(&self) -> u64;
    fn total(&self) -> u64;
    fn resume_coverage(&self) -> ResumeCoverage;
    fn drain_recipes(&self, maximum: usize) -> Vec<SeedRecipe>;
    fn cancel(&self);
    #[cfg(test)]
    fn is_finished(&self) -> bool;
}

impl ClusterSource for ClusterSearch {
    fn state(&self) -> StreamingSearchState {
        Self::state(self)
    }

    fn local_enabled(&self) -> bool {
        Self::local_enabled(self)
    }

    fn tested(&self) -> u64 {
        Self::tested(self)
    }

    fn total(&self) -> u64 {
        Self::total(self)
    }

    fn resume_coverage(&self) -> ResumeCoverage {
        Self::resume_coverage(self)
    }

    fn drain_recipes(&self, maximum: usize) -> Vec<SeedRecipe> {
        Self::drain_recipes(self, maximum)
    }

    fn cancel(&self) {
        Self::cancel(self);
    }

    #[cfg(test)]
    fn is_finished(&self) -> bool {
        Self::is_finished(self)
    }
}

pub(super) enum Backend {
    Local {
        search: StreamingSearchHandle,
        finish_matches: Box<FinishMatches>,
    },
    Cluster {
        search: Box<dyn ClusterSource>,
        query: SearchQuery,
        depth: OnceLock<u8>,
        replay_failed: AtomicBool,
    },
}

impl Backend {
    pub fn local<G: WorldGenerator + Send + 'static>(
        search: StreamingSearchHandle,
        generator: &Arc<G>,
        query: SearchQuery,
    ) -> Self {
        let generator = Arc::clone(generator);
        let plan = QueryPlan::analyze(&query);
        Self::Local {
            search,
            finish_matches: Box::new(move |worlds| {
                auto_trinkets::finish_matches(generator.as_ref(), &query, &plan, worlds)
            }),
        }
    }

    pub fn cluster(search: ClusterSearch, query: SearchQuery) -> Self {
        Self::Cluster {
            search: Box::new(search),
            query,
            // GTK and packet callers need no second query plan.
            depth: OnceLock::new(),
            replay_failed: AtomicBool::new(false),
        }
    }

    pub fn mark_replay_failed(&self) {
        if let Self::Cluster {
            search,
            replay_failed,
            ..
        } = self
        {
            replay_failed.store(true, Ordering::Release);
            search.cancel();
        }
    }

    pub fn progress(&self) -> (StreamingSearchState, u64, u64) {
        match self {
            Self::Local { search, .. } => (search.state(), search.tested(), search.total()),
            Self::Cluster {
                search,
                replay_failed,
                ..
            } => {
                let state = if replay_failed.load(Ordering::Acquire) {
                    StreamingSearchState::Failed
                } else {
                    search.state()
                };
                (state, search.tested(), search.total())
            }
        }
    }

    pub fn resume_coverage(&self) -> ResumeCoverage {
        match self {
            Self::Local { search, .. } => search.resume_coverage(),
            Self::Cluster { search, .. } => search.resume_coverage(),
        }
    }

    pub fn cluster_local_enabled(&self) -> Option<bool> {
        match self {
            Self::Local { .. } => None,
            Self::Cluster { search, .. } => Some(search.local_enabled()),
        }
    }

    pub fn cancel(&self) {
        match self {
            Self::Local { search, .. } => search.cancel(),
            Self::Cluster { search, .. } => search.cancel(),
        }
    }

    pub fn drain_matches(&self, maximum: usize) -> Result<Vec<TrinketSearchMatch>, PollError> {
        match self {
            Self::Local {
                search,
                finish_matches,
            } => Ok(finish_matches(search.drain_results(maximum))),
            Self::Cluster {
                search,
                query,
                depth,
                replay_failed,
            } => {
                if replay_failed.load(Ordering::Acquire) {
                    return Err(PollError::WorkerPanicked);
                }
                search
                    .drain_recipes(maximum)
                    .into_iter()
                    .map(|recipe| {
                        let world = generate_main_world_with_trinket(
                            recipe.seed,
                            *depth.get_or_init(|| QueryPlan::analyze(query).generation_depth()),
                            query.challenges,
                            recipe.trinket,
                        )
                        .map_err(|_| PollError::WorkerPanicked)?;
                        Ok(TrinketSearchMatch { recipe, world })
                    })
                    .collect()
            }
        }
    }

    #[cfg(test)]
    pub fn is_finished(&self) -> bool {
        match self {
            Self::Local { search, .. } => search.is_finished(),
            Self::Cluster {
                search,
                replay_failed,
                ..
            } => replay_failed.load(Ordering::Acquire) || search.is_finished(),
        }
    }
}

#[cfg(test)]
#[path = "backend_tests.rs"]
mod tests;
