//! CPU fallback tests for [`screen_windows`] with a scripted screener.

use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::ops::Range;

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::main_world::CanonicalMainWorldGenerator;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::{SearchProgress, WorldGenerator as _};
use shpd_seedfinder_core::seed::DungeonSeed;
use shpd_seedfinder_gpu::GpuError;

use super::{WindowScreener, screen_windows};
use crate::gpu_eval::VerifyContext;
use crate::gpu_search::GpuRunStats;

const WINDOW: u64 = 32;
const WINDOWS: u64 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Call {
    Submit(u64),
    Finish(u64),
}

/// Screens perfectly from a known match list until it reaches `fail_at`.
struct Scripted<'a> {
    matching: &'a [DungeonSeed],
    fail_at: Option<Call>,
    calls: &'a RefCell<Vec<Call>>,
    window: u64,
}

impl Scripted<'_> {
    fn step(&self, call: Call) -> Result<(), GpuError> {
        self.calls.borrow_mut().push(call);
        if self.fail_at == Some(call) {
            return Err(GpuError::DeviceLost("scripted".into()));
        }
        Ok(())
    }
}

impl WindowScreener for Scripted<'_> {
    type Pending = Range<u64>;

    fn submit(&mut self, range: &Range<u64>) -> Result<Range<u64>, GpuError> {
        self.step(Call::Submit(range.start / self.window))?;
        Ok(range.clone())
    }

    fn finish(&mut self, range: Range<u64>) -> Result<Vec<u32>, GpuError> {
        self.step(Call::Finish(range.start / self.window))?;
        Ok(self
            .matching
            .iter()
            .filter(|seed| range.contains(&seed.value()))
            .map(|seed| u32::try_from(seed.value() - range.start).unwrap())
            .collect())
    }
}

struct Fixture {
    query: SearchQuery,
    plan: QueryPlan,
    matching: Vec<DungeonSeed>,
}

struct Run {
    result: Result<GpuRunStats, String>,
    found: Vec<DungeonSeed>,
    calls: Vec<Call>,
    warnings: Vec<String>,
}

impl Fixture {
    fn new() -> Self {
        let query = json_query::decode(
            r#"{"max_depth":2,"requirements":[{"item":"mimic_tooth","select_trinket":true}]}"#,
        )
        .unwrap();
        let plan = QueryPlan::analyze(&query);
        let matching: Vec<_> = (0..WINDOW * WINDOWS)
            .map(|value| DungeonSeed::new(value).unwrap())
            .filter(|&seed| {
                let world = CanonicalMainWorldGenerator.generate(seed, plan.generation_depth());
                query.matches(&world)
            })
            .collect();
        assert!(matching.len() > 10, "query too rare: {}", matching.len());
        Self {
            query,
            plan,
            matching,
        }
    }

    fn run_with_gate(
        &self,
        fail_at: Option<Call>,
        strict: bool,
        max_results: usize,
        window: u64,
        windows: u64,
        gain_gate: impl FnMut(u64, usize) -> bool,
    ) -> Run {
        let calls = RefCell::new(Vec::new());
        let (mut found, mut warnings) = (Vec::new(), Vec::new());
        let progress = SearchProgress::default();
        let generator = CanonicalMainWorldGenerator;
        let result = screen_windows(
            Scripted {
                matching: &self.matching,
                fail_at,
                calls: &calls,
                window,
            },
            strict,
            gain_gate,
            &VerifyContext {
                generator: &generator,
                query: &self.query,
                plan: &self.plan,
                gen_depth: self.plan.generation_depth(),
                workers: NonZeroUsize::new(2).unwrap(),
                progress: &progress,
            },
            (0..windows).map(|i| i * window..(i + 1) * window),
            max_results,
            |message| warnings.push(message.to_owned()),
            |seeds| {
                found.extend_from_slice(seeds);
                Ok(())
            },
        );
        Run {
            result,
            found,
            calls: calls.into_inner(),
            warnings,
        }
    }

    fn run(&self, fail_at: Option<Call>, strict: bool, max_results: usize) -> Run {
        self.run_with_gate(fail_at, strict, max_results, WINDOW, WINDOWS, |_, _| true)
    }
}

