//! Single process-owned GPU worker thread client with abandonable reply slots
//! and bounded timeouts.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

use super::driver::{DeviceIdentity, GpuBackendDriver};
use super::worker_exec::worker_thread_main;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Clone, Debug)]
pub(super) enum WorkerErr {
    Interrupted,
    NoAdapter,
    SoftwareOnly,
    InitFailed,
    CheckFailed { device_name: Option<String> },
    DeviceLost,
    TimedOut,
}

#[derive(Clone, Debug)]
pub(super) struct BatchReply {
    pub(super) survivors: Vec<u32>,
    pub(super) elapsed: Duration,
}

#[derive(Clone, Debug)]
pub(super) enum WorkerResponse {
    Init(Result<DeviceIdentity, WorkerErr>),
    Prepare(Result<(DeviceIdentity, u8), WorkerErr>),
    Screen(Result<BatchReply, WorkerErr>),
}

pub(super) enum WorkerCmd {
    Init,
    Prepare {
        query: FlatPreflightQuery,
        required_mask: u8,
    },
    Screen {
        header: FlatSeedBatchHeader,
        query: FlatPreflightQuery,
    },
}

pub(super) struct ReplySlot {
    value: Mutex<Option<WorkerResponse>>,
    cv: Condvar,
    abandoned: AtomicBool,
}

impl ReplySlot {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            value: Mutex::new(None),
            cv: Condvar::new(),
            abandoned: AtomicBool::new(false),
        })
    }

    pub(super) fn wake(&self) {
        let _guard = lock(&self.value);
        self.cv.notify_all();
    }

    fn abandon(&self) {
        self.abandoned.store(true, Ordering::Release);
        self.wake();
    }

    pub(super) fn is_abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Acquire)
    }

    pub(super) fn complete(&self, response: WorkerResponse) {
        *lock(&self.value) = Some(response);
        self.cv.notify_all();
    }

    fn wait(
        &self,
        timeout: Duration,
        mode_off: &AtomicBool,
        stop: Option<&AtomicBool>,
    ) -> Result<WorkerResponse, WaitOutcome> {
        let deadline = Instant::now() + timeout;
        let mut guard = lock(&self.value);
        loop {
            if let Some(resp) = guard.take() {
                return Ok(resp);
            }
            if mode_off.load(Ordering::Acquire) || stop.is_some_and(|s| s.load(Ordering::Acquire)) {
                self.abandoned.store(true, Ordering::Release);
                return Err(WaitOutcome::Interrupted);
            }
            let now = Instant::now();
            if now >= deadline {
                self.abandoned.store(true, Ordering::Release);
                return Err(WaitOutcome::TimedOut);
            }
            let (next, _) = self
                .cv
                .wait_timeout(guard, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard = next;
        }
    }
}

enum WaitOutcome {
    Interrupted,
    TimedOut,
}

pub(super) struct WorkerJob {
    pub(super) cmd: WorkerCmd,
    pub(super) reply: Arc<ReplySlot>,
}

#[derive(Default)]
pub(super) struct WorkerQueue {
    pub(super) jobs: VecDeque<WorkerJob>,
    pub(super) discarded: bool,
}

pub(super) struct GpuWorkerClient {
    queue: Arc<(Mutex<WorkerQueue>, Condvar)>,
    busy: Arc<AtomicBool>,
    idle: Arc<(Mutex<()>, Condvar)>,
    mode_off: Arc<AtomicBool>,
    waiters: Mutex<Vec<Weak<ReplySlot>>>,
}

impl GpuWorkerClient {
    pub(super) fn spawn(
        driver: Box<dyn GpuBackendDriver>,
        state_dir: Option<PathBuf>,
        version_key: String,
        mode_off: Arc<AtomicBool>,
    ) -> Arc<Self> {
        let queue = Arc::new((Mutex::new(WorkerQueue::default()), Condvar::new()));
        let busy = Arc::new(AtomicBool::new(false));
        let idle = Arc::new((Mutex::new(()), Condvar::new()));
        let (tq, tb, ti, tm) = (
            Arc::clone(&queue),
            Arc::clone(&busy),
            Arc::clone(&idle),
            Arc::clone(&mode_off),
        );
        std::thread::Builder::new()
            .name("shpd-gpu-worker".into())
            .spawn(move || {
                worker_thread_main(
                    driver.as_ref(),
                    state_dir.as_deref(),
                    &version_key,
                    &tq,
                    &tb,
                    &ti,
                    &tm,
                );
            })
            .expect("failed to spawn shpd-gpu-worker thread");
        Arc::new(Self {
            queue,
            busy,
            idle,
            mode_off,
            waiters: Mutex::new(Vec::new()),
        })
    }

