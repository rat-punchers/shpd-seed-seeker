//! Session auto-routing tests for integrated vs discrete adapters and worker counts.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::search::{ScreenOutcome, Screener as _};
use shpd_seedfinder_gpu::GpuAdapterClass;

use super::super::screener::SessionScreener;
use super::super::{GpuMode, GpuReason, GpuState, configure, info, set_mode};
use super::{GpuTestGuard, MockDriver, MockFault, run_session_workers};
use crate::STATE_COMPLETED;

/// Ring of Wealth-like fast-only query: 1 transmuted trinket (5/17) + 1 dark floor (1/14) ≈ 2.10%.
const RING_OF_WEALTH_QUERY: &str = r#"{
    "auto_apply_trinket": false,
    "floor_requirements": [{"depth": 17, "feeling": "dark"}],
    "requirements": [
        {"item": "dimensional_sundial", "trinket_transmutations": 1},
        {"item": "ring_wealth", "upgrade": {"exact": 4}}
    ]
}"#;

/// Two dark floors (1/196 ≈ 0.51% <= 1.0%): stays on GPU even on high-core iGPU.
const TWO_DARK_FLOORS_QUERY: &str = r#"{
    "auto_apply_trinket": false,
    "floor_requirements": [
        {"depth": 2, "feeling": "dark"},
        {"depth": 3, "feeling": "dark"}
    ],
    "requirements": []
}"#;

