//! Integration tests for local Stage-A GPU screening on controller local slots.

use super::{WAIT, session};
use crate::{
    Control, Snapshot, command, connection, shutdown, start_search_with_screener, wire::JoinTarget,
};
use serde_json::{Value, json};
use shpd_seedfinder_core::{
    auto_trinkets::{self, SeedRecipe},
    catalog::ItemId,
    feasibility::QueryPlan,
    json_query,
    main_world::CanonicalMainWorldGenerator,
    query::SearchQuery,
    search::{ScreenOutcome, Screener, StreamingSearchState as State},
    seed::DungeonSeed,
};
use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn request(action: &Value) -> Value {
    let bytes = command(action.to_string().as_bytes());
    serde_json::from_slice(&bytes).unwrap()
}

fn wait_controller(ready: impl Fn(&Value) -> bool) -> Value {
    let start = Instant::now();
    loop {
        let view = request(&json!({"type": "controller"}));
        if ready(&view) {
            return view;
        }
        assert!(start.elapsed() < WAIT, "controller stuck: {view}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn start_hosted_controller() -> String {
    let view = request(&json!({"type": "host", "host": "127.0.0.1", "port": 0}));
    let origin = view["origin"].as_str().unwrap().to_owned();
    wait_controller(|v| v["state"] == "online");
    origin
}

fn standalone_recipes(query: &SearchQuery, start: u64, len: u64) -> Vec<SeedRecipe> {
    let plan = QueryPlan::analyze(query);
    let seeds: Vec<_> = (start..start + len)
        .map(|v| DungeonSeed::new(v).unwrap())
        .collect();
    auto_trinkets::search_batch(&CanonicalMainWorldGenerator, query, &plan, &seeds)
        .into_iter()
        .flatten()
        .map(|m| m.recipe)
        .collect()
}

enum MockMode {
    /// Keep all true seeds in `allowed` plus every 4th seed as false positives.
    Screened(HashSet<u64>),
    Fallback,
}

struct MockScreener {
    mode: MockMode,
    window: u32,
    next_window_calls: AtomicUsize,
    screen_calls: AtomicUsize,
    end_calls: AtomicUsize,
}

impl MockScreener {
    fn screened(allowed: HashSet<u64>, window: u32) -> Arc<Self> {
        Arc::new(Self {
            mode: MockMode::Screened(allowed),
            window,
            next_window_calls: AtomicUsize::new(0),
            screen_calls: AtomicUsize::new(0),
            end_calls: AtomicUsize::new(0),
        })
    }

    fn fallback(window: u32) -> Arc<Self> {
        Arc::new(Self {
            mode: MockMode::Fallback,
            window,
            next_window_calls: AtomicUsize::new(0),
            screen_calls: AtomicUsize::new(0),
            end_calls: AtomicUsize::new(0),
        })
    }
}

impl Screener for MockScreener {
    fn next_window_size(&self, _stop: &AtomicBool) -> Option<u32> {
        self.next_window_calls.fetch_add(1, Ordering::Relaxed);
        Some(self.window)
    }

    fn screen_window(&self, start_seed: u64, count: u32, _stop: &AtomicBool) -> ScreenOutcome {
        self.screen_calls.fetch_add(1, Ordering::Relaxed);
        match &self.mode {
            MockMode::Fallback => ScreenOutcome::Fallback,
            MockMode::Screened(allowed) => {
                let survivors = (0..count)
                    .filter(|&offset| {
                        let seed = start_seed + u64::from(offset);
                        seed % 4 == 0 || allowed.contains(&seed)
                    })
                    .collect();
                ScreenOutcome::Screened(survivors)
            }
        }
    }

    fn on_search_end(&self) {
        self.end_calls.fetch_add(1, Ordering::Relaxed);
    }
}

fn wait_screener_end(screener: &MockScreener) {
    let start = Instant::now();
    while screener.end_calls.load(Ordering::Relaxed) == 0 {
        assert!(start.elapsed() < WAIT, "screener did not finish");
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(screener.end_calls.load(Ordering::Relaxed), 1);
}

#[test]
fn local_gpu_screener_matches_standalone_cpu_including_auto_trinkets_and_ends_once() {
    let _session = session();
    start_hosted_controller();

    // 1. Standard query screened across multiple windows with ScreenOutcome::Screened.
    let ring = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let expected_ring = standalone_recipes(&ring, 0, 512);
    assert!(!expected_ring.is_empty());
    let allowed: HashSet<u64> = expected_ring.iter().map(|r| r.seed.value()).collect();
    let screener = MockScreener::screened(allowed, 64);

    let search = start_search_with_screener(&ring, 0, 512, 2, Some(Arc::clone(&screener) as _))
        .unwrap()
        .unwrap();
    assert!(search.local_enabled());
    wait_controller(|v| v["searching"] == false);
    assert!(search.is_finished());

    let mut actual = search.drain_recipes(1024);
    actual.sort_by_key(|r| r.seed);
    assert_eq!(actual, expected_ring);
    assert_eq!(search.state(), State::Completed);
    assert!(screener.screen_calls.load(Ordering::Relaxed) > 0);
    wait_screener_end(&screener);

    // 2. Auto-applied trinket query preserves exact recipes (including parchment_scrap).
    let target_seed = DungeonSeed::from_code("SRU-YSU-QHS").unwrap().value();
    let start = target_seed - 8;
    let len = 17;
    let grim = json_query::decode(
        r#"{"auto_apply_trinket":true,"max_depth":19,"requirements":[{"kind":"weapon","effect":"Grim"}]}"#,
    )
    .unwrap();
    let expected_grim = standalone_recipes(&grim, start, len);
    assert!(
        expected_grim
            .iter()
            .any(|r| r.seed.value() == target_seed && r.trinket == Some(ItemId::ParchmentScrap))
    );
    let allowed_grim: HashSet<u64> = expected_grim.iter().map(|r| r.seed.value()).collect();
    let grim_screener = MockScreener::screened(allowed_grim, 8);

    let search =
        start_search_with_screener(&grim, start, len, 2, Some(Arc::clone(&grim_screener) as _))
            .unwrap()
            .unwrap();
    wait_controller(|v| v["searching"] == false);
    let mut actual_grim = search.drain_recipes(1024);
    actual_grim.sort_by_key(|r| r.seed);
    assert_eq!(actual_grim, expected_grim);
    assert!(grim_screener.screen_calls.load(Ordering::Relaxed) > 0);
    wait_screener_end(&grim_screener);

    // 3. ScreenOutcome::Fallback falls back cleanly and calls on_search_end once.
    let fb_screener = MockScreener::fallback(64);
    let search = start_search_with_screener(&ring, 0, 256, 2, Some(Arc::clone(&fb_screener) as _))
        .unwrap()
        .unwrap();
    wait_controller(|v| v["searching"] == false);
    let mut actual_fb = search.drain_recipes(1024);
    actual_fb.sort_by_key(|r| r.seed);
    assert_eq!(actual_fb, standalone_recipes(&ring, 0, 256));
    assert!(fb_screener.screen_calls.load(Ordering::Relaxed) > 0);
    wait_screener_end(&fb_screener);

    assert_eq!(shutdown().state, "idle");
}

#[test]
fn remote_only_search_never_touches_screener_and_tracks_local_enabled_toggles() {
    let _session = session();
    let origin = start_hosted_controller();

    let helper_control = Arc::new(Control {
        stopped: AtomicBool::new(false),
        view: Mutex::new(Snapshot::idle()),
    });
    let helper_shared = Arc::clone(&helper_control);
    let target = JoinTarget::new(&origin, "RemoteOnly", 1).unwrap();
    let helper_thread = thread::spawn(move || connection::run(&helper_shared, target));

    wait_controller(|v| {
        v["peers"]
            .as_array()
            .is_some_and(|p| p.len() == 1 && p[0]["online"] == true)
    });
    request(&json!({"type": "local", "enabled": false}));

    let ring = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let screener = MockScreener::fallback(64);
    let search = start_search_with_screener(&ring, 0, 512, 2, Some(Arc::clone(&screener) as _))
        .unwrap()
        .unwrap();
    assert!(!search.local_enabled());

    let view = wait_controller(|v| v["searching"] == false);
    assert_eq!(view["tested"], 512);
    assert_eq!(view["localTested"], 0);
    assert_eq!(screener.screen_calls.load(Ordering::Relaxed), 0);
    assert_eq!(screener.next_window_calls.load(Ordering::Relaxed), 0);
    wait_screener_end(&screener);

    let mut actual = search.drain_recipes(1024);
    actual.sort_by_key(|r| r.seed);
    assert_eq!(actual, standalone_recipes(&ring, 0, 512));

    // Verify local_enabled() tracks false -> true toggles during a waiting search.
    helper_control.stopped.store(true, Ordering::Release);
    let _ = helper_thread.join();
    wait_controller(|v| {
        v["peers"]
            .as_array()
            .is_some_and(|p| p.is_empty() || p[0]["online"] == false)
    });

    let toggle_screener = MockScreener::fallback(64);
    let search =
        start_search_with_screener(&ring, 0, 64, 2, Some(Arc::clone(&toggle_screener) as _))
            .unwrap()
            .unwrap();
    assert!(!search.local_enabled());
    wait_controller(|v| v["waiting"] == true);
    assert_eq!(toggle_screener.screen_calls.load(Ordering::Relaxed), 0);

    request(&json!({"type": "local", "enabled": true}));
    assert!(search.local_enabled());
    wait_controller(|v| v["searching"] == false);
    assert!(toggle_screener.screen_calls.load(Ordering::Relaxed) > 0);
    wait_screener_end(&toggle_screener);

    assert_eq!(shutdown().state, "idle");
}
