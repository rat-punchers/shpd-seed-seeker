use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::catalog::{ItemId, ItemKind};
use crate::challenges::Challenges;
use crate::model::{Accessibility, GeneratedWorld, ItemSource, WorldItem};
use crate::query::{EffectRequirement, Requirement, TierRequirement, UpgradeRequirement};
use crate::quests::QuestSummary;
use crate::run::RingGems;

pub(super) struct ModGenerator {
    pub(super) modulus: u64,
    pub(super) delay: Duration,
}

impl WorldGenerator for ModGenerator {
    fn generate(&self, seed: DungeonSeed, _max_depth: u8) -> GeneratedWorld {
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        let mut items = Vec::new();
        if seed.value() % self.modulus == 0 {
            items.push(WorldItem {
                item: ItemId::RingHaste,
                depth: 1,
                upgrade: 0,
                effect: None,
                cursed: false,
                source: ItemSource::Heap,
                accessibility: Accessibility::Independent,
                secret: false,
            });
        }
        GeneratedWorld {
            seed,
            items,
            feelings: Vec::new(),
            floor_rooms: Vec::new(),
            artifact_decks: Vec::new(),
            quests: QuestSummary::default(),
            ring_gems: RingGems::UNSHUFFLED,
        }
    }
}

pub(super) fn ring_query() -> SearchQuery {
    SearchQuery {
        floor_requirements: Vec::new(),
        auto_apply_trinket: false,
        arcane_resin_filter: crate::query::ArcaneResinFilter::default(),
        arcane_resin_auto: false,
        arcane_resin: 0,
        requirements: vec![Requirement {
            kind: ItemKind::Ring,
            weapon_category: None,
            item: None,
            tier: TierRequirement::Any,
            upgrade: UpgradeRequirement::Any,
            effect: EffectRequirement::Any,
            require_uncursed: false,
            select_trinket: false,
            trinket_transmutations: 0,
            artifact_transmutations: 0,
            blanket: false,
            allow_extra_copies: false,
            exclude_resin: false,
            source: None,
            identity_group: None,
            max_depth: None,
            alternative_group: None,
            level_sum: None,
        }],
        max_depth: 1,
        challenges: Challenges::NONE,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    }
}

fn test_options(max_results: usize) -> SearchOptions {
    SearchOptions {
        start_seed: 0,
        end_seed_exclusive: 512,
        workers: NonZeroUsize::new(2).unwrap(),
        chunk_size: NonZeroUsize::new(4).unwrap(),
        max_results: NonZeroUsize::new(max_results).unwrap(),
    }
}

struct MockScreener {
    window_size: u32,
    modulus: u64,
    fallback_every: usize,
    panic_on_call: Option<usize>,
    calls: AtomicUsize,
    block_on_first: bool,
    entered: (Mutex<bool>, Condvar),
    wake_cv: (Mutex<()>, Condvar),
}

impl MockScreener {
    fn new(window_size: u32, modulus: u64) -> Arc<Self> {
        Arc::new(Self {
            window_size,
            modulus,
            fallback_every: 0,
            panic_on_call: None,
            calls: AtomicUsize::new(0),
            block_on_first: false,
            entered: (Mutex::new(false), Condvar::new()),
            wake_cv: (Mutex::new(()), Condvar::new()),
        })
    }

    fn wait_until_entered(&self) {
        let (lock, cv) = &self.entered;
        let mut g = lock.lock().unwrap();
        while !*g {
            g = cv.wait(g).unwrap();
        }
    }
}

impl Screener for MockScreener {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        (!stop.load(Ordering::Acquire)).then_some(self.window_size)
    }

    fn screen_window(&self, start_seed: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        let call = self.calls.fetch_add(1, Ordering::AcqRel);
        if self.block_on_first && call == 0 {
            {
                let (lock, cv) = &self.entered;
                *lock.lock().unwrap() = true;
                cv.notify_all();
            }
            let (lock, cv) = &self.wake_cv;
            let mut g = lock.lock().unwrap();
            while !stop.load(Ordering::Acquire) {
                let (next, _) = cv.wait_timeout(g, Duration::from_millis(50)).unwrap();
                g = next;
            }
            return ScreenOutcome::Fallback;
        }
        assert!(self.panic_on_call != Some(call), "injected screener panic");
        if self.fallback_every != 0 && call.is_multiple_of(self.fallback_every) {
            return ScreenOutcome::Fallback;
        }
        let mut out = Vec::new();
        for off in 0..count {
            if (start_seed + u64::from(off)) % self.modulus == 0 {
                out.push(off);
            }
        }
        ScreenOutcome::Screened(out)
    }

    fn wake(&self) {
        let (lock, cv) = &self.wake_cv;
        let _g = lock.lock().unwrap();
        cv.notify_all();
    }
}