    pub(super) fn discard(&self) {
        let (q_lock, cv) = &*self.queue;
        let mut q = lock(q_lock);
        q.discarded = true;
        while let Some(job) = q.jobs.pop_front() {
            job.reply
                .complete(WorkerResponse::Init(Err(WorkerErr::Interrupted)));
        }
        cv.notify_all();
        drop(q);
        self.wake_waiters();
    }

    pub(super) fn wake_waiters(&self) {
        lock(&self.waiters).retain(|w| {
            w.upgrade().is_some_and(|slot| {
                slot.wake();
                true
            })
        });
    }

    pub(super) fn wait_until_quiet(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let (i_lock, cv) = &*self.idle;
        let mut guard = lock(i_lock);
        while self.busy.load(Ordering::Acquire) {
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (next, _) = cv
                .wait_timeout(guard, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard = next;
        }
        true
    }

    fn call(
        &self,
        cmd: WorkerCmd,
        timeout: Duration,
        stop: Option<&AtomicBool>,
    ) -> Result<WorkerResponse, WaitOutcome> {
        let slot = ReplySlot::new();
        {
            let mut waiters = lock(&self.waiters);
            waiters.retain(|w| w.strong_count() > 0);
            waiters.push(Arc::downgrade(&slot));
        }
        {
            let (q_lock, cv) = &*self.queue;
            let mut q = lock(q_lock);
            if q.discarded {
                return Err(WaitOutcome::Interrupted);
            }
            q.jobs.push_back(WorkerJob {
                cmd,
                reply: Arc::clone(&slot),
            });
            cv.notify_one();
        }
        let res = slot.wait(timeout, &self.mode_off, stop);
        if res.is_err() {
            slot.abandon();
        }
        res
    }

    pub(super) fn call_init(
        &self,
        timeout: Duration,
        stop: Option<&AtomicBool>,
    ) -> Result<DeviceIdentity, WorkerErr> {
        match self.call(WorkerCmd::Init, timeout, stop) {
            Ok(WorkerResponse::Init(res)) => res,
            Ok(_) | Err(WaitOutcome::Interrupted) => Err(WorkerErr::Interrupted),
            Err(WaitOutcome::TimedOut) => Err(WorkerErr::TimedOut),
        }
    }

    pub(super) fn call_prepare(
        &self,
        query: FlatPreflightQuery,
        required_mask: u8,
        timeout: Duration,
        stop: Option<&AtomicBool>,
    ) -> Result<(DeviceIdentity, u8), WorkerErr> {
        let cmd = WorkerCmd::Prepare {
            query,
            required_mask,
        };
        match self.call(cmd, timeout, stop) {
            Ok(WorkerResponse::Prepare(res)) => res,
            Ok(_) | Err(WaitOutcome::Interrupted) => Err(WorkerErr::Interrupted),
            Err(WaitOutcome::TimedOut) => Err(WorkerErr::TimedOut),
        }
    }

    pub(super) fn call_screen(
        &self,
        header: FlatSeedBatchHeader,
        query: FlatPreflightQuery,
        timeout: Duration,
        stop: Option<&AtomicBool>,
    ) -> Result<BatchReply, WorkerErr> {
        match self.call(WorkerCmd::Screen { header, query }, timeout, stop) {
            Ok(WorkerResponse::Screen(res)) => res,
            Ok(_) | Err(WaitOutcome::Interrupted) => Err(WorkerErr::Interrupted),
            Err(WaitOutcome::TimedOut) => Err(WorkerErr::TimedOut),
        }
    }
}
