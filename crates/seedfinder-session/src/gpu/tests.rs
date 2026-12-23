use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::markers::{CRASH_MARKER_FILE, engine_version_key};
use super::tests_mock::{
    GpuTestGuard, MockDriver, MockFault, run_session, run_session_workers, temp_state_dir,
};
use super::worker::WorkerErr;
use super::*;
use crate::{ERROR_NONE, STATE_COMPLETED};

const RARE_TRINKET_QUERY: &str =
    r#"{"requirements":[{"item":"mimic_tooth"},{"item":"eye_of_newt"},{"item":"mossy_clump"}]}"#;
pub(super) const FAST_STAGE_A_QUERY: &str = r#"{"requirements":[{"item":"mimic_tooth"},{"item":"ring_haste","max_depth":1},{"item":"ethereal_chains","max_depth":1}],"max_depth":16}"#;
pub(super) const BROAD_FAST_QUERY: &str = r#"{"requirements":[{"item":"mimic_tooth"},{"item":"ring_haste","upgrade":{"at_least":2}}],"max_depth":16}"#;

#[test]
fn device_name_cleaning_and_info_json_match_spec() {
    assert_eq!(
        clean_device_name("Adreno (TM) 640").as_deref(),
        Some("Adreno 640")
    );
    assert_eq!(
        clean_device_name("AMD Radeon RX 6600 (RADV NAVI23)").as_deref(),
        Some("AMD Radeon RX 6600")
    );
    assert_eq!(
        clean_device_name("Intel(R) Iris(tm) Xe (C)   (Mesa 24.1)").as_deref(),
        Some("Intel Iris Xe")
    );
    assert_eq!(clean_device_name("   "), None);

    let unknown = GpuInfo {
        state: GpuState::Off,
        reason: GpuReason::None,
        device_name: None,
        backend: None,
    };
    let doc: serde_json::Value = serde_json::from_str(&unknown.to_json()).unwrap();
    assert_eq!(doc["state"], "unknown");
    assert!(doc["reason"].is_null());

    let ready = GpuInfo {
        state: GpuState::Idle,
        reason: GpuReason::None,
        device_name: Some("Apple M4 Pro".into()),
        backend: Some("metal"),
    };
    let doc: serde_json::Value = serde_json::from_str(&ready.to_json()).unwrap();
    assert_eq!(doc["state"], "ready");
    assert!(doc["reason"].is_null());
    assert_eq!(doc["deviceName"], "Apple M4 Pro");
    assert_eq!(doc["backend"], "metal");
}

