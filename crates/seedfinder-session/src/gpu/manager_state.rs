//! Process-wide GPU manager state types and error-recording transitions.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use shpd_seedfinder_core::flat_abi::FlatPreflightQuery;
use shpd_seedfinder_gpu::{
    GPU_BATCH_TIMEOUT, GPU_SETUP_TIMEOUT, GpuAdapterClass, GpuBackendPreference,
};

use super::driver::{DeviceIdentity, GpuBackendDriver, WgpuDriver};
use super::markers::{engine_version_key, write_check_failed};
use super::worker::{GpuWorkerClient, WorkerErr};
use super::{GpuInfo, GpuMode, GpuReason, GpuState};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct QueryKey {
    pub(super) query: FlatPreflightQuery,
    pub(super) challenges: u16,
    pub(super) max_depth: u8,
    pub(super) wants_vault: bool,
    pub(super) high_core_workers: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum QueryDecision {
    Accepted,
    LowGain,
}

#[derive(Clone, Debug)]
pub(super) struct ManagerSnapshot {
    pub(super) mode: GpuMode,
    pub(super) info: GpuInfo,
    pub(super) adapter_class: Option<GpuAdapterClass>,
    pub(super) checked_pipelines: u8,
    pub(super) allow_one_auto_retry: bool,
    pub(super) max_chunk_seeds: u32,
}

pub(super) type DriverFactory = Arc<dyn Fn() -> Box<dyn GpuBackendDriver> + Send + Sync>;

pub(super) struct ManagerInner {
    pub(super) state_dir: Option<PathBuf>,
    pub(super) version_key: String,
    pub(super) cached_info: GpuInfo,
    pub(super) adapter_class: Option<GpuAdapterClass>,
    pub(super) checked_pipelines: u8,
    pub(super) max_chunk_seeds: u32,
    pub(super) transient_failures: u8,
    pub(super) allow_one_auto_retry: bool,
    pub(super) query_decisions: HashMap<QueryKey, QueryDecision>,
    /// Probes and pipeline setups queued on the worker or running there.
    pub(super) setups: u32,
    pub(super) worker: Option<Arc<GpuWorkerClient>>,
    pub(super) driver_factory: DriverFactory,
    pub(super) setup_timeout: Duration,
    pub(super) batch_timeout: Duration,
}

impl ManagerInner {
    pub(super) fn new() -> Self {
        Self {
            state_dir: None,
            version_key: engine_version_key(),
            cached_info: GpuInfo::default(),
            adapter_class: None,
            checked_pipelines: 0,
            max_chunk_seeds: 2_097_152,
            transient_failures: 0,
            allow_one_auto_retry: false,
            query_decisions: HashMap::new(),
            setups: 0,
            worker: None,
            driver_factory: Arc::new(|| Box::new(WgpuDriver(GpuBackendPreference::Auto))),
            setup_timeout: GPU_SETUP_TIMEOUT,
            batch_timeout: GPU_BATCH_TIMEOUT,
        }
    }

    pub(super) fn ensure_worker(&mut self, mode_off: &Arc<AtomicBool>) -> Arc<GpuWorkerClient> {
        if let Some(worker) = &self.worker {
            return Arc::clone(worker);
        }
        let driver = (self.driver_factory)();
        let worker = GpuWorkerClient::spawn(
            driver,
            self.state_dir.clone(),
            self.version_key.clone(),
            Arc::clone(mode_off),
        );
        self.worker = Some(Arc::clone(&worker));
        worker
    }

    /// Claims the worker for device setup, using up the automatic retry if one
    /// is left. Fails while the GPU is unavailable or has failed for good.
    /// Returns the worker, its setup timeout, and whether the retry was used.
    pub(super) fn begin_setup(
        &mut self,
        mode_off: &Arc<AtomicBool>,
    ) -> Result<(Arc<GpuWorkerClient>, Duration, bool), (GpuState, GpuReason)> {
        let GpuInfo { state, reason, .. } = self.cached_info;
        if state == GpuState::Unavailable
            || (state == GpuState::Failed && !self.allow_one_auto_retry)
        {
            return Err((state, reason));
        }
        let used_retry = std::mem::take(&mut self.allow_one_auto_retry);
        self.setups += 1;
        Ok((self.ensure_worker(mode_off), self.setup_timeout, used_retry))
    }

    pub(super) fn discard_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.discard();
        }
        self.checked_pipelines = 0;
    }

    pub(super) fn set_persisted_failure(&mut self, reason: GpuReason, device_name: Option<String>) {
        self.discard_worker();
        self.allow_one_auto_retry = false;
        self.adapter_class = None;
        self.cached_info = GpuInfo {
            state: GpuState::Failed,
            reason,
            device_name,
            backend: None,
        };
    }

    pub(super) fn apply_identity(&mut self, id: DeviceIdentity) {
        self.max_chunk_seeds = id.max_chunk_seeds.max(1);
        self.adapter_class = Some(id.adapter_class);
        self.cached_info = GpuInfo {
            state: GpuState::Idle,
            reason: GpuReason::None,
            device_name: id.device_name,
            backend: id.backend,
        };
    }

    pub(super) fn record_error_with_retry(
        &mut self,
        err: WorkerErr,
        used_retry: bool,
    ) -> (GpuState, GpuReason) {
        if used_retry && matches!(err, WorkerErr::Interrupted) {
            self.allow_one_auto_retry = true;
        }
        self.record_error(err)
    }

    pub(super) fn record_error(&mut self, err: WorkerErr) -> (GpuState, GpuReason) {
        match err {
            WorkerErr::Interrupted => (GpuState::Off, GpuReason::None),
            WorkerErr::NoAdapter | WorkerErr::SoftwareOnly => {
                let reason = if matches!(err, WorkerErr::SoftwareOnly) {
                    GpuReason::SoftwareOnly
                } else {
                    GpuReason::NoAdapter
                };
                self.adapter_class = None;
                self.cached_info = GpuInfo {
                    state: GpuState::Unavailable,
                    reason,
                    ..GpuInfo::default()
                };
                (GpuState::Unavailable, reason)
            }
            WorkerErr::InitFailed => {
                self.discard_worker();
                self.allow_one_auto_retry = false;
                self.cached_info.state = GpuState::Failed;
                self.cached_info.reason = GpuReason::InitFailed;
                (GpuState::Failed, GpuReason::InitFailed)
            }
            WorkerErr::CheckFailed { device_name } => {
                self.discard_worker();
                self.allow_one_auto_retry = false;
                let name = device_name.or_else(|| self.cached_info.device_name.clone());
                write_check_failed(
                    self.state_dir.as_deref(),
                    &self.version_key,
                    name.as_deref(),
                );
                self.cached_info.state = GpuState::Failed;
                self.cached_info.reason = GpuReason::CheckFailed;
                self.cached_info.device_name = name;
                (GpuState::Failed, GpuReason::CheckFailed)
            }
            WorkerErr::DeviceLost | WorkerErr::TimedOut => {
                let reason = if matches!(err, WorkerErr::TimedOut) {
                    GpuReason::TimedOut
                } else {
                    GpuReason::DeviceLost
                };
                self.discard_worker();
                self.transient_failures = self.transient_failures.saturating_add(1);
                self.allow_one_auto_retry = self.transient_failures == 1;
                self.cached_info.state = GpuState::Failed;
                self.cached_info.reason = reason;
                (GpuState::Failed, reason)
            }
        }
    }
}