#[test]
fn high_core_igpu_skips_ring_of_wealth_before_warmup_and_respects_worker_key() {
    // Baseline CPU-only matches on 1,024 seeds.
    let base = GpuTestGuard::acquire(None, Duration::from_secs(5), Duration::from_secs(5), None);
    let (expected, st0, _) = run_session_workers(RING_OF_WEALTH_QUERY, 0, 1_024, 2);
    assert_eq!(st0[0], STATE_COMPLETED);
    drop(base);

    let (stats, factory) =
        MockDriver::factory_with_class(MockFault::None, GpuAdapterClass::Integrated);
    let _g = GpuTestGuard::acquire(
        Some(factory),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let probed = info();
    assert_eq!(probed.state, GpuState::Idle);

    // High-core workers (8 > 4) on Integrated skips statically before warmup or dispatch.
    if crate::available_workers() > 4 {
        let (got, st, gs) = run_session_workers(RING_OF_WEALTH_QUERY, 0, 1_024, 8);
        assert_eq!(st[0], STATE_COMPLETED);
        assert_eq!(got, expected);
        assert_eq!((gs.state, gs.reason), (GpuState::Idle, GpuReason::LowGain));
        assert_eq!(
            stats.warmup_calls.load(Ordering::Acquire),
            0,
            "static auto-route should skip before pipeline warmup"
        );
        assert_eq!(
            stats.real_batches.load(Ordering::Acquire),
            0,
            "static auto-route should dispatch zero GPU batches"
        );
    }

    // Switching to low-core workers (2 <= 4) uses a distinct QueryKey and activates GPU.
    let q = json_query::decode(RING_OF_WEALTH_QUERY).unwrap();
    let stop = AtomicBool::new(false);
    let low = SessionScreener::new(&q, 2);
    assert_eq!(low.status().state, GpuState::Starting);
    let win = low
        .next_window_size(&stop)
        .expect("low-core iGPU should accept 2.10% query");
    assert!(matches!(
        low.screen_window(0, win.min(4_096), &stop),
        ScreenOutcome::Screened(_)
    ));
    assert_eq!(
        (low.status().state, low.status().reason),
        (GpuState::Active, GpuReason::None)
    );
    assert_eq!(stats.real_batches.load(Ordering::Acquire), 1);

    // Cached QueryKey decisions stay separated by high_core_workers.
    let low_cached = SessionScreener::new(&q, 2);
    assert_eq!(
        (low_cached.status().state, low_cached.status().reason),
        (GpuState::Active, GpuReason::None)
    );
    let high_cached = SessionScreener::new(&q, 8);
    assert_eq!(
        (high_cached.status().state, high_cached.status().reason),
        (GpuState::Idle, GpuReason::LowGain)
    );

    // End-to-end parity check with low-core workers after pipeline is ready.
    let (got_low, st_low, _) = run_session_workers(RING_OF_WEALTH_QUERY, 0, 1_024, 2);
    assert_eq!(st_low[0], STATE_COMPLETED);
    assert_eq!(got_low, expected);
}

#[test]
fn discrete_gpu_and_selective_fast_queries_remain_active_at_high_workers() {
    let stop = AtomicBool::new(false);

    // Discrete GPU keeps Ring of Wealth (2.10% <= 3.0%) on GPU even at 8 workers.
    let (stats_d, factory_d) =
        MockDriver::factory_with_class(MockFault::None, GpuAdapterClass::Discrete);
    let g = GpuTestGuard::acquire(
        Some(factory_d),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let q_row = json_query::decode(RING_OF_WEALTH_QUERY).unwrap();
    let discrete = SessionScreener::new(&q_row, 8);
    let win_d = discrete
        .next_window_size(&stop)
        .expect("discrete GPU should not skip 2.10% query");
    assert!(matches!(
        discrete.screen_window(0, win_d.min(4_096), &stop),
        ScreenOutcome::Screened(_)
    ));
    assert_eq!(
        (discrete.status().state, discrete.status().reason),
        (GpuState::Active, GpuReason::None)
    );
    assert_eq!(stats_d.real_batches.load(Ordering::Acquire), 1);
    drop(g);

    // High-core Integrated GPU keeps selective fast queries (0.51% <= 1.0%) on GPU.
    let (stats_i, factory_i) =
        MockDriver::factory_with_class(MockFault::None, GpuAdapterClass::Integrated);
    let _g = GpuTestGuard::acquire(
        Some(factory_i),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let q_2dark = json_query::decode(TWO_DARK_FLOORS_QUERY).unwrap();
    let igpu = SessionScreener::new(&q_2dark, 8);
    let win_i = igpu
        .next_window_size(&stop)
        .expect("high-core iGPU should keep 0.51% fast query on GPU");
    assert!(matches!(
        igpu.screen_window(0, win_i.min(4_096), &stop),
        ScreenOutcome::Screened(_)
    ));
    assert_eq!(
        (igpu.status().state, igpu.status().reason),
        (GpuState::Active, GpuReason::None)
    );
    assert_eq!(stats_i.real_batches.load(Ordering::Acquire), 1);
}

#[test]
fn screener_static_skip_runs_independent_of_host_core_count() {
    let (stats, factory) =
        MockDriver::factory_with_class(MockFault::None, GpuAdapterClass::Integrated);
    let _g = GpuTestGuard::acquire(
        Some(factory),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let q = json_query::decode(RING_OF_WEALTH_QUERY).unwrap();

    // Even before probing, next_window_size probes adapter_class then skips before warmup.
    let screener_hi = SessionScreener::new(&q, 8);
    let stop = AtomicBool::new(false);
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        let _ = set_mode(GpuMode::Off);
    });
    assert_eq!(screener_hi.next_window_size(&stop), None);
    t.join().unwrap();
    assert_eq!(stats.init_calls.load(Ordering::Acquire), 1);
    assert_eq!(stats.warmup_calls.load(Ordering::Acquire), 0);
    assert_eq!(stats.real_batches.load(Ordering::Acquire), 0);

    // After probing, initial status for high-core workers is immediately LowGain.
    configure(None, GpuMode::Auto);
    let screener_hi2 = SessionScreener::new(&q, 8);
    assert_eq!(
        (screener_hi2.status().state, screener_hi2.status().reason),
        (GpuState::Idle, GpuReason::LowGain)
    );
    // While low-core workers (4 <= 4) still starts on GPU.
    let screener_lo = SessionScreener::new(&q, 4);
    assert_eq!(screener_lo.status().state, GpuState::Starting);
}
