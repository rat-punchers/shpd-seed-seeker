use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use shpd_seedfinder_core::auto_trinkets::SeedRecipe;
use shpd_seedfinder_core::catalog::item;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::results_export;
use shpd_seedfinder_core::seed::TOTAL_SEEDS;
use shpd_seedfinder_session::{
    MAX_RESULTS, NativeSession, STATE_CANCELLED, STATE_COMPLETED, STATE_RUNNING, gpu,
};

use super::engine;
use super::job_request::{StartRequest, StatusRequest};

pub(super) struct Job {
    session_id: u64,
    pub query: SearchQuery,
    session: Option<NativeSession>,
    results: Vec<SeedRecipe>,
    seen: HashSet<u64>,
    workers: usize,
    probability: Option<f64>,
    base_tested: u64,
    session_tested: u64,
    base_elapsed_ms: u64,
    elapsed_ms: u64,
    started: Instant,
    samples: VecDeque<(Instant, u64)>,
    rate: u64,
    state: &'static str,
    capped: bool,
    error: Option<String>,
    resume_hint: [i64; 2],
}

impl Job {
    pub(super) fn start(session_id: u64, req: StartRequest) -> Result<Self, String> {
        let seen: HashSet<u64> = req.retained.iter().map(|r| r.seed.value()).collect();
        let immediate = req.retained.len() >= MAX_RESULTS || matches!(req.resume, Some((_, 0)));
        let (session, state, resume_hint) = if immediate {
            let hint = req.resume.map_or([0, 0], |(from, len)| {
                [
                    i64::try_from(from).unwrap_or(i64::MAX),
                    i64::try_from(len).unwrap_or(i64::MAX),
                ]
            });
            (None, "Complete", hint)
        } else {
            let session = match req.resume {
                Some((from, len)) => NativeSession::production_resumed(
                    req.query.clone(),
                    from,
                    len,
                    Some(req.workers),
                ),
                None => NativeSession::production(req.query.clone(), Some(req.workers)),
            }
            .map_err(|e| format!("Could not start search: {e:?}"))?;
            let hint = session.resume_hint();
            (Some(session), "Searching", hint)
        };
        let started = Instant::now();
        let mut samples = VecDeque::with_capacity(32);
        samples.push_back((started, 0));
        Ok(Self {
            session_id,
            query: req.query,
            session,
            results: req.retained,
            seen,
            workers: req.workers.get(),
            probability: req.probability,
            base_tested: req.base_tested,
            session_tested: 0,
            base_elapsed_ms: req.base_elapsed_ms,
            elapsed_ms: req.base_elapsed_ms,
            started,
            samples,
            rate: 0,
            state,
            capped: false,
            error: None,
            resume_hint,
        })
    }

    pub fn running(&self) -> bool {
        matches!(self.state, "Searching" | "Stopping")
    }

    pub fn stop(&mut self) {
        if self.running() {
            self.state = "Stopping";
            if let Some(session) = &self.session {
                session.cancel();
            }
        }
    }

    pub fn refresh(&mut self) {
        if !self.running() {
            self.rate = 0;
            return;
        }
        let Some(session) = &self.session else {
            self.state = "Complete";
            self.rate = 0;
            return;
        };
        let [state, tested, ..] = session.status();
        self.session_tested = u64::try_from(tested).unwrap_or_default();
        let now = Instant::now();
        let run_ms =
            u64::try_from(now.duration_since(self.started).as_millis()).unwrap_or(u64::MAX);
        self.elapsed_ms = self.base_elapsed_ms.saturating_add(run_ms);
        if let Some(rate) = sample_rate(&mut self.samples, self.session_tested, now) {
            self.rate = rate;
        }
        if let Ok(batch) = session.drain_recipes(MAX_RESULTS) {
            for recipe in batch {
                if self.results.len() >= MAX_RESULTS {
                    break;
                }
                if self.seen.insert(recipe.seed.value()) {
                    self.results.push(recipe);
                }
            }
            if self.results.len() >= MAX_RESULTS && state == STATE_RUNNING {
                self.capped = true;
                session.cancel();
            }
        } else {
            session.cancel();
            self.error = session
                .take_failure_diagnostic()
                .or_else(|| Some("Search result verification failed.".to_owned()));
            self.resume_hint = session.resume_hint();
            self.state = "Failed";
            self.rate = 0;
            return;
        }
        self.resume_hint = session.resume_hint();
        self.state = match state {
            STATE_RUNNING => self.state,
            STATE_COMPLETED => "Complete",
            STATE_CANCELLED if self.capped => "Complete",
            STATE_CANCELLED => "Stopped",
            _ => {
                if self.error.is_none() {
                    self.error = session.take_failure_diagnostic();
                }
                "Failed"
            }
        };
        if !self.running() {
            self.rate = 0;
        }
    }