#[test]
fn healthy_gpu_prefetches_one_window_and_never_warns() {
    use Call::{Finish, Submit};
    let fixture = Fixture::new();
    let run = fixture.run(None, false, usize::MAX);
    let stats = run.result.unwrap();
    assert_eq!(run.found, fixture.matching);
    assert_eq!(
        run.calls,
        [
            Submit(0),
            Submit(1),
            Finish(0),
            Submit(2),
            Finish(1),
            Submit(3),
            Finish(2),
            Submit(4),
            Finish(3),
            Finish(4),
        ]
    );
    assert_eq!(stats.tested, WINDOW * WINDOWS);
    assert_eq!(
        stats.pruned,
        WINDOW * WINDOWS - fixture.matching.len() as u64
    );
    assert!(run.warnings.is_empty(), "{:?}", run.warnings);
}

#[test]
fn auto_mode_finishes_on_the_cpu_with_the_same_matches_in_order() {
    let fixture = Fixture::new();
    for window in 0..WINDOWS {
        for fail_at in [Call::Submit(window), Call::Finish(window)] {
            let run = fixture.run(Some(fail_at), false, usize::MAX);
            let stats = run.result.unwrap();
            assert_eq!(run.found, fixture.matching, "{fail_at:?}");
            assert_eq!(stats.tested, WINDOW * WINDOWS, "{fail_at:?}");
            assert_eq!(stats.matches, fixture.matching.len(), "{fail_at:?}");
            assert_eq!(run.calls.last(), Some(&fail_at), "GPU used after failing");
            assert_eq!(run.warnings.len(), 1, "{fail_at:?}: {:?}", run.warnings);
            assert!(run.warnings[0].contains("continuing on the CPU"));
        }
    }
}

#[test]
fn auto_mode_fallback_respects_the_result_limit() {
    let fixture = Fixture::new();
    let limit = fixture.matching.len() - 1;
    let run = fixture.run(Some(Call::Finish(0)), false, limit);
    assert_eq!(run.found, fixture.matching[..limit]);
    assert_eq!(
        run.result.unwrap().tested,
        fixture.matching[limit - 1].value() + 1
    );
}

#[test]
fn explicit_mode_stops_at_the_first_gpu_error() {
    let fixture = Fixture::new();
    for (fail_at, step) in [
        (Call::Submit(0), "dispatch"),
        (Call::Submit(2), "dispatch"),
        (Call::Finish(1), "readback"),
    ] {
        let run = fixture.run(Some(fail_at), true, usize::MAX);
        let error = run.result.unwrap_err();
        assert!(
            error.starts_with(&format!("GPU preflight {step} failed: ")),
            "{error}"
        );
        assert_eq!(run.calls.last(), Some(&fail_at));
        assert!(run.warnings.is_empty(), "{:?}", run.warnings);
    }
}

#[test]
fn measured_gain_gate_hands_off_silently_in_auto_mode_but_not_strict() {
    use Call::{Finish, Submit};
    let query = json_query::decode(
        r#"{"max_depth":2,"requirements":[{"item":"mimic_tooth","select_trinket":true}]}"#,
    )
    .unwrap();
    let plan = QueryPlan::analyze(&query);
    let total = 1_024_u64;
    let matching: Vec<_> = (0..total)
        .map(|v| DungeonSeed::new(v).unwrap())
        .filter(|&seed| {
            let world = CanonicalMainWorldGenerator.generate(seed, plan.generation_depth());
            query.matches(&world)
        })
        .collect();
    let fixture = Fixture {
        query,
        plan,
        matching,
    };

    // Window 0 has 512 seeds (>= MIN_MEASURED_GAIN_WINDOW). Failing the gate drops GPU
    // silently without submitting window 1, and finishes on CPU with exact matches.
    let auto_drop = fixture.run_with_gate(None, false, usize::MAX, 512, 2, |_, _| false);
    let stats = auto_drop.result.unwrap();
    assert_eq!(auto_drop.calls, [Submit(0), Finish(0)]);
    assert!(auto_drop.warnings.is_empty(), "{:?}", auto_drop.warnings);
    assert_eq!(auto_drop.found, fixture.matching);
    assert_eq!(stats.tested, total);

    // Passing the gate prefetches window 1 right after window 0 finishes.
    let auto_keep = fixture.run_with_gate(None, false, usize::MAX, 512, 2, |_, _| true);
    assert_eq!(
        auto_keep.calls,
        [Submit(0), Finish(0), Submit(1), Finish(1)]
    );
    assert_eq!(auto_keep.found, fixture.matching);

    // Strict mode ignores the gain gate and prefetches window 1 immediately.
    let strict_run = fixture.run_with_gate(None, true, usize::MAX, 512, 2, |_, _| false);
    assert_eq!(
        strict_run.calls,
        [Submit(0), Submit(1), Finish(0), Finish(1)]
    );
    assert_eq!(strict_run.found, fixture.matching);
}
