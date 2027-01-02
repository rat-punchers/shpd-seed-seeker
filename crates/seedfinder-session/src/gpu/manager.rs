//! Process-wide GPU state machine coordinating mode transitions, probe caching,
//! per-query selectivity decisions, crash markers, and one-retry recovery.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};
use shpd_seedfinder_gpu::{GpuAdapterClass, GpuBackendPreference};

use super::driver::WgpuDriver;
pub(super) use super::manager_state::{ManagerInner, ManagerSnapshot, QueryDecision, QueryKey};
use super::markers::{PersistedMarker, clear_crash_marker, inspect_state_dir};
use super::worker::BatchReply;
use super::{GpuInfo, GpuMode, GpuReason, GpuState};

const MODE_OFF_DRAIN_TIMEOUT: Duration = Duration::from_millis(250);

pub(super) struct GpuManager {
    mode_off: Arc<AtomicBool>,
    inner: Mutex<ManagerInner>,
    mode_cv: Condvar,
}

static MANAGER: OnceLock<GpuManager> = OnceLock::new();

pub(super) fn manager() -> &'static GpuManager {
    MANAGER.get_or_init(|| GpuManager {
        mode_off: Arc::new(AtomicBool::new(true)),
        inner: Mutex::new(ManagerInner::new()),
        mode_cv: Condvar::new(),
    })
}

