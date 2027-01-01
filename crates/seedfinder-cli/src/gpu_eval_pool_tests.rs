use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::main_world::CanonicalMainWorldGenerator;
use shpd_seedfinder_core::model::GeneratedWorld;
use shpd_seedfinder_core::search::{SearchProgress, WorldGenerator};
use shpd_seedfinder_core::seed::DungeonSeed;

use super::VerifyContext;

/// Panics on the pool's worker thread. The caller's thread waits for that, so
/// the worker always claims part of the first job.
struct PanicsOnWorker {
    caller: ThreadId,
    panicked: AtomicBool,
}

impl WorldGenerator for PanicsOnWorker {
    fn generate(&self, seed: DungeonSeed, max_depth: u8) -> GeneratedWorld {
        if std::thread::current().id() != self.caller {
            self.panicked.store(true, Ordering::Release);
            panic!("generation failed");
        }
        let started = Instant::now();
        while !self.panicked.load(Ordering::Acquire) && started.elapsed() < Duration::from_secs(10)
        {
            std::thread::yield_now();
        }
        CanonicalMainWorldGenerator.generate(seed, max_depth)
    }
}

#[test]
fn a_worker_panic_ends_the_search_instead_of_hanging_the_next_wave() {
    let query =
        json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"weapon"}]}"#).unwrap();
    let plan = QueryPlan::analyze(&query);
    let generator = PanicsOnWorker {
        caller: std::thread::current().id(),
        panicked: AtomicBool::new(false),
    };
    let progress = SearchProgress::default();
    let verify = VerifyContext {
        generator: &generator,
        query: &query,
        plan: &plan,
        gen_depth: plan.generation_depth(),
        workers: NonZeroUsize::new(2).unwrap(),
        progress: &progress,
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        verify.with_pool(|pool| {
            let mut matches = 0;
            // Two waves: without the check, the second waits forever.
            pool.verify_unscreened_range(0, 128, 64, usize::MAX, &mut matches, &mut |_| Ok(()))
        })
    }));
    assert!(generator.panicked.load(Ordering::Acquire));
    assert!(result.is_err());
}
