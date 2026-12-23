use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use shpd_seedfinder_core::json_query;

use super::tests::{BROAD_FAST_QUERY, FAST_STAGE_A_QUERY};
use super::tests_mock::{GpuTestGuard, MockDriver, MockFault, run_session_workers};
use super::*;
use crate::{NativeSession, STATE_CANCELLED, STATE_COMPLETED};

#[test]
fn cancel_during_blocked_gpu_finishes_fast_and_resumes_exactly() {
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let (stats, factory) = MockDriver::factory(MockFault::BlockRealBatch(Arc::clone(&release)));
    let _g = GpuTestGuard::acquire(
        Some(factory),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let _ = info();

    let q = json_query::decode(BROAD_FAST_QUERY).unwrap();
    let session = NativeSession::production_resumed(q, 200, 1_024, NonZeroUsize::new(1)).unwrap();
    stats.wait_for_real_batch("GPU worker never entered real batch for cancel");
    let cancel_t0 = Instant::now();
    session.cancel();
    let mut part1 = Vec::new();
    while session.status()[0] == crate::STATE_RUNNING {
        part1.extend(session.drain_worlds(64).into_iter().map(|w| w.seed.value()));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(cancel_t0.elapsed() < Duration::from_millis(250));
    assert_eq!(session.status()[0], STATE_CANCELLED);
    let [pos, rem] = session.resume_hint();
    *release.0.lock().unwrap() = true;
    release.1.notify_all();
    assert!(set_mode(GpuMode::Off));

    let (part2, _, _) = run_session_workers(
        BROAD_FAST_QUERY,
        u64::try_from(pos).unwrap(),
        u64::try_from(rem).unwrap(),
        2,
    );
    let (expected, _, _) = run_session_workers(BROAD_FAST_QUERY, 200, 1_024, 2);
    let combined: BTreeSet<u64> = part1.into_iter().chain(part2).collect();
    assert_eq!(combined, expected.into_iter().collect::<BTreeSet<_>>());
}

#[test]
fn live_set_mode_off_and_query_decisions_match_spec() {
    let release2 = Arc::new((Mutex::new(false), Condvar::new()));
    let (stats2, factory2) = MockDriver::factory(MockFault::BlockRealBatch(Arc::clone(&release2)));
    let g = GpuTestGuard::acquire(
        Some(factory2),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let s_live = NativeSession::production_resumed(
        json_query::decode(BROAD_FAST_QUERY).unwrap(),
        200,
        1_024,
        NonZeroUsize::new(1),
    )
    .unwrap();
    stats2.wait_for_real_batch("GPU worker never entered real batch for live off");
    let rel_t = std::thread::spawn({
        let r = Arc::clone(&release2);
        move || {
            std::thread::sleep(Duration::from_millis(30));
            *r.0.lock().unwrap() = true;
            r.1.notify_all();
        }
    });
    let off_t0 = Instant::now();
    assert!(set_mode(GpuMode::Off));
    assert!(off_t0.elapsed() < Duration::from_millis(250));
    rel_t.join().unwrap();
    let mut live_seeds = Vec::new();
    while s_live.status()[0] == crate::STATE_RUNNING {
        live_seeds.extend(s_live.drain_worlds(64).into_iter().map(|w| w.seed.value()));
        std::thread::sleep(Duration::from_millis(2));
    }
    live_seeds.extend(s_live.drain_worlds(64).into_iter().map(|w| w.seed.value()));
    live_seeds.sort_unstable();
    assert_eq!(
        (s_live.status()[0], s_live.gpu_status().state),
        (STATE_COMPLETED, GpuState::Off)
    );
    let (expected_live, _, _) = run_session_workers(BROAD_FAST_QUERY, 200, 1_024, 2);
    assert_eq!(live_seeds, expected_live);
    drop(g);

    let (_, f_ok) = MockDriver::factory(MockFault::None);
    let _g = GpuTestGuard::acquire(
        Some(f_ok),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let impossible = r#"{"requirements":[{"item":"wand_lightning","upgrade":2},{"item":"wand_disintegration","upgrade":2},{"kind":"wand","upgrade":3,"blanket":true}]}"#;
    let (_, _, gs_imp) = run_session_workers(impossible, 0, 128, 1);
    assert_eq!(
        (gs_imp.state, gs_imp.reason),
        (GpuState::Idle, GpuReason::NoFilters)
    );
    let (_, _, gs_low) = run_session_workers(BROAD_FAST_QUERY, 0, 1_024, 1);
    assert_eq!(
        (gs_low.state, gs_low.reason),
        (GpuState::Idle, GpuReason::LowGain)
    );
    let (_, _, gs_rare) = run_session_workers(FAST_STAGE_A_QUERY, 0, 8_192, 1);
    assert_eq!(
        (gs_rare.state, gs_rare.reason),
        (GpuState::Active, GpuReason::None)
    );
    let s2 = NativeSession::production_resumed(
        json_query::decode(FAST_STAGE_A_QUERY).unwrap(),
        8_192,
        64,
        NonZeroUsize::new(1),
    )
    .unwrap();
    assert_eq!(s2.gpu_status().state, GpuState::Active);
    s2.cancel();
    while s2.status()[0] == crate::STATE_RUNNING {
        let _ = s2.drain_worlds(64);
        std::thread::sleep(Duration::from_millis(2));
    }
}
