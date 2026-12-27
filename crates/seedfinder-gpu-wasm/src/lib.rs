//! Browser WebGPU Stage-A preflight screener (`GpuScreen`).
//!
//! Loaded lazily by the web app only when `navigator.gpu` is present and the user
//! has GPU acceleration enabled.

pub mod protocol;
pub mod self_check;

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};

    use js_sys::Uint32Array;
    use shpd_seedfinder_gpu::GpuPreflightPipeline;
    use shpd_seedfinder_gpu::device_name::resolve_webgpu_device_name;
    use shpd_seedfinder_gpu::device_wasm::{
        BATCH_TIMEOUT_MS, WebGpuContext, WebGpuError, create_webgpu_context,
    };
    use shpd_seedfinder_gpu::preflight::{
        WasmPreflightPool, create_preflight_pipeline_checked, warmup_for_query_checked,
    };
    use wasm_bindgen::prelude::*;

    use crate::protocol::{
        PROBE_WINDOW_SEEDS, PreparedQuery, clamp_screen_count, compile_web_query, info_json,
        passes_gain_gate, prepare_json, validate_start_seed,
    };
    use crate::self_check::{PipelineCheck, cases_for, eval_case_cpu, required_checks};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum CachedDecision {
        Active,
        LowGain,
    }

    struct ScreenState {
        failed_reason: Option<&'static str>,
        active_query: Option<PreparedQuery>,
        checked: HashSet<PipelineCheck>,
        decisions: HashMap<PreparedQuery, CachedDecision>,
    }

    /// Browser WebGPU Stage-A preflight screener owned by `gpu.worker.ts`.
    #[wasm_bindgen]
    pub struct GpuScreen {
        web: WebGpuContext,
        pipeline: GpuPreflightPipeline,
        pool: WasmPreflightPool,
        device_name: Option<String>,
        state: RefCell<ScreenState>,
    }

    #[wasm_bindgen]
    impl GpuScreen {
        /// Probes browser WebGPU, creates the device and Pass 1A pipeline, and
        /// rejects with a reason string on failure (`noAdapter`,
        /// `softwareOnly`, `initFailed`, `deviceLost`, `timedOut`).
        ///
        /// # Errors
        /// Rejects with a reason string.
        pub async fn create() -> Result<GpuScreen, JsValue> {
            let web = create_webgpu_context()
                .await
                .map_err(|err| JsValue::from_str(err.reason()))?;
            let pipeline = create_preflight_pipeline_checked(&web)
                .await
                .map_err(|err| JsValue::from_str(err.reason()))?;
            let device_name = resolve_webgpu_device_name(&web.raw_description, &web.raw_vendor);
            Ok(Self {
                web,
                pipeline,
                pool: WasmPreflightPool::new(),
                device_name,
                state: RefCell::new(ScreenState {
                    failed_reason: None,
                    active_query: None,
                    checked: HashSet::new(),
                    decisions: HashMap::new(),
                }),
            })
        }

        /// Returns the `gpu_info` JSON string.
        #[must_use]
        pub fn info(&self) -> String {
            let failed = self.state.borrow().failed_reason;
            info_json(failed, self.device_name.as_deref())
        }

        /// Compiles `query_json`, runs any pending per-pipeline self-checks,
        /// probes selectivity on one window, and returns
        /// `{"state":"active"|"idle"|"failed","reason":string|null}`.
        ///
        /// # Errors
        /// Rejects if `query_json` is malformed or invalid.
        pub async fn prepare(&self, query_json: &str) -> Result<String, JsValue> {
            if let Some(reason) = self.current_failure() {
                return Ok(prepare_json("failed", Some(reason)));
            }
            let compiled = compile_web_query(query_json).map_err(|err| JsValue::from_str(&err))?;
            let Some(prepared) = compiled else {
                self.state.borrow_mut().active_query = None;
                return Ok(prepare_json("idle", Some("noFilters")));
            };

            // Bound first: as the `if let` scrutinee, the borrow would last through
            // the block, where `apply_cached_decision` borrows mutably and panics.
            let cached = self.state.borrow().decisions.get(&prepared).copied();
            if let Some(decision) = cached {
                return Ok(self.apply_cached_decision(decision, &prepared));
            }
            self.state.borrow_mut().active_query = None;

            if let Err(err) =
                warmup_for_query_checked(&self.web, &self.pipeline, &prepared.compiled).await
            {
                return Ok(self.record_gpu_error(&err));
            }

            if let Some(out) = self.run_missing_self_checks(&prepared).await {
                return Ok(out);
            }

            let probe_hdr = prepared.batch_header(0, PROBE_WINDOW_SEEDS);
            let probe = match self
                .pool
                .run_survivors(
                    &self.web,
                    &self.pipeline,
                    &probe_hdr,
                    &prepared.compiled,
                    BATCH_TIMEOUT_MS,
                )
                .await
            {
                Ok(survivors) => survivors,
                Err(err) => return Ok(self.record_gpu_error(&err)),
            };

            let decision = if passes_gain_gate(probe.len(), PROBE_WINDOW_SEEDS) {
                CachedDecision::Active
            } else {
                CachedDecision::LowGain
            };
            self.state.borrow_mut().decisions.insert(prepared, decision);
            Ok(self.apply_cached_decision(decision, &prepared))
        }

        /// Screens `[start_seed, start_seed + count)` with the prepared query
        /// and returns ascending surviving relative offsets.
        ///
        /// # Errors
        /// Rejects with a reason string on GPU failure or an error
        /// message on invalid bounds.
        pub async fn screen(&self, start_seed: f64, count: u32) -> Result<Uint32Array, JsValue> {
            if let Some(reason) = self.current_failure() {
                return Err(JsValue::from_str(reason));
            }
            let start = validate_start_seed(start_seed).map_err(|err| JsValue::from_str(&err))?;
            let prepared = self
                .state
                .borrow()
                .active_query
                .ok_or_else(|| JsValue::from_str("noFilters"))?;
            let effective_count = clamp_screen_count(start, count);
            if effective_count == 0 {
                return Ok(Uint32Array::new_with_length(0));
            }
            let header = prepared.batch_header(start, effective_count);
            match self
                .pool
                .run_survivors(
                    &self.web,
                    &self.pipeline,
                    &header,
                    &prepared.compiled,
                    BATCH_TIMEOUT_MS,
                )
                .await
            {
                Ok(survivors) => Ok(Uint32Array::from(survivors.as_slice())),
                Err(err) => {
                    let reason = err.reason();
                    self.record_failure(reason, Some(err));
                    Err(JsValue::from_str(reason))
                }
            }
        }
    }

    impl GpuScreen {
        fn current_failure(&self) -> Option<&'static str> {
            if let Some(reason) = self.state.borrow().failed_reason {
                return Some(reason);
            }
            if let Err(err) = self.web.health.check() {
                let reason = err.reason();
                self.record_failure(reason, Some(err));
                return Some(reason);
            }
            None
        }

        fn record_failure(&self, reason: &'static str, err: Option<WebGpuError>) {
            {
                let mut st = self.state.borrow_mut();
                if st.failed_reason.is_none() {
                    st.failed_reason = Some(reason);
                }
                st.active_query = None;
            }
            let poison_err =
                err.unwrap_or_else(|| WebGpuError::DeviceLost(format!("GPU failed: {reason}")));
            self.pool.poison(&poison_err);
        }

        fn record_gpu_error(&self, err: &WebGpuError) -> String {
            let reason = err.reason();
            self.record_failure(reason, Some(err.clone()));
            prepare_json("failed", Some(reason))
        }

        fn apply_cached_decision(
            &self,
            decision: CachedDecision,
            prepared: &PreparedQuery,
        ) -> String {
            match decision {
                CachedDecision::Active => {
                    self.state.borrow_mut().active_query = Some(*prepared);
                    prepare_json("active", None)
                }
                CachedDecision::LowGain => {
                    self.state.borrow_mut().active_query = None;
                    prepare_json("idle", Some("lowGain"))
                }
            }
        }

        async fn run_missing_self_checks(&self, prepared: &PreparedQuery) -> Option<String> {
            let checks = required_checks(&prepared.compiled);
            for check in checks {
                if self.state.borrow().checked.contains(&check) {
                    continue;
                }
                for case in cases_for(check) {
                    let gpu = match self
                        .pool
                        .run_survivors(
                            &self.web,
                            &self.pipeline,
                            &case.header,
                            &case.query,
                            BATCH_TIMEOUT_MS,
                        )
                        .await
                    {
                        Ok(survivors) => survivors,
                        Err(err) => return Some(self.record_gpu_error(&err)),
                    };
                    let cpu = eval_case_cpu(&case);
                    if gpu != cpu {
                        self.record_failure("checkFailed", None);
                        return Some(prepare_json("failed", Some("checkFailed")));
                    }
                }
                self.state.borrow_mut().checked.insert(check);
            }
            None
        }
    }

    impl Drop for GpuScreen {
        fn drop(&mut self) {
            self.web.health.mark_destroying();
            self.web.ctx.device.destroy();
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_api::GpuScreen;
