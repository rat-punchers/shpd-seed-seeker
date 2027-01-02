//! Per-session [`Screener`] bridging `shpd-seedfinder-core::search` with the
//! process-wide GPU manager, 1-window selectivity gate, and bounded window sizing.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::FlatSeedBatchHeader;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::{FloorGate as _, ScreenOutcome, Screener};
use shpd_seedfinder_gpu::{
    AutoRouteDecision, GpuPreflightPipeline, IGPU_HIGH_CORE_WORKER_THRESHOLD,
    passes_measured_gain_gate, static_auto_route,
};

#[path = "screener_sizer.rs"]
mod sizer;
use self::sizer::WindowSizer;
use super::manager::{ManagerSnapshot, QueryDecision, QueryKey, manager};
use super::{GpuMode, GpuReason, GpuState, GpuStatus};

const MIN_CACHEABLE_LOW_GAIN_WINDOW: u32 = 512;

pub(super) struct SessionScreener {
    query_key: QueryKey,
    workers: usize,
    required_mask: u8,
    unsatisfiable: bool,
    state: AtomicI64,
    reason: AtomicI64,
    failed_reason: AtomicI64,
    screened: AtomicU64,
    passed: AtomicU64,
    frozen: AtomicBool,
    failed_in_session: AtomicBool,
    sizer: Mutex<WindowSizer>,
}

impl SessionScreener {
    pub(super) fn new(query: &SearchQuery, workers: usize) -> Self {
        let plan = QueryPlan::analyze(query);
        let unsatisfiable = plan.is_unsatisfiable();
        let compiled = plan.compile_flat_preflight();
        let required_mask = if unsatisfiable {
            0
        } else {
            GpuPreflightPipeline::required_pipeline_mask(&compiled)
        };
        let query_key = QueryKey {
            query: compiled,
            challenges: query.challenges.bits(),
            max_depth: plan.generation_depth(),
            wants_vault: plan.wants_vault_treasure(),
            high_core_workers: workers > IGPU_HIGH_CORE_WORKER_THRESHOLD,
        };
        let snap = manager().snapshot();
        let (st, rsn) = compute_initial_status(
            &snap,
            &query_key,
            workers,
            required_mask,
            unsatisfiable,
            manager().query_decision(&query_key),
        );
        Self {
            query_key,
            workers,
            required_mask,
            unsatisfiable,
            state: AtomicI64::new(st as i64),
            reason: AtomicI64::new(rsn as i64),
            failed_reason: AtomicI64::new(GpuReason::None as i64),
            screened: AtomicU64::new(0),
            passed: AtomicU64::new(0),
            frozen: AtomicBool::new(false),
            failed_in_session: AtomicBool::new(false),
            sizer: Mutex::new(WindowSizer::new(snap.max_chunk_seeds, workers)),
        }
    }

    pub(super) fn status(&self) -> GpuStatus {
        GpuStatus {
            state: GpuState::from_raw(self.state.load(Ordering::Acquire)),
            reason: GpuReason::from_raw(self.reason.load(Ordering::Acquire)),
            screened: self.screened.load(Ordering::Relaxed),
            passed: self.passed.load(Ordering::Relaxed),
        }
    }

    /// Whether the query has any filter the GPU can check.
    pub(super) const fn can_screen(&self) -> bool {
        !self.unsatisfiable && self.required_mask != 0
    }

    fn set_status(&self, state: GpuState, reason: GpuReason) {
        if !self.frozen.load(Ordering::Acquire) {
            self.reason.store(reason as i64, Ordering::Release);
            self.state.store(state as i64, Ordering::Release);
        }
    }

    fn record_failure(&self, state: GpuState, reason: GpuReason) {
        if state == GpuState::Failed {
            self.failed_reason.store(reason as i64, Ordering::Release);
            self.failed_in_session.store(true, Ordering::Release);
        }
        self.set_status(state, reason);
    }

    fn handle_err(&self, err: (GpuState, GpuReason), mgr_off: bool) {
        match err {
            (GpuState::Off, _) if mgr_off => self.set_status(GpuState::Off, GpuReason::None),
            (GpuState::Off, _) => {}
            (state, reason) => self.record_failure(state, reason),
        }
    }

    fn handle_setup_err(
        &self,
        err: (GpuState, GpuReason),
        mode: GpuMode,
        stop: &AtomicBool,
    ) -> Option<u32> {
        let is_off = err.0 == GpuState::Off;
        self.handle_err(err, manager().mode() == GpuMode::Off);
        if !is_off {
            manager().wait_while_mode(mode, stop);
        }
        None
    }

    /// Reports `state` and blocks until the mode is no longer `mode`.
    fn park(
        &self,
        state: GpuState,
        reason: GpuReason,
        mode: GpuMode,
        stop: &AtomicBool,
    ) -> Option<u32> {
        self.set_status(state, reason);
        manager().wait_while_mode(mode, stop);
        None
    }

