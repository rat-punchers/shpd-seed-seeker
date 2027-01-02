use super::{PACKET_WATCHDOG, PacketOutcome, execute_packet};
use crate::{pacing, screening::Screening};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

struct PendingPacket {
    job_id: String,
    lease_id: u64,
    from: u64,
    to: u64,
    query_json: String,
    received: Instant,
    cancel: Arc<AtomicBool>,
    result: SyncSender<PacketOutcome>,
}

impl PendingPacket {
    fn run(self, workers: usize, screening: &Screening) {
        let run = || {
            execute_packet(
                &self.query_json,
                self.from,
                self.to,
                workers,
                Some(screening),
                &self.cancel,
                PACKET_WATCHDOG,
            )
        };
        let res = catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(()));
        let cancelled = || self.cancel.load(Ordering::Relaxed);
        // The server checks the speed of every packet, even one with matches.
        let tested = res.as_ref().map_or(0, |(to, _)| to - self.from);
        if !pacing::wait(self.received, tested, cancelled) {
            return;
        }
        let elapsed_ms = u64::try_from(self.received.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        let outcome = match res {
            Ok((to, matches)) => PacketOutcome::Done {
                job_id: self.job_id,
                lease_id: self.lease_id,
                from: self.from,
                to,
                elapsed_ms,
                matches,
            },
            Err(()) => PacketOutcome::Failed {
                job_id: self.job_id,
                lease_id: self.lease_id,
            },
        };
        let _ = self.result.send(outcome);
    }
}

struct ActivePacket {
    job_id: String,
    cancel: Arc<AtomicBool>,
    outcome: Receiver<PacketOutcome>,
}

/// Coordinator thread running at most one packet at a time across scoped workers.
pub(crate) struct PacketRunner {
    pending: Arc<Mutex<Option<PendingPacket>>>,
    wake: Option<SyncSender<()>>,
    worker: Option<JoinHandle<()>>,
    active: Option<ActivePacket>,
    screening: Arc<Screening>,
}

impl PacketRunner {
    pub(crate) fn new(workers: usize) -> Result<Self, &'static str> {
        Self::with_screening(workers, Screening::new(workers))
    }

    pub(crate) fn with_screening(
        workers: usize,
        screening: Screening,
    ) -> Result<Self, &'static str> {
        let screening = Arc::new(screening);
        let worker_screening = Arc::clone(&screening);
        let pending: Arc<Mutex<Option<PendingPacket>>> = Arc::new(Mutex::new(None));
        let (wake, signals) = mpsc::sync_channel(1);
        let shared = Arc::clone(&pending);
        let worker = thread::Builder::new()
            .name("seed-pool-runner".into())
            .spawn(move || {
                for () in signals {
                    // Never hold the pending lock while running or reporting a scan.
                    let packet = shared.lock().unwrap_or_else(PoisonError::into_inner).take();
                    if let Some(packet) = packet {
                        packet.run(workers, &worker_screening);
                    }
                }
            })
            .map_err(|_| "Could not start the pool worker thread.")?;
        Ok(Self {
            pending,
            wake: Some(wake),
            worker: Some(worker),
            active: None,
            screening,
        })
    }

    pub(crate) fn active_job_id(&self) -> Option<&str> {
        self.active.as_ref().map(|packet| packet.job_id.as_str())
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn start(
        &mut self,
        job_id: String,
        lease_id: u64,
        from: u64,
        to: u64,
        query_json: String,
    ) -> Result<(), ()> {
        self.cancel_all();
        let cancel = Arc::new(AtomicBool::new(false));
        // One result per assignment. Dropping the old receiver discards even a
        // late result with identical job and lease IDs and never blocks shutdown.
        let (result, outcome) = mpsc::sync_channel(1);
        self.active = Some(ActivePacket {
            job_id: job_id.clone(),
            cancel: Arc::clone(&cancel),
            outcome,
        });
        let pkt = PendingPacket {
            job_id,
            lease_id,
            from,
            to,
            query_json,
            received: Instant::now(),
            cancel,
            result,
        };
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(pkt);
        match self.wake.as_ref().ok_or(())?.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => Ok(()),
            Err(TrySendError::Disconnected(())) => {
                self.cancel_all();
                Err(())
            }
        }
    }

    pub(crate) fn cancel_job(&mut self, job_id: &str) {
        if self.active_job_id() == Some(job_id) {
            self.cancel_all();
        }
    }

    pub(crate) fn cancel_all(&mut self) {
        if let Some(packet) = self.active.take() {
            packet.cancel.store(true, Ordering::SeqCst);
            self.screening.wake();
        }
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) fn try_recv(&mut self) -> Option<PacketOutcome> {
        let outcome = self.active.as_ref()?.outcome.try_recv().ok()?;
        self.active = None;
        Some(outcome)
    }
}

impl Drop for PacketRunner {
    fn drop(&mut self) {
        self.cancel_all();
        self.wake.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
