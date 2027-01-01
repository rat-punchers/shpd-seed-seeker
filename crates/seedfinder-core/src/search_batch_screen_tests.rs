//! Differential and invariant tests for Stage-A chunked batch screening in
//! `search_parallel` and `StreamingSearchHandle` (capped <= 1,024 seeds).

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::challenges::Challenges;
use crate::json_query;
use crate::main_world::CanonicalMainWorldGenerator;
use crate::model::GeneratedWorld;
use crate::query::SearchQuery;
use crate::search::{
    FloorGate, ResumeCoverage, SearchOptions, SearchProgress, StreamingSearchHandle,
    StreamingSearchState, WorldGenerator, search_parallel, spawn_partial_streaming_search,
    spawn_streaming_search,
};
use crate::seed::DungeonSeed;

/// Canonical wrapper whose `uses_canonical_before_run_init()` is `false`,
/// exercising the unscreened baseline path for differential parity checks.
struct UnscreenedCanonical(Challenges);

impl WorldGenerator for UnscreenedCanonical {
    fn generate(&self, seed: DungeonSeed, max_depth: u8) -> GeneratedWorld {
        CanonicalMainWorldGenerator::with_challenges(self.0).generate(seed, max_depth)
    }

    fn generate_batch_gated(
        &self,
        seeds: &[DungeonSeed],
        max_depth: u8,
        gate: &dyn FloorGate,
    ) -> Vec<Option<GeneratedWorld>> {
        CanonicalMainWorldGenerator::with_challenges(self.0)
            .generate_batch_gated(seeds, max_depth, gate)
    }
}

/// Opt-in canonical wrapper counting `generate_batch_gated` calls.
struct CountingCanonical(AtomicU64);

impl WorldGenerator for CountingCanonical {
    fn generate(&self, seed: DungeonSeed, max_depth: u8) -> GeneratedWorld {
        CanonicalMainWorldGenerator.generate(seed, max_depth)
    }

    fn generate_batch_gated(
        &self,
        seeds: &[DungeonSeed],
        max_depth: u8,
        gate: &dyn FloorGate,
    ) -> Vec<Option<GeneratedWorld>> {
        self.0.fetch_add(1, Ordering::Relaxed);
        CanonicalMainWorldGenerator.generate_batch_gated(seeds, max_depth, gate)
    }

    fn uses_canonical_before_run_init(&self) -> bool {
        true
    }
}

fn finish_stream(handle: &StreamingSearchHandle) -> Vec<GeneratedWorld> {
    let mut out = Vec::new();
    while !handle.is_finished() {
        out.extend(handle.drain_results(usize::MAX));
        std::thread::yield_now();
    }
    out.extend(handle.drain_results(usize::MAX));
    out
}

fn decode(json: &str) -> SearchQuery {
    json_query::decode(json).unwrap()
}

fn stage_a_queries() -> Vec<(&'static str, SearchQuery)> {
    vec![
        (
            "four_trinkets",
            decode(
                r#"{"max_depth":7,"floor_requirements":[{"depth":4,"feeling":"grass"},{"depth":7,"feeling":"dark"}],"requirements":[{"kind":"trinket","item":"dimensional_sundial"},{"kind":"trinket","item":"rat_skull"},{"kind":"trinket","item":"parchment_scrap"},{"kind":"trinket","item":"petrified_seed"}]}"#,
            ),
        ),
        (
            "feelings_first_trinket",
            decode(
                r#"{"max_depth":4,"floor_requirements":[{"depth":4,"feeling":"dark"}],"requirements":[{"kind":"trinket","item":"dimensional_sundial","trinket_transmutations":1}]}"#,
            ),
        ),
        (
            "trinket_only_check5",
            decode(
                r#"{"max_depth":3,"requirements":[{"kind":"trinket","item":"eye_of_newt","trinket_transmutations":1},{"kind":"ring"}]}"#,
            ),
        ),
        (
            "feelings_only",
            decode(
                r#"{"max_depth":2,"floor_requirements":[{"depth":2,"feeling":"water"}],"requirements":[{"kind":"ring"}]}"#,
            ),
        ),
    ]
}

#[test]
fn parallel_and_streaming_batch_screening_match_unscreened_canonical() {
    let options = SearchOptions {
        start_seed: 1_000,
        end_seed_exclusive: 1_512,
        workers: NonZeroUsize::new(2).unwrap(),
        chunk_size: NonZeroUsize::new(4).unwrap(),
        max_results: NonZeroUsize::MAX,
    };
    for (name, query) in stage_a_queries() {
        let baseline = UnscreenedCanonical(query.challenges);
        let canonical = CanonicalMainWorldGenerator::with_challenges(query.challenges);
        let expected =
            search_parallel(&baseline, &query, options, &SearchProgress::default()).unwrap();
        let actual =
            search_parallel(&canonical, &query, options, &SearchProgress::default()).unwrap();
        assert_eq!(actual.tested, 512, "{name}");
        assert_eq!(actual.worlds, expected.worlds, "parallel mismatch: {name}");

        let handle = spawn_streaming_search(&Arc::new(canonical), query.clone(), options).unwrap();
        let mut streamed = finish_stream(&handle);
        streamed.sort_by_key(|world| world.seed);
        assert_eq!(handle.state(), StreamingSearchState::Completed, "{name}");
        assert_eq!(handle.tested(), expected.tested, "stream tested: {name}");
        assert_eq!(handle.resume_coverage().remaining, 0, "{name}");
        assert_eq!(streamed, expected.worlds, "stream worlds: {name}");
    }
}