fn collect_all(handle: &StreamingSearchHandle) -> Vec<u64> {
    let mut seeds = Vec::new();
    while !handle.is_finished() {
        seeds.extend(
            handle
                .drain_results(512)
                .into_iter()
                .map(|w| w.seed.value()),
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    seeds.extend(
        handle
            .drain_results(512)
            .into_iter()
            .map(|w| w.seed.value()),
    );
    seeds.sort_unstable();
    seeds
}

#[test]
fn screener_happy_path_and_fallback_match_cpu_exactly() {
    let generator = Arc::new(ModGenerator {
        modulus: 17,
        delay: Duration::ZERO,
    });
    let expected: Vec<u64> = (0..512).filter(|s| s % 17 == 0).collect();

    let screener = MockScreener::new(64, 17);
    let h = spawn_partial_streaming_search_with_screener(
        &generator,
        ring_query(),
        test_options(512),
        100,
        512,
        Some(screener),
    )
    .unwrap();
    let got = collect_all(&h);
    assert_eq!(h.state(), StreamingSearchState::Completed);
    assert_eq!(h.tested(), 512);
    assert_eq!(got, expected);

    let mut fallback_s = MockScreener::new(64, 17);
    Arc::get_mut(&mut fallback_s).unwrap().fallback_every = 2;
    let h2 = spawn_partial_streaming_search_with_screener(
        &generator,
        ring_query(),
        test_options(512),
        300,
        512,
        Some(fallback_s),
    )
    .unwrap();
    let got2 = collect_all(&h2);
    assert_eq!(h2.state(), StreamingSearchState::Completed);
    assert_eq!(h2.tested(), 512);
    assert_eq!(got2, expected);
}

#[test]
fn screener_panic_falls_back_cleanly_without_failing_search() {
    let generator = Arc::new(ModGenerator {
        modulus: 19,
        delay: Duration::ZERO,
    });
    let expected: Vec<u64> = (0..512).filter(|s| s % 19 == 0).collect();
    let mut screener = MockScreener::new(128, 19);
    Arc::get_mut(&mut screener).unwrap().panic_on_call = Some(0);

    let h = spawn_partial_streaming_search_with_screener(
        &generator,
        ring_query(),
        test_options(512),
        0,
        512,
        Some(screener),
    )
    .unwrap();
    let got = collect_all(&h);
    assert_eq!(h.state(), StreamingSearchState::Completed);
    assert_eq!(got, expected);
}

#[test]
fn cancel_during_blocked_screening_finishes_fast_and_resume_loses_zero_seeds() {
    let generator = Arc::new(ModGenerator {
        modulus: 7,
        delay: Duration::from_millis(2),
    });
    let expected: BTreeSet<u64> = (0..512).filter(|s| s % 7 == 0).collect();
    let mut screener = MockScreener::new(256, 7);
    Arc::get_mut(&mut screener).unwrap().block_on_first = true;
    let handle = spawn_partial_streaming_search_with_screener(
        &generator,
        ring_query(),
        test_options(512),
        200,
        512,
        Some(Arc::clone(&screener) as Arc<dyn Screener>),
    )
    .unwrap();

    screener.wait_until_entered();
    let started = Instant::now();
    handle.cancel();
    let first = collect_all(&handle);
    assert!(
        started.elapsed() < Duration::from_millis(250),
        "cancel took {:?}",
        started.elapsed()
    );
    assert_eq!(handle.state(), StreamingSearchState::Cancelled);
    let cov = handle.resume_coverage();

    let resumed = spawn_partial_streaming_search(
        &generator,
        ring_query(),
        test_options(512),
        cov.position,
        cov.remaining,
    )
    .unwrap();
    let second = collect_all(&resumed);
    let combined: BTreeSet<u64> = first.into_iter().chain(second).collect();
    assert_eq!(combined, expected);
}