impl GpuManager {
    fn lock_inner(&self) -> MutexGuard<'_, ManagerInner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn mode(&self) -> GpuMode {
        if self.mode_off.load(Ordering::Acquire) {
            GpuMode::Off
        } else {
            GpuMode::Auto
        }
    }

    pub(super) fn snapshot(&self) -> ManagerSnapshot {
        let inner = self.lock_inner();
        ManagerSnapshot {
            mode: self.mode(),
            info: inner.cached_info.clone(),
            adapter_class: inner.adapter_class,
            checked_pipelines: inner.checked_pipelines,
            allow_one_auto_retry: inner.allow_one_auto_retry,
            max_chunk_seeds: inner.max_chunk_seeds,
        }
    }

    pub(super) fn adapter_class(&self) -> GpuAdapterClass {
        self.lock_inner().adapter_class.unwrap_or_default()
    }

    pub(super) fn query_decision(&self, key: &QueryKey) -> Option<QueryDecision> {
        self.lock_inner().query_decisions.get(key).copied()
    }

    pub(super) fn record_query_decision(&self, key: &QueryKey, decision: QueryDecision) {
        self.lock_inner().query_decisions.insert(*key, decision);
    }

    /// Whether a batch for `key` can be dispatched now, without any setup,
    /// decision or queued setup of another query in front of it.
    pub(super) fn is_ready(&self, key: &QueryKey, required_mask: u8) -> bool {
        if self.mode() == GpuMode::Off {
            return false;
        }
        let inner = self.lock_inner();
        inner.setups == 0
            && inner.cached_info.state == GpuState::Idle
            && (inner.checked_pipelines & required_mask) == required_mask
            && inner.query_decisions.get(key) == Some(&QueryDecision::Accepted)
    }

    /// Blocks until the mode is no longer `mode` or `stop` is set.
    pub(super) fn wait_while_mode(&self, mode: GpuMode, stop: &AtomicBool) {
        let mut inner = self.lock_inner();
        while !stop.load(Ordering::Acquire) && self.mode() == mode {
            inner = self
                .mode_cv
                .wait(inner)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    pub(super) fn notify_all(&self) {
        let inner = self.lock_inner();
        if let Some(worker) = &inner.worker {
            worker.wake_waiters();
        }
        self.mode_cv.notify_all();
    }

    pub(super) fn ensure_probed(
        &self,
        stop: Option<&AtomicBool>,
    ) -> Result<GpuAdapterClass, (GpuState, GpuReason)> {
        let (worker, timeout, used_retry) = {
            let mut inner = self.lock_inner();
            if self.mode() == GpuMode::Off {
                return Err((GpuState::Off, GpuReason::None));
            }
            if inner.cached_info.state == GpuState::Idle
                && let Some(class) = inner.adapter_class
            {
                return Ok(class);
            }
            inner.begin_setup(&self.mode_off)?
        };
        let res = worker.call_init(timeout, stop);
        let mut inner = self.lock_inner();
        inner.setups = inner.setups.saturating_sub(1);
        match res {
            Ok(id) => {
                let class = id.adapter_class;
                inner.apply_identity(id);
                Ok(class)
            }
            Err(err) => Err(inner.record_error_with_retry(err, used_retry)),
        }
    }

    pub(super) fn prepare_pipelines(
        &self,
        query: FlatPreflightQuery,
        required_mask: u8,
        stop: &AtomicBool,
    ) -> Result<u32, (GpuState, GpuReason)> {
        let (worker, timeout, used_retry) = {
            let mut inner = self.lock_inner();
            if self.mode() == GpuMode::Off {
                return Err((GpuState::Off, GpuReason::None));
            }
            if inner.cached_info.state == GpuState::Idle
                && (inner.checked_pipelines & required_mask) == required_mask
            {
                return Ok(inner.max_chunk_seeds);
            }
            inner.begin_setup(&self.mode_off)?
        };
        let res = worker.call_prepare(query, required_mask, timeout, Some(stop));
        let mut inner = self.lock_inner();
        inner.setups = inner.setups.saturating_sub(1);
        match res {
            Ok((id, checked)) => {
                let max_chunk = id.max_chunk_seeds.max(1);
                inner.apply_identity(id);
                inner.checked_pipelines |= checked;
                Ok(max_chunk)
            }
            Err(err) => Err(inner.record_error_with_retry(err, used_retry)),
        }
    }

    pub(super) fn screen_batch(
        &self,
        header: FlatSeedBatchHeader,
        query: FlatPreflightQuery,
        stop: &AtomicBool,
    ) -> Result<BatchReply, (GpuState, GpuReason)> {
        let (worker, timeout) = {
            let inner = self.lock_inner();
            if self.mode() == GpuMode::Off {
                return Err((GpuState::Off, GpuReason::None));
            }
            let Some(worker) = inner.worker.as_ref().map(Arc::clone) else {
                return Err((GpuState::Failed, GpuReason::DeviceLost));
            };
            // Waiting for another query's setup is not a hung batch.
            let setups = inner.setup_timeout * inner.setups;
            (worker, inner.batch_timeout + setups)
        };
        let res = worker.call_screen(header, query, timeout, Some(stop));
        let mut inner = self.lock_inner();
        match res {
            Ok(reply) => {
                inner.allow_one_auto_retry = false;
                Ok(reply)
            }
            Err(err) => Err(inner.record_error(err)),
        }
    }
}

pub(super) fn configure(state_dir: Option<&Path>, mode: GpuMode) {
    let mgr = manager();
    mgr.mode_off.store(mode == GpuMode::Off, Ordering::Release);
    let mut inner = mgr.lock_inner();
    inner.state_dir = state_dir.map(Path::to_path_buf);
    if let Some(dir) = state_dir {
        match inspect_state_dir(dir, &inner.version_key) {
            PersistedMarker::None => {}
            PersistedMarker::CrashedLastRun => {
                inner.set_persisted_failure(GpuReason::CrashedLastRun, None);
            }
            PersistedMarker::CheckFailed { device_name } => {
                inner.set_persisted_failure(GpuReason::CheckFailed, device_name);
            }
        }
    }
    if let Some(worker) = &inner.worker {
        worker.wake_waiters();
    }
    mgr.mode_cv.notify_all();
}

pub(super) fn set_mode(mode: GpuMode) -> bool {
    let mgr = manager();
    mgr.mode_off.store(mode == GpuMode::Off, Ordering::Release);
    let worker = {
        let inner = mgr.lock_inner();
        if let Some(worker) = &inner.worker {
            worker.wake_waiters();
        }
        mgr.mode_cv.notify_all();
        inner.worker.as_ref().map(Arc::clone)
    };
    if mode == GpuMode::Off
        && let Some(worker) = worker
    {
        return worker.wait_until_quiet(MODE_OFF_DRAIN_TIMEOUT);
    }
    true
}

pub(super) fn info() -> GpuInfo {
    let mgr = manager();
    if mgr.mode() == GpuMode::Off {
        return mgr.lock_inner().cached_info.clone();
    }
    if mgr.lock_inner().cached_info.state == GpuState::Off {
        let _ = mgr.ensure_probed(None);
    }
    mgr.lock_inner().cached_info.clone()
}

pub(super) fn retry() {
    let mgr = manager();
    let mut inner = mgr.lock_inner();
    if inner.cached_info.state == GpuState::Failed
        && inner.cached_info.reason == GpuReason::CheckFailed
    {
        return;
    }
    clear_crash_marker(inner.state_dir.as_deref());
    inner.discard_worker();
    inner.transient_failures = 0;
    inner.allow_one_auto_retry = false;
    inner.adapter_class = None;
    inner.cached_info = GpuInfo::default();
    mgr.mode_cv.notify_all();
}

/// Restricts later device probes to `preference`.
pub(super) fn prefer_backend(preference: GpuBackendPreference) {
    manager().lock_inner().driver_factory = Arc::new(move || Box::new(WgpuDriver(preference)));
}

#[cfg(test)]
pub(super) mod test_hooks {
    use super::super::manager_state::DriverFactory;
    use super::*;

    pub(in super::super) fn reset_all(
        driver_factory: Option<DriverFactory>,
        setup_timeout: Duration,
        batch_timeout: Duration,
        version_key: Option<String>,
    ) {
        let mgr = manager();
        mgr.mode_off.store(true, Ordering::Release);
        let mut inner = mgr.lock_inner();
        inner.discard_worker();
        *inner = ManagerInner::new();
        if let Some(factory) = driver_factory {
            inner.driver_factory = factory;
        }
        inner.setup_timeout = setup_timeout;
        inner.batch_timeout = batch_timeout;
        if let Some(v) = version_key {
            inner.version_key = v;
        }
        mgr.mode_cv.notify_all();
    }
}
