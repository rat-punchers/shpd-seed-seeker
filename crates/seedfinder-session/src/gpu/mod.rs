//! Process-wide GPU acceleration configuration, probing, self-checking, and
//! live per-session telemetry (`shpd-seedfinder-session::gpu`).

#[cfg(feature = "gpu")]
mod driver;
#[cfg(feature = "gpu")]
mod manager;
#[cfg(feature = "gpu")]
mod manager_state;
#[cfg(feature = "gpu")]
mod markers;
#[cfg(feature = "gpu")]
mod screener;
#[cfg(feature = "gpu")]
mod self_check;
#[cfg(all(test, feature = "gpu"))]
mod tests;
#[cfg(all(test, feature = "gpu"))]
mod tests_helper;
#[cfg(all(test, feature = "gpu"))]
mod tests_lifecycle;
#[cfg(all(test, feature = "gpu"))]
mod tests_mock;
#[cfg(all(test, not(feature = "gpu")))]
mod tests_nogpu;
#[cfg(all(test, feature = "gpu"))]
mod tests_parity;
mod types;
#[cfg(feature = "gpu")]
mod worker;
#[cfg(feature = "gpu")]
mod worker_exec;

use std::path::Path;
use std::sync::Arc;

use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::Screener;

pub use types::{GpuInfo, GpuMode, GpuReason, GpuState, GpuStatus};

/// Configures the crash-marker directory and initial process-wide GPU mode without touching the GPU.
///
/// This and [`set_mode`] are the only ways to turn the GPU on, and both let
/// room and Seed Guild helpers of this process use it as well.
pub fn configure(state_dir: Option<&Path>, mode: GpuMode) {
    #[cfg(feature = "gpu")]
    {
        shpd_seedfinder_cluster::set_helper_screener(helper_screener);
        manager::configure(state_dir, mode);
    }
    #[cfg(not(feature = "gpu"))]
    let _ = (state_dir, mode);
}

/// Sets the process-wide GPU mode immediately (including for a running search).
/// Returns `true` when the GPU is quiet (after waiting up to 250 ms when switching to `Off`).
#[must_use]
pub fn set_mode(mode: GpuMode) -> bool {
    #[cfg(feature = "gpu")]
    {
        shpd_seedfinder_cluster::set_helper_screener(helper_screener);
        manager::set_mode(mode)
    }
    #[cfg(not(feature = "gpu"))]
    {
        let _ = mode;
        true
    }
}

/// A screener for work done for another device, if the GPU can check anything in `query`.
#[cfg(feature = "gpu")]
fn helper_screener(query: &SearchQuery, workers: usize) -> Option<Arc<dyn Screener>> {
    let screener = screener::SessionScreener::new(query, workers);
    screener
        .can_screen()
        .then(|| Arc::new(screener) as Arc<dyn Screener>)
}

/// Uses only `preference` instead of the best available GPU. Call it before the first probe.
#[cfg(feature = "gpu")]
pub fn prefer_backend(preference: shpd_seedfinder_gpu::GpuBackendPreference) {
    manager::prefer_backend(preference);
}

/// Returns cached GPU probe info (probing on first call in `Auto`, never in `Off`).
#[must_use]
pub fn info() -> GpuInfo {
    #[cfg(feature = "gpu")]
    return manager::info();
    #[cfg(not(feature = "gpu"))]
    GpuInfo {
        state: GpuState::Unavailable,
        reason: GpuReason::NotBuilt,
        device_name: None,
        backend: None,
    }
}

/// Forgets every GPU failure except [`GpuReason::CheckFailed`] and clears any crash marker.
pub fn retry() {
    #[cfg(feature = "gpu")]
    manager::retry();
}

pub(crate) struct SessionGpuHandle {
    #[cfg(feature = "gpu")]
    inner: Option<Arc<screener::SessionScreener>>,
    #[cfg(test)]
    test_status: Option<GpuStatus>,
}

impl SessionGpuHandle {
    pub(crate) const fn disabled() -> Self {
        Self {
            #[cfg(feature = "gpu")]
            inner: None,
            #[cfg(test)]
            test_status: None,
        }
    }

    #[cfg(test)]
    pub(crate) const fn with_test_status(status: GpuStatus) -> Self {
        Self {
            #[cfg(feature = "gpu")]
            inner: None,
            test_status: Some(status),
        }
    }

    pub(crate) fn for_production(query: &SearchQuery, workers: usize) -> Self {
        #[cfg(feature = "gpu")]
        return Self {
            inner: Some(Arc::new(screener::SessionScreener::new(query, workers))),
            #[cfg(test)]
            test_status: None,
        };
        #[cfg(not(feature = "gpu"))]
        {
            let _ = (query, workers);
            Self {
                #[cfg(test)]
                test_status: None,
            }
        }
    }

    #[cfg_attr(not(feature = "gpu"), allow(clippy::unused_self))]
    pub(crate) fn screener(&self) -> Option<Arc<dyn Screener>> {
        #[cfg(feature = "gpu")]
        return self
            .inner
            .as_ref()
            .map(|s| Arc::clone(s) as Arc<dyn Screener>);
        #[cfg(not(feature = "gpu"))]
        None
    }

    #[must_use]
    #[cfg_attr(all(not(feature = "gpu"), not(test)), allow(clippy::unused_self))]
    pub(crate) fn status(&self) -> GpuStatus {
        #[cfg(test)]
        if let Some(status) = self.test_status {
            return status;
        }
        #[cfg(feature = "gpu")]
        return self
            .inner
            .as_ref()
            .map_or_else(GpuStatus::default, |s| s.status());
        #[cfg(not(feature = "gpu"))]
        GpuStatus {
            state: GpuState::Unavailable,
            reason: GpuReason::NotBuilt,
            screened: 0,
            passed: 0,
        }
    }
}
