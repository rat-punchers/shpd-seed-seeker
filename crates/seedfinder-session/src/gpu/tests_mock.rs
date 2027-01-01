//! Mock GPU backend driver and test harness helpers for `gpu::tests`.

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_gpu::GpuAdapterClass;
use shpd_seedfinder_gpu::device_name::clean_device_name;

use super::driver::{DeviceIdentity, GpuBackendDriver, LiveGpuHandle};
use super::manager::test_hooks;
use super::manager_state::DriverFactory;
use super::worker::WorkerErr;
use super::{GpuStatus, self_check};
use crate::NativeSession;

pub(super) static GPU_TEST_LOCK: Mutex<()> = Mutex::new(());

pub(super) struct GpuTestGuard {
    _lock: MutexGuard<'static, ()>,
}

impl GpuTestGuard {
    pub(super) fn acquire(
        driver: Option<DriverFactory>,
        setup_timeout: Duration,
        batch_timeout: Duration,
        version: Option<String>,
    ) -> Self {
        let lock = GPU_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        test_hooks::reset_all(driver, setup_timeout, batch_timeout, version);
        Self { _lock: lock }
    }
}

impl Drop for GpuTestGuard {
    fn drop(&mut self) {
        test_hooks::reset_all(None, Duration::from_secs(30), Duration::from_secs(5), None);
    }
}

#[derive(Clone, Debug)]
pub(super) enum MockFault {
    None,
    InitError(WorkerErr),
    PanicOnWarmup,
    CorruptSelfCheck,
    DeviceLostOnRealBatch { fail_for_init_attempts: usize },
    BlockRealBatch(Arc<(Mutex<bool>, Condvar)>),
}

pub(super) struct MockStats {
    pub(super) init_calls: AtomicUsize,
    pub(super) warmup_calls: AtomicUsize,
    pub(super) real_batches: AtomicUsize,
    pub(super) entered_real_batch: (Mutex<bool>, Condvar),
}

impl MockStats {
    pub(super) fn wait_for_real_batch(&self, what: &str) {
        let (lock, cv) = &self.entered_real_batch;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut entered = lock.lock().unwrap();
        while !*entered {
            assert!(Instant::now() < deadline, "{what}");
            let (next, _) = cv.wait_timeout(entered, Duration::from_millis(20)).unwrap();
            entered = next;
        }
    }
}

pub(super) struct MockDriver {
    fault: MockFault,
    adapter_class: GpuAdapterClass,
    stats: Arc<MockStats>,
}

struct MockLive {
    fault: MockFault,
    adapter_class: GpuAdapterClass,
    stats: Arc<MockStats>,
    init_attempt: usize,
}

impl MockDriver {
    pub(super) fn factory(fault: MockFault) -> (Arc<MockStats>, DriverFactory) {
        Self::factory_with_class(fault, GpuAdapterClass::Discrete)
    }

    pub(super) fn factory_with_class(
        fault: MockFault,
        adapter_class: GpuAdapterClass,
    ) -> (Arc<MockStats>, DriverFactory) {
        let stats = Arc::new(MockStats {
            init_calls: AtomicUsize::new(0),
            warmup_calls: AtomicUsize::new(0),
            real_batches: AtomicUsize::new(0),
            entered_real_batch: (Mutex::new(false), Condvar::new()),
        });
        let s = Arc::clone(&stats);
        let factory = Arc::new(move || -> Box<dyn GpuBackendDriver> {
            Box::new(Self {
                fault: fault.clone(),
                adapter_class,
                stats: Arc::clone(&s),
            })
        });
        (stats, factory)
    }
}

impl GpuBackendDriver for MockDriver {
    fn init(&self) -> Result<Box<dyn LiveGpuHandle>, WorkerErr> {
        let attempt = self.stats.init_calls.fetch_add(1, Ordering::AcqRel) + 1;
        if let MockFault::InitError(err) = &self.fault {
            return Err(err.clone());
        }
        Ok(Box::new(MockLive {
            fault: self.fault.clone(),
            adapter_class: self.adapter_class,
            stats: Arc::clone(&self.stats),
            init_attempt: attempt,
        }))
    }
}

impl LiveGpuHandle for MockLive {
    fn identity(&self) -> DeviceIdentity {
        DeviceIdentity {
            device_name: clean_device_name("Mock (TM) GPU (Driver 1.0)"),
            backend: Some("metal"),
            max_chunk_seeds: 16_384,
            adapter_class: self.adapter_class,
        }
    }

    fn warmup(&mut self, _query: &FlatPreflightQuery) -> Result<(), WorkerErr> {
        self.stats.warmup_calls.fetch_add(1, Ordering::AcqRel);
        assert!(
            !matches!(self.fault, MockFault::PanicOnWarmup),
            "injected warmup panic"
        );
        Ok(())
    }

    fn screen_batch(
        &mut self,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<Vec<u32>, WorkerErr> {
        if header.start_seed.to_u64() == self_check::SELF_CHECK_BASE_SEED {
            if matches!(self.fault, MockFault::CorruptSelfCheck) {
                return Ok(vec![0]);
            }
            let mut out = Vec::new();
            let _ = header.eval_preflight_cpu(query, &mut out);
            return Ok(out);
        }
        self.stats.real_batches.fetch_add(1, Ordering::AcqRel);
        {
            let (lock, cv) = &self.stats.entered_real_batch;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }
        match &self.fault {
            MockFault::DeviceLostOnRealBatch {
                fail_for_init_attempts,
            } if self.init_attempt <= *fail_for_init_attempts => {
                return Err(WorkerErr::DeviceLost);
            }
            MockFault::BlockRealBatch(release) => {
                let (lock, cv) = &**release;
                let mut released = lock.lock().unwrap();
                while !*released {
                    let (next, _) = cv
                        .wait_timeout(released, Duration::from_millis(50))
                        .unwrap();
                    released = next;
                }
            }
            _ => {}
        }
        let mut out = Vec::new();
        let _ = header.eval_preflight_cpu(query, &mut out);
        Ok(out)
    }
}

pub(super) fn run_session_workers(
    query_json: &str,
    start: u64,
    len: u64,
    workers: usize,
) -> (Vec<u64>, [i64; 5], GpuStatus) {
    let q = json_query::decode(query_json).unwrap();
    let session =
        NativeSession::production_resumed(q, start, len, NonZeroUsize::new(workers)).unwrap();
    let mut seeds = Vec::new();
    loop {
        seeds.extend(
            session
                .drain_worlds(256)
                .into_iter()
                .map(|w| w.seed.value()),
        );
        let status = session.status();
        if status[0] != crate::STATE_RUNNING {
            seeds.extend(
                session
                    .drain_worlds(256)
                    .into_iter()
                    .map(|w| w.seed.value()),
            );
            seeds.sort_unstable();
            return (seeds, status, session.gpu_status());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn run_session(
    query_json: &str,
    start: u64,
    len: u64,
) -> (Vec<u64>, [i64; 5], GpuStatus) {
    run_session_workers(query_json, start, len, 2)
}

pub(super) fn temp_state_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shpd-gpu-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[path = "tests_routing.rs"]
mod routing_tests;
