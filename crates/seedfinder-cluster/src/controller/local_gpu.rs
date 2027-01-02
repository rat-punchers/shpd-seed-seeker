//! Local Stage-A GPU-screened runner pool and local execution abstraction.

use super::{
    local_gpu_runner::{GpuUpdate, run_lease, send_update},
    local_screener::LocalScreener,
    search::Run,
};
use crate::{
    ranges::{INITIAL_SIZE, Lease},
    scan::{Pool, Report},
    wire::{Range, Task},
};
use shpd_seedfinder_core::{feasibility::QueryPlan, query::SearchQuery, search::Screener};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicI64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
};

const GPU_INITIAL_LEASE: u64 = 65_536;

pub(super) struct LocalGpuPool {
    current_job: Arc<AtomicI64>,
    pending: Arc<Mutex<Option<Task>>>,
    wake: Option<SyncSender<()>>,
    reports: Option<Receiver<GpuUpdate>>,
    output: SyncSender<GpuUpdate>,
    screener: Arc<LocalScreener>,
    search: SearchQuery,
    plan: QueryPlan,
    workers: usize,
    worker: Option<JoinHandle<()>>,
    setup: Option<JoinHandle<()>>,
}

impl LocalGpuPool {
    pub fn new(run: &Run, screener: Arc<dyn Screener>) -> Self {
        let (output, reports) = mpsc::sync_channel(4);
        Self {
            current_job: Arc::new(AtomicI64::new(0)),
            pending: Arc::new(Mutex::new(None)),
            wake: None,
            reports: Some(reports),
            output,
            screener: Arc::new(LocalScreener::new(screener)),
            search: run.search.clone(),
            plan: run.plan.clone(),
            workers: run.workers,
            worker: None,
            setup: None,
        }
    }

    fn ensure_worker(&mut self) -> Result<(), ()> {
        if self.wake.is_some() {
            return Ok(());
        }
        if self.setup.is_none() {
            let screener = Arc::clone(&self.screener);
            let setup = thread::Builder::new()
                .name("seed-local-setup".into())
                .spawn(move || screener.run_setup())
                .map_err(|_| ())?;
            self.setup = Some(setup);
        }
        let (wake, signals) = mpsc::sync_channel(1);
        let current_job = Arc::clone(&self.current_job);
        let pending = Arc::clone(&self.pending);
        let output = self.output.clone();
        let screener = Arc::clone(&self.screener);
        let search = self.search.clone();
        let plan = self.plan.clone();
        let workers = self.workers;
        let handle = thread::Builder::new()
            .name("seed-local-gpu".into())
            .spawn(move || {
                for () in signals {
                    let Some(task) = pending
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take()
                    else {
                        continue;
                    };
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run_lease(
                            &task,
                            &current_job,
                            &output,
                            &screener,
                            &search,
                            &plan,
                            workers,
                        )
                    }));
                    if !matches!(res, Ok(Ok(()))) && current_job.load(Ordering::Relaxed) == task.job
                    {
                        let message = serde_json::to_string(&Report::Failed { job: task.job })
                            .expect("plain JSON report");
                        let _ = send_update(
                            &output,
                            &current_job,
                            task.job,
                            GpuUpdate {
                                job: task.job,
                                message,
                                last: true,
                            },
                        );
                    }
                }
            })
            .map_err(|_| ())?;
        self.wake = Some(wake);
        self.worker = Some(handle);
        Ok(())
    }

    pub fn start(&mut self, task: Task) -> Result<(), ()> {
        if task.slot != 0 {
            return Err(());
        }
        self.ensure_worker()?;
        let wake = self.wake.as_ref().ok_or(())?;
        self.current_job.store(task.job, Ordering::Relaxed);
        self.screener.resume();
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(task);
        match wake.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => Ok(()),
            Err(TrySendError::Disconnected(())) => {
                self.stop(None);
                Err(())
            }
        }
    }

    pub fn stop(&self, slot: Option<usize>) {
        if slot.is_none_or(|s| s == 0) {
            self.current_job.store(0, Ordering::Relaxed);
            *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = None;
            self.screener.halt();
        }
    }

    pub fn next(&self) -> Option<String> {
        let reports = self.reports.as_ref()?;
        while let Ok(update) = reports.try_recv() {
            if self.current_job.load(Ordering::Relaxed) == update.job {
                if update.last {
                    self.current_job.store(0, Ordering::Relaxed);
                }
                return Some(update.message);
            }
        }
        None
    }

    pub fn shutdown(&mut self) {
        self.stop(None);
        self.wake.take();
        self.reports.take();
        self.screener.close();
        for thread in [self.worker.take(), self.setup.take()]
            .into_iter()
            .flatten()
        {
            let _ = thread.join();
        }
    }
}

impl Drop for LocalGpuPool {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(super) enum LocalEngine {
    Cpu(Pool),
    Gpu(Box<LocalGpuPool>),
}

impl LocalEngine {
    pub fn new(run: &Run) -> Self {
        if let Some(screener) = &run.screener {
            Self::Gpu(Box::new(LocalGpuPool::new(run, Arc::clone(screener))))
        } else {
            Self::Cpu(Pool::new(run.workers))
        }
    }

    pub fn slot_count(&self, workers: usize) -> usize {
        match self {
            Self::Cpu(_) => workers,
            Self::Gpu(_) => 1,
        }
    }

    pub fn initial_size(&self) -> u64 {
        match self {
            Self::Cpu(_) => INITIAL_SIZE,
            Self::Gpu(_) => GPU_INITIAL_LEASE,
        }
    }

    pub fn start_lease(&mut self, query: &str, lease: &Lease) -> Result<(), ()> {
        let task = Task {
            query_json: query.to_owned(),
            job: lease.job,
            slot: lease.slot,
            range: Range {
                start_seed: lease.start,
                end_seed_exclusive: lease.end,
            },
        };
        match self {
            Self::Cpu(pool) => pool.start(task),
            Self::Gpu(pool) => pool.start(task),
        }
    }

    pub fn stop(&self, slot: Option<usize>) {
        match self {
            Self::Cpu(pool) => pool.stop(slot),
            Self::Gpu(pool) => pool.stop(slot),
        }
    }

    pub fn next(&self) -> Option<String> {
        match self {
            Self::Cpu(pool) => pool.next().map(|u| u.message),
            Self::Gpu(pool) => pool.next(),
        }
    }

    pub fn shutdown(&mut self) {
        match self {
            Self::Cpu(pool) => pool.stop(None),
            Self::Gpu(pool) => pool.shutdown(),
        }
    }

    #[cfg(test)]
    pub fn disconnect_slot_for_test(&mut self, slot: usize) {
        if let Self::Cpu(pool) = self {
            pool.disconnect_slot_for_test(slot);
        }
    }
}
