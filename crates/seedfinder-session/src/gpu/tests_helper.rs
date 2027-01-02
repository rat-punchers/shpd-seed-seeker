//! The screener that room and Seed Guild helpers get from this crate.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use shpd_seedfinder_cluster::helper_screener;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::search::{ScreenOutcome, Screener};
use shpd_seedfinder_gpu::GpuAdapterClass;

use super::tests::{BROAD_FAST_QUERY, FAST_STAGE_A_QUERY};
use super::tests_mock::{GpuTestGuard, MockDriver, MockFault};
use super::*;

const WAIT: Duration = Duration::from_secs(5);

fn screener(query: &str) -> Option<Arc<dyn Screener>> {
    helper_screener(&json_query::decode(query).unwrap(), 2)
}

#[test]
fn helpers_follow_the_gpu_setting_and_the_gates_of_a_direct_search() {
    let (stats, factory) =
        MockDriver::factory_with_class(MockFault::None, GpuAdapterClass::Integrated);
    let _g = GpuTestGuard::acquire(Some(factory), WAIT, WAIT, None);
    let stop = AtomicBool::new(false);
    // Configuring the GPU, even as off, is all a frontend has to do.
    configure(None, GpuMode::Off);
    let rare = screener(FAST_STAGE_A_QUERY).unwrap();
    assert_eq!(rare.ready_window_size(), None);
    assert_eq!(stats.init_calls.load(Ordering::Acquire), 0);

    assert!(set_mode(GpuMode::Auto));
    let size = rare.next_window_size(&stop).unwrap();
    // Set up, but not known to be faster yet.
    assert_eq!(rare.ready_window_size(), None);
    assert!(matches!(
        rare.screen_window(0, size, &stop),
        ScreenOutcome::Screened(_)
    ));
    assert!(rare.ready_window_size().is_some());
    assert!(set_mode(GpuMode::Off));
    assert_eq!(rare.ready_window_size(), None);
    assert!(set_mode(GpuMode::Auto));
    assert!(rare.ready_window_size().is_some());

    let broad = screener(BROAD_FAST_QUERY).unwrap();
    let size = broad.next_window_size(&stop).unwrap();
    let _ = broad.screen_window(0, size, &stop);
    assert_eq!(broad.ready_window_size(), None);

    // Nothing for the GPU to check, so nothing is probed or started.
    assert!(screener(r#"{"requirements":[{"item":"greatsword"}],"max_depth":16}"#).is_none());
    stop.store(true, Ordering::Release);
}

#[test]
fn a_lost_device_leaves_helpers_on_the_cpu() {
    let (_, factory) = MockDriver::factory(MockFault::DeviceLostOnRealBatch {
        fail_for_init_attempts: usize::MAX,
    });
    let _g = GpuTestGuard::acquire(Some(factory), WAIT, WAIT, None);
    configure(None, GpuMode::Auto);
    let stop = AtomicBool::new(false);
    let rare = screener(FAST_STAGE_A_QUERY).unwrap();
    let size = rare.next_window_size(&stop).unwrap();
    assert_eq!(rare.screen_window(0, size, &stop), ScreenOutcome::Fallback);
    assert_eq!(rare.ready_window_size(), None);
}
