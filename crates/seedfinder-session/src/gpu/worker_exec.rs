//! GPU worker thread execution loop, crash-marker bracketing, and driver calls.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

use super::driver::{DeviceIdentity, DriverError, GpuBackendDriver, LiveGpuHandle};
use super::markers::CrashMarkerGuard;
use super::self_check::{SelfCheckError, run_pipeline_self_check};
use super::worker::{BatchReply, ReplySlot, WorkerCmd, WorkerErr, WorkerQueue, WorkerResponse};

struct LiveState {
    handle: Box<dyn LiveGpuHandle>,
    checked_pipelines: u8,
    ran_first_batch: bool,
}

fn map_driver_err(err: &DriverError) -> WorkerErr {
    match err {
        DriverError::NoAdapter => WorkerErr::NoAdapter,
        DriverError::SoftwareOnly => WorkerErr::SoftwareOnly,
        DriverError::InitFailed(_) => WorkerErr::InitFailed,
        DriverError::DeviceLost(_) => WorkerErr::DeviceLost,
        DriverError::Timeout(_) => WorkerErr::TimedOut,
    }
}

fn is_cancelled(mode_off: &AtomicBool, reply: &ReplySlot) -> bool {
    mode_off.load(Ordering::Acquire) || reply.is_abandoned()
}

pub(super) fn worker_thread_main(
    driver: &dyn GpuBackendDriver,
    state_dir: Option<&Path>,
    version_key: &str,
    queue: &(Mutex<WorkerQueue>, Condvar),
    busy: &AtomicBool,
    idle: &(Mutex<()>, Condvar),
    mode_off: &AtomicBool,
) {
    let mut live: Option<LiveState> = None;
    loop {
        let job = {
            let (lock, cv) = queue;
            let mut q = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            loop {
                if q.discarded {
                    drop(live);
                    return;
                }
                if let Some(job) = q.jobs.pop_front() {
                    break job;
                }
                q = cv
                    .wait(q)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };

        if is_cancelled(mode_off, &job.reply) {
            let resp = match job.cmd {
                WorkerCmd::Init => WorkerResponse::Init(Err(WorkerErr::Interrupted)),
                WorkerCmd::Prepare { .. } => WorkerResponse::Prepare(Err(WorkerErr::Interrupted)),
                WorkerCmd::Screen { .. } => WorkerResponse::Screen(Err(WorkerErr::Interrupted)),
            };
            job.reply.complete(resp);
            continue;
        }

        busy.store(true, Ordering::Release);
        let resp = catch_unwind(AssertUnwindSafe(|| {
            execute_job(
                &job.cmd,
                &mut live,
                driver,
                state_dir,
                version_key,
                mode_off,
                &job.reply,
            )
        }))
        .unwrap_or_else(|_| {
            live = None;
            WorkerResponse::Init(Err(WorkerErr::InitFailed))
        });
        busy.store(false, Ordering::Release);
        {
            let (lock, cv) = idle;
            let _g = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cv.notify_all();
        }
        job.reply.complete(resp);
    }
}

fn ensure_live<'a>(
    live: &'a mut Option<LiveState>,
    driver: &dyn GpuBackendDriver,
    state_dir: Option<&Path>,
    version: &str,
    mode_off: &AtomicBool,
    reply: &ReplySlot,
) -> Result<&'a mut LiveState, WorkerErr> {
    if live.is_none() {
        if is_cancelled(mode_off, reply) {
            return Err(WorkerErr::Interrupted);
        }
        let guard = CrashMarkerGuard::enter(state_dir, version);
        let init_res = driver.init();
        drop(guard);
        if is_cancelled(mode_off, reply) {
            return Err(WorkerErr::Interrupted);
        }
        let handle = init_res.map_err(|e| map_driver_err(&e))?;
        *live = Some(LiveState {
            handle,
            checked_pipelines: 0,
            ran_first_batch: false,
        });
    }
    live.as_mut().ok_or(WorkerErr::InitFailed)
}