    pub fn export(&self) -> String {
        results_export::encode_recipes(&self.query, &self.results, env!("CARGO_PKG_VERSION"))
    }

    pub fn summary(&self, run: &str) -> Value {
        let first = self
            .query
            .requirements
            .first()
            .and_then(|r| r.item)
            .map(item);
        let target = first.map_or("Dungeon search", |i| i.display_name);
        let query = json_query::encode(&self.query);
        let challenges = query
            .get("challenges")
            .cloned()
            .unwrap_or_else(|| json!([]));
        let seeds: Vec<_> = self
            .results
            .iter()
            .rev()
            .take(3)
            .map(|recipe| {
                let mut seed = json!({"code": recipe.seed.to_string()});
                if let Some(id) = recipe.trinket {
                    seed["trinket"] = json!(item(id).stable_id);
                }
                seed
            })
            .collect();
        let tested = self.base_tested.saturating_add(self.session_tested);
        let mut summary = json!({
            "run": run, "target": target, "depth": self.query.max_depth,
            "challenges": challenges, "tested": tested, "matches": self.results.len(),
            "seeds": seeds, "rate": if self.running() { self.rate } else { 0 },
            "phase": if self.running() { "searching" } else if self.state == "Complete" { "completed" } else { "paused" },
        });
        if let Some(i) = first {
            summary["item"] = json!(i.stable_id);
        }
        summary
    }

    pub(super) fn snapshot(&self, req: &StatusRequest, gpu_info: Option<&gpu::GpuInfo>) -> Value {
        let gpu = self
            .session
            .as_ref()
            .map_or_else(gpu::GpuStatus::default, NativeSession::gpu_status);
        let (incremental, slice) = match (req.session_id, req.after) {
            (Some(id), Some(after)) if id == self.session_id && after <= self.results.len() => {
                (true, &self.results[after..])
            }
            _ => (false, self.results.as_slice()),
        };
        let mut out = json!({
            "sessionId": self.session_id, "state": self.state, "running": self.running(),
            "workers": self.workers, "elapsed": self.elapsed_ms / 1000,
            "elapsedMs": self.elapsed_ms,
            "tested": self.base_tested.saturating_add(self.session_tested),
            "total": TOTAL_SEEDS, "rate": if self.running() { self.rate } else { 0 },
            "probability": self.probability, "resumeHint": self.resume_hint,
            "error": self.error, "query": json_query::encode(&self.query),
            "gpu": format!("{:?}", gpu.state), "reason": gpu.reason.as_json_str(),
            "screened": gpu.screened,
            "gpuDetail": {
                "state": gpu_state_str(gpu.state), "reason": gpu.reason.as_json_str(),
                "screened": gpu.screened, "passed": gpu.passed,
                "deviceName": gpu_info.and_then(|g| g.device_name.as_deref()),
                "backend": gpu_info.and_then(|g| g.backend),
            },
            "resultCount": self.results.len(), "incremental": incremental,
            "results": slice.iter().copied().map(engine::recipe_json).collect::<Vec<_>>(),
        });
        if !incremental {
            let matches: Vec<_> = self
                .results
                .iter()
                .map(|r| {
                    (
                        r.seed.to_string(),
                        r.trinket.map(|id| item(id).display_name),
                    )
                })
                .collect();
            out["matches"] = json!(matches);
        }
        out
    }
}

const fn gpu_state_str(state: gpu::GpuState) -> &'static str {
    match state {
        gpu::GpuState::Off => "off",
        gpu::GpuState::Starting => "starting",
        gpu::GpuState::Active => "active",
        gpu::GpuState::Idle => "idle",
        gpu::GpuState::Failed => "failed",
        gpu::GpuState::Unavailable => "unavailable",
    }
}

fn sample_rate(samples: &mut VecDeque<(Instant, u64)>, tested: u64, now: Instant) -> Option<u64> {
    if samples
        .back()
        .is_none_or(|(t, _)| now.duration_since(*t) >= Duration::from_millis(100))
    {
        samples.push_back((now, tested));
    }
    while samples.len() > 2 && now.duration_since(samples[1].0) > Duration::from_secs(2) {
        samples.pop_front();
    }
    let &(t0, tested0) = samples.front()?;
    let dt = now.duration_since(t0).as_secs_f64();
    if dt < 0.05 {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    Some(((tested.saturating_sub(tested0)) as f64 / dt).round() as u64)
}