#[test]
fn off_mode_and_crash_marker_lifecycle() {
    let dir = temp_state_dir("crash-marker");
    let (stats, factory) = MockDriver::factory(MockFault::None);
    let g = GpuTestGuard::acquire(
        Some(factory),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );

    assert_eq!(info().state, GpuState::Off);
    let (expected, sess_status, gpu_s) = run_session(RARE_TRINKET_QUERY, 100, 128);
    assert_eq!(sess_status[0], STATE_COMPLETED);
    assert_eq!(gpu_s.state, GpuState::Off);
    assert_eq!(stats.init_calls.load(Ordering::Acquire), 0);

    std::fs::write(dir.join(CRASH_MARKER_FILE), engine_version_key()).unwrap();
    configure(Some(&dir), GpuMode::Auto);
    assert_eq!(
        (info().state, info().reason),
        (GpuState::Failed, GpuReason::CrashedLastRun)
    );
    let (got, _, gpu_s2) = run_session(RARE_TRINKET_QUERY, 100, 128);
    assert_eq!(
        (got, gpu_s2.state, gpu_s2.reason),
        (expected, GpuState::Failed, GpuReason::CrashedLastRun)
    );
    assert_eq!(stats.init_calls.load(Ordering::Acquire), 0);

    retry();
    let probed = info();
    assert_eq!(probed.state, GpuState::Idle);
    assert_eq!(probed.device_name.as_deref(), Some("Mock GPU"));
    assert_eq!(stats.init_calls.load(Ordering::Acquire), 1);

    std::fs::write(dir.join(CRASH_MARKER_FILE), "old-engine-version").unwrap();
    drop(g);
    let (stats2, factory2) = MockDriver::factory(MockFault::None);
    let _g2 = GpuTestGuard::acquire(
        Some(factory2),
        Duration::from_secs(5),
        Duration::from_secs(5),
        Some("new-engine-version".into()),
    );
    configure(Some(&dir), GpuMode::Auto);
    assert_eq!(info().state, GpuState::Idle);
    assert_eq!(stats2.init_calls.load(Ordering::Acquire), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn injected_init_and_check_failures_persist_and_fallback() {
    let base = GpuTestGuard::acquire(None, Duration::from_secs(5), Duration::from_secs(5), None);
    let (expected, _, _) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 2);
    drop(base);

    let (_, f_init) = MockDriver::factory(MockFault::InitError(WorkerErr::InitFailed));
    let g = GpuTestGuard::acquire(
        Some(f_init),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let (got, st, gs) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert_eq!(
        (got, st[0], st[3], gs.state, gs.reason),
        (
            expected.clone(),
            STATE_COMPLETED,
            ERROR_NONE,
            GpuState::Failed,
            GpuReason::InitFailed
        )
    );
    drop(g);

    let dir = temp_state_dir("check-failed");
    let (st_chk, f_chk) = MockDriver::factory(MockFault::CorruptSelfCheck);
    let g = GpuTestGuard::acquire(
        Some(f_chk),
        Duration::from_secs(5),
        Duration::from_secs(5),
        Some("v1".into()),
    );
    configure(Some(&dir), GpuMode::Auto);
    let (got, st, gs) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert_eq!(
        (got, st[0], gs.state, gs.reason),
        (
            expected,
            STATE_COMPLETED,
            GpuState::Failed,
            GpuReason::CheckFailed
        )
    );
    let before = st_chk.init_calls.load(Ordering::Acquire);
    retry();
    assert_eq!(
        (info().reason, st_chk.init_calls.load(Ordering::Acquire)),
        (GpuReason::CheckFailed, before)
    );
    drop(g);
    let (_, f_ok) = MockDriver::factory(MockFault::None);
    let g = GpuTestGuard::acquire(
        Some(f_ok),
        Duration::from_secs(5),
        Duration::from_secs(5),
        Some("v2".into()),
    );
    configure(Some(&dir), GpuMode::Auto);
    assert_eq!(info().state, GpuState::Idle);
    drop(g);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panic_during_setup_fails_once_without_probing_again() {
    let (stats, factory) = MockDriver::factory(MockFault::PanicOnWarmup);
    let _g = GpuTestGuard::acquire(
        Some(factory),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    let (expected, _, _) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 2);
    configure(None, GpuMode::Auto);
    let (got, st, gs) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert_eq!(
        (got, st[0], st[3], gs.state, gs.reason),
        (
            expected,
            STATE_COMPLETED,
            ERROR_NONE,
            GpuState::Failed,
            GpuReason::InitFailed
        )
    );
    assert_eq!(stats.init_calls.load(Ordering::Acquire), 1);
}

#[test]
fn injected_device_lost_and_timeout_failures_recover_once_then_stick() {
    let base = GpuTestGuard::acquire(None, Duration::from_secs(5), Duration::from_secs(5), None);
    let (expected, _, _) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 2);
    drop(base);

    let (st_lost, f_lost) = MockDriver::factory(MockFault::DeviceLostOnRealBatch {
        fail_for_init_attempts: 2,
    });
    let g = GpuTestGuard::acquire(
        Some(f_lost),
        Duration::from_secs(5),
        Duration::from_secs(5),
        None,
    );
    configure(None, GpuMode::Auto);
    let (got1, st1, gs1) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert_eq!(
        (got1, st1[0], gs1.state, gs1.reason),
        (
            expected.clone(),
            STATE_COMPLETED,
            GpuState::Failed,
            GpuReason::DeviceLost
        )
    );
    let (got2, _, gs2) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert_eq!(
        (got2, gs2.state, gs2.reason),
        (expected.clone(), GpuState::Failed, GpuReason::DeviceLost)
    );
    let (_, _, gs3) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert_eq!(
        (
            gs3.state,
            gs3.reason,
            st_lost.init_calls.load(Ordering::Acquire)
        ),
        (GpuState::Failed, GpuReason::DeviceLost, 2)
    );
    drop(g);

    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let (_, f_to) = MockDriver::factory(MockFault::BlockRealBatch(Arc::clone(&release)));
    let _g = GpuTestGuard::acquire(
        Some(f_to),
        Duration::from_secs(5),
        Duration::from_millis(80),
        None,
    );
    configure(None, GpuMode::Auto);
    let started = Instant::now();
    let (got, st, gs) = run_session_workers(BROAD_FAST_QUERY, 500, 1_024, 1);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(
        (got, st[0], gs.state, gs.reason),
        (
            expected,
            STATE_COMPLETED,
            GpuState::Failed,
            GpuReason::TimedOut
        )
    );
    *release.0.lock().unwrap() = true;
    release.1.notify_all();
}
