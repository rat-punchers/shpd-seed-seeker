//! GPU worker thread execution loop, crash-marker bracketing, and driver calls.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

use super::driver::{GpuBackendDriver, LiveGpuHandle};
use super::markers::CrashMarkerGuard;
use super::self_check::run_pipeline_self_check;
use super::worker::{
    BatchReply, ReplySlot, WorkerCmd, WorkerErr, WorkerQueue, WorkerReply, WorkerResult,
};

struct LiveState {
    handle: Box<dyn LiveGpuHandle>,
    checked_pipelines: u8,
    ran_first_batch: bool,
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
            job.reply.complete(Err(WorkerErr::Interrupted));
            continue;
        }

        busy.store(true, Ordering::Release);
        let result = catch_unwind(AssertUnwindSafe(|| {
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
            Err(match job.cmd {
                WorkerCmd::Init | WorkerCmd::Prepare { .. } => WorkerErr::InitFailed,
                WorkerCmd::Screen { .. } => WorkerErr::DeviceLost,
            })
        });
        busy.store(false, Ordering::Release);
        {
            let (lock, cv) = idle;
            let _g = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cv.notify_all();
        }
        job.reply.complete(result);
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
        let handle = init_res?;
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
) -> WorkerResult {
    match *cmd {
        WorkerCmd::Init => ensure_live(live, driver, state_dir, version, mode_off, reply)
            .map(|s| WorkerReply::Ready(s.handle.identity())),
        WorkerCmd::Prepare {
            query,
            required_mask,
        } => run_prepare(
            live,
            driver,
            state_dir,
            version,
            mode_off,
            reply,
            &query,
            required_mask,
        ),
        WorkerCmd::Screen { header, query } => {
            run_screen(live, state_dir, version, mode_off, reply, &header, &query)
        }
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
) -> WorkerResult {
    let state = ensure_live(live, driver, state_dir, version, mode_off, reply)?;
    let identity = state.handle.identity();
    let unchecked = required_mask & !state.checked_pipelines;
    if unchecked == 0 {
        return Ok(WorkerReply::Prepared(identity, state.checked_pipelines));
    }

    let guard = CrashMarkerGuard::enter(state_dir, version);
    let checked = state.handle.warmup(query).and_then(|()| {
        run_pipeline_self_check(state.handle.as_mut(), unchecked, &|| {
            is_cancelled(mode_off, reply)
        })
    });
    drop(guard);

    match checked {
        Ok(()) if is_cancelled(mode_off, reply) => Err(WorkerErr::Interrupted),
        Ok(()) => {
            state.checked_pipelines |= unchecked;
            Ok(WorkerReply::Prepared(identity, state.checked_pipelines))
        }
        // Nothing is wrong with the device, so keep it for the next search.
        Err(WorkerErr::Interrupted) => Err(WorkerErr::Interrupted),
        Err(err) => {
            *live = None;
            // Wrong results count even when nobody waits for them any more.
            let check_failed = matches!(err, WorkerErr::CheckFailed { .. });
            Err(if !check_failed && is_cancelled(mode_off, reply) {
                WorkerErr::Interrupted
            } else {
                err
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
) -> WorkerResult {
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
            Ok(WorkerReply::Screened(BatchReply {
                survivors,
                elapsed: started.elapsed(),
            }))
        }
        Err(err) => {
            *live = None;
            Err(if is_cancelled(mode_off, reply) {
                WorkerErr::Interrupted
            } else {
                err
            })
        }
    }
}
