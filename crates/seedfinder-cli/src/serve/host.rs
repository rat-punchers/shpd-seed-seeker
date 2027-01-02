//! Host state, GPU controls, and `/api/{action}` request dispatch.

use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use axum::http::{HeaderMap, header};
use serde_json::{Value, json};
use shpd_seedfinder_core::catalog::ITEMS;
use shpd_seedfinder_session::gpu;

use super::{assets, community, engine, job, job_request, relay};

pub(super) struct Host {
    authorization: String,
    workers: NonZeroUsize,
    gpu_locked_off: bool,
    gpu_mode: Mutex<gpu::GpuMode>,
    gpu_probed: AtomicBool,
    next_session_id: AtomicU64,
    job: Mutex<Option<job::Job>>,
    role: Mutex<community::Role>,
    assets: assets::Assets,
}

impl Host {
    pub(super) fn new(
        authorization: String,
        workers: NonZeroUsize,
        initial_gpu: gpu::GpuMode,
        assets: assets::Assets,
    ) -> Self {
        Self {
            authorization,
            workers,
            gpu_locked_off: initial_gpu == gpu::GpuMode::Off,
            gpu_mode: Mutex::new(initial_gpu),
            gpu_probed: AtomicBool::new(false),
            next_session_id: AtomicU64::new(1),
            job: Mutex::new(None),
            role: Mutex::default(),
            assets,
        }
    }

    pub(super) const fn workers(&self) -> NonZeroUsize {
        self.workers
    }

    pub(super) const fn assets(&self) -> &assets::Assets {
        &self.assets
    }

    pub(super) fn authorized(&self, headers: &HeaderMap) -> bool {
        headers
            .get(header::AUTHORIZATION)
            .is_some_and(|h| h == &self.authorization)
    }

    pub(super) fn tick(&self) {
        if let Ok(mut slot) = self.job.lock() {
            let running = slot.as_ref().is_some_and(job::Job::running);
            if let Some(job) = slot.as_mut() {
                job.refresh();
            }
            if let Ok(mut role) = self.role.lock() {
                role.tick(
                    slot.as_ref(),
                    running && !slot.as_ref().is_some_and(job::Job::running),
                );
            }
        }
    }

    fn current_gpu_mode(&self) -> gpu::GpuMode {
        self.gpu_mode
            .lock()
            .map_or(gpu::GpuMode::Off, |guard| *guard)
    }

    fn cached_gpu_info(&self) -> Value {
        if self.gpu_locked_off {
            return locked_off_gpu();
        }
        if self.gpu_probed.load(Ordering::Acquire) || !cfg!(feature = "gpu") {
            return gpu_info_value(&gpu::info());
        }
        json!({"state":"unknown","reason":null,"deviceName":null,"backend":null})
    }

    fn gpu_detail_info(&self) -> Option<gpu::GpuInfo> {
        (!self.gpu_locked_off && self.gpu_probed.load(Ordering::Acquire)).then(gpu::info)
    }

    pub(super) fn dispatch(&self, action: &str, input: &str) -> Result<Value, String> {
        if let Some(result) = engine::dispatch(action, input) {
            return result;
        }
        match action {
            "info" => return Ok(self.info_response()),
            "gpu-probe" => return Ok(self.gpu_probe()),
            "gpu-mode" => return self.set_gpu_mode(input),
            "gpu-retry" => return self.gpu_retry(),
            "discover" => return Ok(json!(shpd_seedfinder_cluster::discover())),
            "lobby" => return relay::lobby(parse_lobby_before(input)?),
            "pool-status" => return relay::pool_status(),
            _ => {}
        }
        let mut slot = self.job.lock().map_err(|_| "search unavailable")?;
        let mut role = self.role.lock().map_err(|_| "Community unavailable.")?;
        match action {
            "community" => return role.snapshot(),
            "configure" => return role.configure(input, self.workers.get()),
            "share" => {
                if let Some(job) = slot.as_mut() {
                    job.refresh();
                }
                return role.share(input, slot.as_ref());
            }
            "assist" | "host" | "control" | "public" | "invite" | "cloud-room" | "join"
            | "leave" | "volunteer" => {
                if let Some(job) = slot.as_mut() {
                    job.refresh();
                }
                if slot.as_ref().is_some_and(job::Job::running) {
                    return Err("A search is running. Stop it before you volunteer, help, host or disconnect.".into());
                }
                return role.change(action, input, self.workers.get());
            }
            "start-cluster" | "start" | "start-invite" | "start-public" => {
                if let Some(job) = slot.as_mut() {
                    job.refresh();
                }
                if slot.as_ref().is_some_and(job::Job::running) {
                    return Err("Stop the current search first.".into());
                }
                let req = job_request::StartRequest::parse(input, self.workers)?;
                let run = role.prepare(action)?;
                if !self.gpu_locked_off && self.current_gpu_mode() == gpu::GpuMode::Auto {
                    self.gpu_probed.store(true, Ordering::Release);
                }
                let session_id = self.next_session_id.fetch_add(1, Ordering::Relaxed);
                let job = job::Job::start(session_id, req)?;
                role.started(run);
                let snapshot = job.snapshot(
                    &job_request::StatusRequest::default(),
                    self.gpu_detail_info().as_ref(),
                );
                *slot = Some(job);
                return Ok(snapshot);
            }
            _ => {}
        }
        drop(role);
        self.dispatch_job(action, input, &mut slot)
    }

