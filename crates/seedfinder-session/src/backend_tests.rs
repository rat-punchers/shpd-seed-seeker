use super::*;
use crate::{
    ERROR_NONE, ERROR_SEARCH_WORKER_FAILED, NativeSession, STATE_FAILED, STATE_RUNNING, gpu,
};
use shpd_seedfinder_core::{seed::DungeonSeed, wire::decode_query};
use std::collections::VecDeque;
use std::sync::Mutex;

struct FakeClusterSearch {
    state: Mutex<StreamingSearchState>,
    results: Mutex<VecDeque<SeedRecipe>>,
    cancelled: AtomicBool,
    local_enabled: AtomicBool,
}

impl FakeClusterSearch {
    fn with_recipes(recipes: Vec<SeedRecipe>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(StreamingSearchState::Running),
            results: Mutex::new(recipes.into()),
            cancelled: AtomicBool::new(false),
            local_enabled: AtomicBool::new(true),
        })
    }

    fn remaining_recipes(&self) -> usize {
        self.results.lock().unwrap().len()
    }
}

impl ClusterSource for Arc<FakeClusterSearch> {
    fn state(&self) -> StreamingSearchState {
        // Mirrors `ClusterSearch::state()`: stays `Running` while queued
        // recipes remain undrained, even after cancellation.
        if self.results.lock().unwrap().is_empty() {
            *self.state.lock().unwrap()
        } else {
            StreamingSearchState::Running
        }
    }

    fn local_enabled(&self) -> bool {
        self.local_enabled.load(Ordering::Acquire)
    }

    fn tested(&self) -> u64 {
        2
    }

    fn total(&self) -> u64 {
        10
    }

    fn resume_coverage(&self) -> ResumeCoverage {
        ResumeCoverage {
            position: 2,
            remaining: 8,
        }
    }

    fn drain_recipes(&self, maximum: usize) -> Vec<SeedRecipe> {
        let mut results = self.results.lock().unwrap();
        let count = maximum.min(results.len());
        results.drain(..count).collect()
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        *self.state.lock().unwrap() = StreamingSearchState::Cancelled;
    }

    fn is_finished(&self) -> bool {
        *self.state.lock().unwrap() != StreamingSearchState::Running
    }
}

fn session_with_failing_replay() -> (NativeSession, Arc<FakeClusterSearch>) {
    let query = decode_query(br#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let fake = FakeClusterSearch::with_recipes(vec![
        SeedRecipe {
            seed: DungeonSeed::new(510).unwrap(),
            trinket: None,
        },
        SeedRecipe {
            seed: DungeonSeed::new(511).unwrap(),
            trinket: None,
        },
    ]);
    let depth = OnceLock::new();
    // Invalid depth forces `generate_main_world_with_trinket` to fail.
    let _ = depth.set(0);
    let session = NativeSession::wrap(query, gpu::SessionGpuHandle::disabled(), |query| {
        Backend::Cluster {
            search: Box::new(Arc::clone(&fake)),
            query,
            depth,
            replay_failed: AtomicBool::new(false),
        }
    });
    (session, fake)
}

#[test]
fn drain_worlds_replay_failure_immediately_fails_status_and_stops_reconstructing() {
    let (session, fake) = session_with_failing_replay();
    assert_eq!(session.status()[0], STATE_RUNNING);
    assert_eq!(session.status()[3], ERROR_NONE);
    assert_eq!(session.take_failure_diagnostic(), None);

    // Drain 1 of 2 recipes so `fake.state()` remains `Running` after cancel.
    assert!(session.drain_worlds(1).is_empty());
    assert!(fake.cancelled.load(Ordering::Acquire));
    assert_eq!(fake.state(), StreamingSearchState::Running);
    assert_eq!(fake.remaining_recipes(), 1);

    // `status()` must report failure immediately rather than hanging in Running.
    let status = session.status();
    assert_eq!(status[0], STATE_FAILED);
    assert_eq!(status[3], ERROR_SEARCH_WORKER_FAILED);
    assert_eq!(
        session.take_failure_diagnostic().as_deref(),
        Some("Could not reconstruct a distributed search result.")
    );
    assert_eq!(session.take_failure_diagnostic(), None);

    // Subsequent drains must not consume or reconstruct remaining recipes.
    assert!(session.drain_worlds(1).is_empty());
    assert!(matches!(
        session.drain_matches(1),
        Err(PollError::WorkerPanicked)
    ));
    assert!(matches!(
        session.drain_recipes(1),
        Err(PollError::WorkerPanicked)
    ));
    assert!(matches!(session.poll(1), Err(PollError::WorkerPanicked)));
    assert_eq!(fake.remaining_recipes(), 1);
}

#[test]
fn drain_matches_replay_failure_marks_failed_and_stops_reconstructing() {
    let (session, fake) = session_with_failing_replay();
    assert!(matches!(
        session.drain_matches(1),
        Err(PollError::WorkerPanicked)
    ));
    assert!(fake.cancelled.load(Ordering::Acquire));
    assert_eq!(session.status()[0], STATE_FAILED);
    assert_eq!(
        session.take_failure_diagnostic().as_deref(),
        Some("Could not reconstruct a distributed search result.")
    );
    assert!(session.drain_worlds(1).is_empty());
    assert_eq!(fake.remaining_recipes(), 1);
}

#[test]
fn remote_only_cluster_converts_starting_and_active_gpu_status_to_idle() {
    let query = decode_query(br#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let fake = FakeClusterSearch::with_recipes(Vec::new());
    fake.local_enabled.store(false, Ordering::Release);
    for (state, screened, passed) in [
        (gpu::GpuState::Starting, 128, 4),
        (gpu::GpuState::Active, 4096, 12),
    ] {
        fake.local_enabled.store(false, Ordering::Release);
        let underlying = gpu::GpuStatus {
            state,
            reason: gpu::GpuReason::None,
            screened,
            passed,
        };
        let session = NativeSession::wrap(
            query.clone(),
            gpu::SessionGpuHandle::with_test_status(underlying),
            |query| Backend::Cluster {
                search: Box::new(Arc::clone(&fake)),
                query,
                depth: OnceLock::new(),
                replay_failed: AtomicBool::new(false),
            },
        );
        assert_eq!(
            session.gpu_status(),
            gpu::GpuStatus {
                state: gpu::GpuState::Idle,
                reason: gpu::GpuReason::None,
                screened,
                passed,
            }
        );

        // Enabling local scanning exposes the underlying state again.
        fake.local_enabled.store(true, Ordering::Release);
        assert_eq!(session.gpu_status(), underlying);
    }

    // Non-Starting/Active states stay untouched even when local scanning is disabled.
    fake.local_enabled.store(false, Ordering::Release);
    let off = gpu::GpuStatus {
        state: gpu::GpuState::Off,
        reason: gpu::GpuReason::None,
        screened: 0,
        passed: 0,
    };
    let off_session = NativeSession::wrap(
        query,
        gpu::SessionGpuHandle::with_test_status(off),
        |query| Backend::Cluster {
            search: Box::new(Arc::clone(&fake)),
            query,
            depth: OnceLock::new(),
            replay_failed: AtomicBool::new(false),
        },
    );
    assert_eq!(off_session.gpu_status(), off);
}