fn execute_job(
    cmd: &WorkerCmd,
    live: &mut Option<LiveState>,
    driver: &dyn GpuBackendDriver,
    state_dir: Option<&Path>,
    version: &str,
    mode_off: &AtomicBool,
    reply: &ReplySlot,
) -> WorkerResponse {
    match *cmd {
        WorkerCmd::Init => WorkerResponse::Init(
            ensure_live(live, driver, state_dir, version, mode_off, reply)
                .map(|s| s.handle.identity()),
        ),
        WorkerCmd::Prepare {
            query,
            required_mask,
        } => WorkerResponse::Prepare(run_prepare(
            live,
            driver,
            state_dir,
            version,
            mode_off,
            reply,
            &query,
            required_mask,
        )),
        WorkerCmd::Screen { header, query } => WorkerResponse::Screen(run_screen(
            live, state_dir, version, mode_off, reply, &header, &query,
        )),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_prepare(
    live: &mut Option<LiveState>,
    driver: &dyn GpuBackendDriver,
    state_dir: Option<&Path>,
    version: &str,
    mode_off: &AtomicBool,
    reply: &ReplySlot,
    query: &FlatPreflightQuery,
    required_mask: u8,
) -> Result<(DeviceIdentity, u8), WorkerErr> {
    let state = ensure_live(live, driver, state_dir, version, mode_off, reply)?;
    let identity = state.handle.identity();
    let unchecked = required_mask & !state.checked_pipelines;
    if unchecked == 0 {
        return Ok((identity, state.checked_pipelines));
    }

    let guard = CrashMarkerGuard::enter(state_dir, version);
    if let Err(err) = state.handle.warmup(query) {
        drop(guard);
        *live = None;
        return Err(if is_cancelled(mode_off, reply) {
            WorkerErr::Interrupted
        } else {
            map_driver_err(&err)
        });
    }
    let check_res = run_pipeline_self_check(state.handle.as_mut(), unchecked, &|| {
        is_cancelled(mode_off, reply)
    });
    drop(guard);

    match check_res {
        Ok(()) => {
            if is_cancelled(mode_off, reply) {
                return Err(WorkerErr::Interrupted);
            }
            state.checked_pipelines |= unchecked;
            Ok((identity, state.checked_pipelines))
        }
        Err(SelfCheckError::Interrupted) => Err(WorkerErr::Interrupted),
        Err(SelfCheckError::Mismatch) => {
            *live = None;
            Err(WorkerErr::CheckFailed {
                device_name: identity.device_name,
            })
        }
        Err(SelfCheckError::Driver(err)) => {
            *live = None;
            Err(if is_cancelled(mode_off, reply) {
                WorkerErr::Interrupted
            } else {
                map_driver_err(&err)
            })
        }
    }
}

fn run_screen(
    live: &mut Option<LiveState>,
    state_dir: Option<&Path>,
    version: &str,
    mode_off: &AtomicBool,
    reply: &ReplySlot,
    header: &FlatSeedBatchHeader,
    query: &FlatPreflightQuery,
) -> Result<BatchReply, WorkerErr> {
    let Some(state) = live.as_mut() else {
        return Err(WorkerErr::DeviceLost);
    };
    let guard = (!state.ran_first_batch).then(|| CrashMarkerGuard::enter(state_dir, version));
    let started = Instant::now();
    let res = state.handle.screen_batch(header, query);
    drop(guard);
    match res {
        Ok(mut survivors) => {
            state.ran_first_batch = true;
            if is_cancelled(mode_off, reply) {
                return Err(WorkerErr::Interrupted);
            }
            survivors.sort_unstable();
            Ok(BatchReply {
                survivors,
                elapsed: started.elapsed(),
            })
        }
        Err(err) => {
            *live = None;
            Err(if is_cancelled(mode_off, reply) {
                WorkerErr::Interrupted
            } else {
                map_driver_err(&err)
            })
        }
    }
}