#[test]
fn empty_stage_a_chunks_skip_world_generation() {
    let query = stage_a_queries().into_iter().next().unwrap().1;
    let counting = CountingCanonical(AtomicU64::new(0));
    let options = SearchOptions {
        start_seed: 0,
        end_seed_exclusive: 1_024,
        workers: NonZeroUsize::MIN,
        chunk_size: NonZeroUsize::new(4).unwrap(),
        max_results: NonZeroUsize::MAX,
    };
    let result = search_parallel(&counting, &query, options, &SearchProgress::default()).unwrap();
    assert_eq!(result.tested, 1_024);
    assert!(counting.0.load(Ordering::Relaxed) <= 2);
}

#[test]
fn parallel_stage_a_obeys_max_results_and_cancellation() {
    let query = decode(r#"{"max_depth":1,"requirements":[{"kind":"trinket","item":"rat_skull"}]}"#);
    let options = SearchOptions {
        start_seed: 0,
        end_seed_exclusive: 1_024,
        workers: NonZeroUsize::MIN,
        chunk_size: NonZeroUsize::new(4).unwrap(),
        max_results: NonZeroUsize::new(3).unwrap(),
    };
    let result = search_parallel(
        &CanonicalMainWorldGenerator,
        &query,
        options,
        &SearchProgress::default(),
    )
    .unwrap();
    assert_eq!(result.worlds.len(), 3);
    assert_eq!(
        result.tested,
        result.worlds.last().unwrap().seed.value() + 1
    );

    let cancelled = SearchProgress::default();
    cancelled.cancel();
    let aborted =
        search_parallel(&CanonicalMainWorldGenerator, &query, options, &cancelled).unwrap();
    assert!(aborted.worlds.is_empty());
    assert_eq!(aborted.tested, 0);
}

#[test]
fn streaming_stage_a_capped_passes_preserve_disjoint_coverage_across_wrap() {
    let query = decode(r#"{"max_depth":3,"requirements":[{"kind":"trinket","item":"rat_skull"}]}"#);
    let base = SearchOptions {
        start_seed: 5_000,
        end_seed_exclusive: 5_160,
        workers: NonZeroUsize::new(2).unwrap(),
        chunk_size: NonZeroUsize::new(4).unwrap(),
        max_results: NonZeroUsize::MAX,
    };
    let expected: BTreeMap<u64, GeneratedWorld> = search_parallel(
        &UnscreenedCanonical(Challenges::NONE),
        &query,
        base,
        &SearchProgress::default(),
    )
    .unwrap()
    .worlds
    .into_iter()
    .map(|world| (world.seed.value(), world))
    .collect();
    assert!(expected.len() > 12);

    let capped = SearchOptions {
        max_results: NonZeroUsize::new(5).unwrap(),
        ..base
    };
    let generator = Arc::new(CanonicalMainWorldGenerator);
    let mut coverage = ResumeCoverage {
        position: capped.end_seed_exclusive - 7,
        remaining: capped.end_seed_exclusive - capped.start_seed,
    };
    let mut actual = BTreeMap::new();
    while coverage.remaining > 0 {
        let handle = spawn_partial_streaming_search(
            &generator,
            query.clone(),
            capped,
            coverage.position,
            coverage.remaining,
        )
        .unwrap();
        let batch = finish_stream(&handle);
        assert_eq!(handle.state(), StreamingSearchState::Completed);
        let cap_bound = capped.max_results.get() + capped.workers.get() * capped.chunk_size.get();
        assert!(handle.accepted() < u64::try_from(cap_bound).unwrap());
        let prev_len = actual.len();
        for world in batch {
            assert!(actual.insert(world.seed.value(), world).is_none());
        }
        assert_eq!(
            u64::try_from(actual.len() - prev_len).unwrap(),
            handle.accepted()
        );
        let next = handle.resume_coverage();
        assert_eq!(handle.tested(), coverage.remaining - next.remaining);
        assert!(next.remaining < coverage.remaining);
        coverage = next;
    }
    assert_eq!(actual, expected);
}

#[test]
fn streaming_ramped_stride_still_respects_max_results_overshoot_bound() {
    // `max_results = 20 > cap_guard = 16` allows `StreamingStride` to ramp past
    // `chunk_size`, yet slice-level checks keep overshoot <= `workers * chunk_size`.
    let query = decode(r#"{"max_depth":1,"requirements":[{"kind":"trinket","item":"rat_skull"}]}"#);
    let capped = SearchOptions {
        start_seed: 0,
        end_seed_exclusive: 512,
        workers: NonZeroUsize::new(2).unwrap(),
        chunk_size: NonZeroUsize::new(4).unwrap(),
        max_results: NonZeroUsize::new(20).unwrap(),
    };
    let unlimited = SearchOptions {
        max_results: NonZeroUsize::MAX,
        ..capped
    };
    let expected: BTreeMap<u64, GeneratedWorld> = search_parallel(
        &UnscreenedCanonical(Challenges::NONE),
        &query,
        unlimited,
        &SearchProgress::default(),
    )
    .unwrap()
    .worlds
    .into_iter()
    .map(|w| (w.seed.value(), w))
    .collect();
    let generator = Arc::new(CanonicalMainWorldGenerator);
    let mut cov = ResumeCoverage {
        position: 0,
        remaining: 512,
    };
    let mut actual = BTreeMap::new();
    while cov.remaining > 0 {
        let h = spawn_partial_streaming_search(
            &generator,
            query.clone(),
            capped,
            cov.position,
            cov.remaining,
        )
        .unwrap();
        let batch = finish_stream(&h);
        assert!(h.accepted() <= 28);
        for w in batch {
            assert!(actual.insert(w.seed.value(), w).is_none());
        }
        cov = h.resume_coverage();
    }
    assert_eq!(actual, expected);
}
