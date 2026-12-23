//! Per-session [`Screener`] bridging `shpd-seedfinder-core::search` with the
//! process-wide GPU manager, 1-window selectivity gate, and bounded window sizing.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::{FloorGate as _, ScreenOutcome, Screener};
use shpd_seedfinder_gpu::GpuPreflightPipeline;

use super::manager::{ManagerSnapshot, QueryDecision, QueryKey, manager};
use super::{GpuMode, GpuReason, GpuState, GpuStatus};

const INITIAL_WINDOW_SEEDS: u32 = 65_536;
const MIN_WINDOW_SEEDS: u32 = 4_096;
const MAX_WINDOW_SEEDS: u32 = 2_097_152;
const TARGET_GPU_MS: f64 = 12.0;
const CPU_BUDGET_PER_WORKER: f64 = 500.0;
const MAX_SURVIVAL_NUM: u64 = 3;
const MAX_SURVIVAL_DEN: u64 = 100;
const MIN_CACHEABLE_LOW_GAIN_WINDOW: u32 = 512;

struct WindowSizer {
    current: u32,
    max_chunk: u32,
    workers: usize,
}

impl WindowSizer {
    fn new(max_chunk: u32, workers: usize) -> Self {
        let cap = max_chunk.clamp(1, MAX_WINDOW_SEEDS);
        Self {
            current: INITIAL_WINDOW_SEEDS.min(cap),
            max_chunk: cap,
            workers: workers.max(1),
        }
    }

    fn set_max_chunk(&mut self, max_chunk: u32) {
        self.max_chunk = max_chunk.clamp(1, MAX_WINDOW_SEEDS);
        self.current = self.current.clamp(1, self.max_chunk);
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn observe(&mut self, count: u32, survivors: usize, gpu_elapsed: Duration) {
        let lo = f64::from(MIN_WINDOW_SEEDS.min(self.max_chunk).max(1));
        let hi = f64::from(self.max_chunk);
        let gpu_ms = (gpu_elapsed.as_secs_f64() * 1_000.0).max(0.25);
        let gpu_target = (f64::from(count) * (TARGET_GPU_MS / gpu_ms)).clamp(lo, hi);
        let survival = (survivors as f64 + 1.0) / f64::from(count.max(1));
        let cpu_target = ((self.workers as f64 * CPU_BUDGET_PER_WORKER) / survival).clamp(lo, hi);
        let prev = f64::from(self.current.max(MIN_WINDOW_SEEDS.min(self.max_chunk)));
        let blended = (prev * 0.5 + gpu_target.min(cpu_target) * 0.5).clamp(prev * 0.5, prev * 2.0);
        self.current = (blended as u32).clamp(lo as u32, self.max_chunk);
    }
}

pub(super) struct SessionScreener {
    compiled: FlatPreflightQuery,
    query_key: QueryKey,
    required_mask: u8,
    unsatisfiable: bool,
    generation_depth: u8,
    challenges: u16,
    wants_vault: bool,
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
        let generation_depth = plan.generation_depth();
        let challenges = query.challenges.bits();
        let wants_vault = plan.wants_vault_treasure();
        let query_key = QueryKey::from_parts(&compiled, challenges, generation_depth, wants_vault);
        let mgr = manager();
        let snap = mgr.snapshot();
        let (st, rsn) = compute_initial_status(
            &snap,
            required_mask,
            unsatisfiable,
            mgr.query_decision(&query_key),
        );
        Self {
            compiled,
            query_key,
            required_mask,
            unsatisfiable,
            generation_depth,
            challenges,
            wants_vault,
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
    if required_mask != 0
        && snap.info.state == GpuState::Idle
        && (snap.checked_pipelines & required_mask) == required_mask
        && let Some(d) = decision
    {
        return match d {
            QueryDecision::Accepted => (GpuState::Active, GpuReason::None),
            QueryDecision::LowGain => (GpuState::Idle, GpuReason::LowGain),
        };
    }
    (GpuState::Starting, GpuReason::None)
}

impl Screener for SessionScreener {
    fn next_window_size(&self, stop: &AtomicBool) -> Option<u32> {
        let mgr = manager();
        if stop.load(Ordering::Acquire) {
            return None;
        }
        // Read once, so a switch during this call ends the wait below at once.
        let mode = mgr.mode();
        if mode == GpuMode::Off {
            return self.park(GpuState::Off, GpuReason::None, mode, stop);
        }
        if self.failed_in_session.load(Ordering::Acquire) {
            let reason = GpuReason::from_raw(self.failed_reason.load(Ordering::Acquire));
            return self.park(GpuState::Failed, reason, mode, stop);
        }
        if self.unsatisfiable || self.required_mask == 0 {
            match mgr.ensure_probed(Some(stop)) {
                Ok(()) => return self.park(GpuState::Idle, GpuReason::NoFilters, mode, stop),
                Err(err) => self.handle_err(err, mgr.mode() == GpuMode::Off),
            }
            mgr.wait_while_mode(mode, stop);
            return None;
        }
        if mgr.query_decision(&self.query_key) == Some(QueryDecision::LowGain) {
            return self.park(GpuState::Idle, GpuReason::LowGain, mode, stop);
        }
        match mgr.prepare_pipelines(self.compiled, self.required_mask, stop) {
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
            Err(err) => {
                let is_off = err.0 == GpuState::Off;
                self.handle_err(err, mgr.mode() == GpuMode::Off);
                if !is_off {
                    mgr.wait_while_mode(mode, stop);
                }
                None
            }
        }
    }

    fn screen_window(&self, start_seed: u64, count: u32, stop: &AtomicBool) -> ScreenOutcome {
        let mgr = manager();
        let header = FlatSeedBatchHeader {
            start_seed: U64LoHi::from_u64(start_seed),
            count,
            max_depth: u32::from(self.generation_depth),
            challenges: u32::from(self.challenges),
            flags: u32::from(self.wants_vault),
            ..FlatSeedBatchHeader::default()
        };
        let reply = match mgr.screen_batch(header, self.compiled, stop) {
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
            let ok = (n_surv as u64) * MAX_SURVIVAL_DEN <= u64::from(count) * MAX_SURVIVAL_NUM;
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
