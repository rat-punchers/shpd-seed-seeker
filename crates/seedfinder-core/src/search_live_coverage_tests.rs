//! Coverage read while a search is still running.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::search_screener_tests::{ModGenerator, ring_query};
use super::*;

const SEEDS: u64 = 65_536;

/// Remembers which synthetic worlds exist. They cost next to nothing, so the
/// search spends its time claiming, which is when a snapshot could overshoot.
struct RecordingGenerator {
    worlds: ModGenerator,
    generated: Vec<AtomicBool>,
}

impl WorldGenerator for RecordingGenerator {
    fn generate(&self, seed: DungeonSeed, max_depth: u8) -> GeneratedWorld {
        let world = self.worlds.generate(seed, max_depth);
        self.generated[usize::try_from(seed.value()).unwrap()].store(true, Ordering::Release);
        world
    }
}

/// Hands every other window back to the workers.
struct HalfScreener(AtomicU64);

impl Screener for HalfScreener {
    fn next_window_size(&self, _stop: &AtomicBool) -> Option<u32> {
        Some(16)
    }

    fn screen_window(&self, _start: u64, count: u32, _stop: &AtomicBool) -> ScreenOutcome {
        if self.0.fetch_add(1, Ordering::Relaxed).is_multiple_of(2) {
            ScreenOutcome::Screened((0..count).collect())
        } else {
            ScreenOutcome::Fallback
        }
    }
}

#[test]
fn running_coverage_never_includes_a_seed_without_an_outcome() {
    for screened in [false, true] {
        let generator = Arc::new(RecordingGenerator {
            worlds: ModGenerator {
                modulus: 1_009,
                delay: Duration::ZERO,
            },
            generated: (0..SEEDS).map(|_| AtomicBool::new(false)).collect(),
        });
        let options = SearchOptions {
            start_seed: 0,
            end_seed_exclusive: SEEDS,
            workers: NonZeroUsize::new(8).unwrap(),
            chunk_size: NonZeroUsize::MIN,
            max_results: NonZeroUsize::MAX,
        };
        let screener = screened.then(|| Arc::new(HalfScreener(AtomicU64::new(0))) as _);
        let search = spawn_partial_streaming_search_with_screener(
            &generator,
            ring_query(),
            options,
            0,
            SEEDS,
            screener,
        )
        .unwrap();
        let (mut covered, mut matches) = (0, 0);
        loop {
            let finished = search.is_finished();
            let prefix = usize::try_from(SEEDS - search.resume_coverage().remaining).unwrap();
            // Look at the latest claims first, before they can catch up.
            for seed in (covered..prefix).rev() {
                let generated = generator.generated[seed].load(Ordering::Acquire);
                assert!(generated, "seed {seed} of a prefix of {prefix}");
            }
            covered = covered.max(prefix);
            matches += search.drain_results(usize::MAX).len() as u64;
            if finished {
                break;
            }
        }
        assert_eq!(covered as u64, SEEDS);
        assert_eq!(matches, SEEDS.div_ceil(1_009));
    }
}