    fn dispatch_job(
        &self,
        action: &str,
        input: &str,
        slot: &mut Option<job::Job>,
    ) -> Result<Value, String> {
        match action {
            "scout" => {
                let seed = crate::scout::parse_seed(Some(input.trim()), false)?;
                let query = slot.as_ref().map(|job| job.query.clone());
                crate::scout::report(seed, query.as_ref()).map(Value::String)
            }
            "clear" => {
                if let Some(job) = slot.as_mut() {
                    job.refresh();
                    if job.running() {
                        return Err("Stop the search before clearing results.".into());
                    }
                }
                *slot = None;
                Ok(Value::Null)
            }
            "status" => {
                let req = job_request::StatusRequest::parse(input)?;
                let Some(job) = slot.as_mut() else {
                    return Ok(Value::Null);
                };
                job.refresh();
                Ok(job.snapshot(&req, self.gpu_detail_info().as_ref()))
            }
            "stop" => {
                let Some(job) = slot.as_mut() else {
                    return Ok(Value::Null);
                };
                job.refresh();
                job.stop();
                job.refresh();
                Ok(job.snapshot(
                    &job_request::StatusRequest::default(),
                    self.gpu_detail_info().as_ref(),
                ))
            }
            "export" => {
                let Some(job) = slot.as_mut() else {
                    return Ok(Value::Null);
                };
                job.refresh();
                Ok(Value::String(job.export()))
            }
            _ => Err("unknown action".into()),
        }
    }

    fn info_response(&self) -> Value {
        json!({
            "name": shpd_seedfinder_cluster::hub::default_host_name(),
            "workers": self.workers,
            "arch": std::env::consts::ARCH,
            "os": std::env::consts::OS,
            "game": crate::SHPD_VERSION,
            "gpuMode": gpu_mode_str(self.current_gpu_mode()),
            "gpuBuilt": cfg!(feature = "gpu"),
            "gpuLockedOff": self.gpu_locked_off,
            "gpu": self.cached_gpu_info(),
            "items": ITEMS.iter().map(|i| (i.stable_id, i.display_name)).collect::<Vec<_>>(),
        })
    }

    fn gpu_probe(&self) -> Value {
        if self.gpu_locked_off {
            return locked_off_gpu();
        }
        self.gpu_probed.store(true, Ordering::Release);
        gpu_info_value(&gpu::info())
    }

    fn set_gpu_mode(&self, input: &str) -> Result<Value, String> {
        let data: Value = serde_json::from_str(input).map_err(|_| "Invalid GPU mode request.")?;
        let mode = match data["mode"].as_str() {
            Some("auto") => gpu::GpuMode::Auto,
            Some("off") => gpu::GpuMode::Off,
            _ => return Err("Expected mode \"auto\" or \"off\".".into()),
        };
        if self.gpu_locked_off && mode == gpu::GpuMode::Auto {
            return Err("GPU acceleration is disabled on this host (--no-gpu).".into());
        }
        let _ = gpu::set_mode(mode);
        if let Ok(mut guard) = self.gpu_mode.lock() {
            *guard = mode;
        }
        Ok(json!({ "mode": gpu_mode_str(mode), "gpu": self.cached_gpu_info() }))
    }

    fn gpu_retry(&self) -> Result<Value, String> {
        if self.gpu_locked_off {
            return Err("GPU acceleration is disabled on this host (--no-gpu).".into());
        }
        gpu::retry();
        self.gpu_probed.store(true, Ordering::Release);
        Ok(gpu_info_value(&gpu::info()))
    }
}

const fn gpu_mode_str(mode: gpu::GpuMode) -> &'static str {
    match mode {
        gpu::GpuMode::Auto => "auto",
        gpu::GpuMode::Off => "off",
    }
}

fn gpu_info_value(info: &gpu::GpuInfo) -> Value {
    serde_json::from_str(&info.to_json()).unwrap_or_else(
        |_| json!({"state":"unknown","reason":null,"deviceName":null,"backend":null}),
    )
}

fn locked_off_gpu() -> Value {
    json!({"state":"unavailable","reason":null,"deviceName":null,"backend":null,"lockedOff":true})
}

fn parse_lobby_before(input: &str) -> Result<Option<u64>, String> {
    if input.trim().is_empty() {
        return Ok(None);
    }
    let data: Value = serde_json::from_str(input).map_err(|_| "Invalid lobby request.")?;
    match data.get("before") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| "Invalid before cursor.".into()),
    }
}