    fn lock_sizer(&self) -> std::sync::MutexGuard<'_, WindowSizer> {
        self.sizer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn compute_initial_status(
    snap: &ManagerSnapshot,
    query_key: &QueryKey,
    workers: usize,
    required_mask: u8,
    unsatisfiable: bool,
    decision: Option<QueryDecision>,
) -> (GpuState, GpuReason) {
    if snap.mode == GpuMode::Off {
        return (GpuState::Off, GpuReason::None);
    }
    if snap.info.state == GpuState::Unavailable
        || (snap.info.state == GpuState::Failed && !snap.allow_one_auto_retry)
    {
        return (snap.info.state, snap.info.reason);
    }
    if unsatisfiable || (required_mask == 0 && snap.info.state == GpuState::Idle) {
        return (GpuState::Idle, GpuReason::NoFilters);
    }
    if required_mask != 0 && snap.info.state == GpuState::Idle {
        if let Some(class) = snap.adapter_class
            && matches!(
                static_auto_route(class, &query_key.query, workers),
                AutoRouteDecision::SkipLowGain { .. }
            )
        {
            return (GpuState::Idle, GpuReason::LowGain);
        }
        if decision == Some(QueryDecision::LowGain) {
            return (GpuState::Idle, GpuReason::LowGain);
        }
        if (snap.checked_pipelines & required_mask) == required_mask
            && decision == Some(QueryDecision::Accepted)
        {
            return (GpuState::Active, GpuReason::None);
        }
    }
    (GpuState::Starting, GpuReason::None)
}

impl Screener for SessionScreener {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        let mgr = manager();
        if stop.load(Ordering::Acquire) {
            return None;
        }
        // Read once, so a switch during this call ends the wait below.
        let mode = mgr.mode();
        if mode == GpuMode::Off {
            return self.park(GpuState::Off, GpuReason::None, mode, stop);
        }
        if self.failed_in_session.load(Ordering::Acquire) {
            let reason = GpuReason::from_raw(self.failed_reason.load(Ordering::Acquire));
            return self.park(GpuState::Failed, reason, mode, stop);
        }
        if !self.can_screen() {
            return match mgr.ensure_probed(Some(stop)) {
                Ok(_) => self.park(GpuState::Idle, GpuReason::NoFilters, mode, stop),
                Err(err) => self.handle_setup_err(err, mode, stop),
            };
        }
        if mgr.query_decision(&self.query_key) == Some(QueryDecision::LowGain) {
            return self.park(GpuState::Idle, GpuReason::LowGain, mode, stop);
        }
        let adapter_class = match mgr.ensure_probed(Some(stop)) {
            Ok(class) => class,
            Err(err) => return self.handle_setup_err(err, mode, stop),
        };
        if matches!(
            static_auto_route(adapter_class, &self.query_key.query, self.workers),
            AutoRouteDecision::SkipLowGain { .. }
        ) {
            mgr.record_query_decision(&self.query_key, QueryDecision::LowGain);
            return self.park(GpuState::Idle, GpuReason::LowGain, mode, stop);
        }
        match mgr.prepare_pipelines(self.query_key.query, self.required_mask, stop) {
            Ok(max_chunk) => {
                let mut sizer = self.lock_sizer();
                sizer.set_max_chunk(max_chunk);
                let next = if mgr.query_decision(&self.query_key) == Some(QueryDecision::Accepted) {
                    GpuState::Active
                } else {
                    GpuState::Starting
                };
                self.set_status(next, GpuReason::None);
                Some(sizer.current)
            }
            Err(err) => self.handle_setup_err(err, mode, stop),
        }
    }

    fn ready_window_size(&self) -> Option<u32> {
        (self.can_screen()
            && !self.failed_in_session.load(Ordering::Acquire)
            && manager().is_ready(&self.query_key, self.required_mask))
        .then(|| self.lock_sizer().current)
    }

    fn screen_window(&self, start_seed: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        let mgr = manager();
        let header = FlatSeedBatchHeader::new(
            start_seed,
            count,
            u32::from(self.query_key.challenges),
            u32::from(self.query_key.max_depth),
            self.query_key.wants_vault,
        );
        let reply = match mgr.screen_batch(header, self.query_key.query, stop) {
            Ok(reply) => reply,
            Err(err) => {
                self.handle_err(err, mgr.mode() == GpuMode::Off);
                return ScreenOutcome::Fallback;
            }
        };
        let n_surv = reply.survivors.len();
        self.screened.fetch_add(u64::from(count), Ordering::Relaxed);
        self.passed.fetch_add(n_surv as u64, Ordering::Relaxed);
        if mgr.query_decision(&self.query_key).is_none() {
            let ok = passes_measured_gain_gate(
                mgr.adapter_class(),
                &self.query_key.query,
                self.workers,
                u64::from(count),
                n_surv,
            );
            if ok {
                mgr.record_query_decision(&self.query_key, QueryDecision::Accepted);
                self.set_status(GpuState::Active, GpuReason::None);
            } else {
                if count >= MIN_CACHEABLE_LOW_GAIN_WINDOW {
                    mgr.record_query_decision(&self.query_key, QueryDecision::LowGain);
                }
                self.set_status(GpuState::Idle, GpuReason::LowGain);
            }
        } else {
            self.set_status(GpuState::Active, GpuReason::None);
        }
        self.lock_sizer().observe(count, n_surv, reply.elapsed);
        ScreenOutcome::Screened(reply.survivors)
    }

    fn wake(&self) {
        manager().notify_all();
    }

    fn on_search_end(&self) {
        self.frozen.store(true, Ordering::Release);
    }
}
