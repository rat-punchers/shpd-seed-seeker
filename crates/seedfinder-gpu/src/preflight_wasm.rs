//! Browser WebGPU (`wasm32`) 2-slot asynchronous Stage-A preflight scratch pool
//! and error-scoped pipeline warmup helpers.

#[path = "preflight_wasm_readback.rs"]
mod readback;

use std::cell::RefCell;
use std::collections::VecDeque;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};

use crate::device_wasm::{SETUP_TIMEOUT_MS, WebGpuContext, WebGpuError, WebGpuErrorScopes};
use crate::wasm_async::{OneshotSender, oneshot};

use super::GpuPreflightPipeline;
use super::buffers::PreflightScratch;

use self::readback::{map_gpu_error, run_chunk_on_scratch};

const POOL_SLOTS: usize = 2;

struct PoolState {
    free: Vec<Option<PreflightScratch>>,
    waiters: VecDeque<OneshotSender<Result<Option<PreflightScratch>, WebGpuError>>>,
    poisoned: Option<WebGpuError>,
}

/// 2-slot asynchronous scratch pool enabling up to two concurrent WebGPU
/// preflight batches in flight without `&mut self` aliasing or buffer conflict.
pub struct WasmPreflightPool {
    state: RefCell<PoolState>,
}

impl Default for WasmPreflightPool {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmPreflightPool {
    /// Creates a 2-slot pool; GPU scratch buffers allocate lazily on first use.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: RefCell::new(PoolState {
                free: vec![None, None],
                waiters: VecDeque::new(),
                poisoned: None,
            }),
        }
    }

    /// Marks the pool permanently failed and wakes all queued callers.
    pub fn poison(&self, err: &WebGpuError) {
        let waiters = {
            let mut st = self.state.borrow_mut();
            if st.poisoned.is_none() {
                st.poisoned = Some(err.clone());
            }
            st.free.clear();
            core::mem::take(&mut st.waiters)
        };
        for tx in waiters {
            tx.send(Err(err.clone()));
        }
    }

    async fn acquire(&self) -> Result<Option<PreflightScratch>, WebGpuError> {
        let rx = {
            let mut st = self.state.borrow_mut();
            if let Some(err) = st.poisoned.as_ref() {
                return Err(err.clone());
            }
            if let Some(slot) = st.free.pop() {
                return Ok(slot);
            }
            let (tx, rx) = oneshot();
            st.waiters.push_back(tx);
            rx
        };
        rx.await
    }

    fn release(&self, slot: Option<PreflightScratch>) {
        let next = {
            let mut st = self.state.borrow_mut();
            if st.poisoned.is_some() {
                return;
            }
            if let Some(tx) = st.waiters.pop_front() {
                Some((tx, slot))
            } else {
                if st.free.len() < POOL_SLOTS {
                    st.free.push(slot);
                }
                None
            }
        };
        if let Some((tx, slot)) = next {
            tx.send(Ok(slot));
        }
    }

    /// Runs Stage-A survivor-only screening asynchronously over `header` on
    /// browser WebGPU, bounded by `timeout_ms` per chunk.
    ///
    /// # Errors
    /// Returns [`WebGpuError`] on device loss, timeout, or GPU readback error.
    pub async fn run_survivors(
        &self,
        web: &WebGpuContext,
        pipeline: &GpuPreflightPipeline,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
        timeout_ms: i32,
    ) -> Result<Vec<u32>, WebGpuError> {
        if header.count == 0 || (query.flags & FlatPreflightQuery::FLAG_UNSATISFIABLE) != 0 {
            return Ok(Vec::new());
        }
        web.health.check()?;
        let max_chunk = GpuPreflightPipeline::max_chunk_seeds(&web.ctx);
        if header.count <= max_chunk {
            return self
                .run_single_chunk(web, pipeline, header, query, timeout_ms)
                .await;
        }
        let mut out = Vec::new();
        let base_seed = header.start_seed.to_u64();
        let mut offset = 0_u32;
        while offset < header.count {
            let chunk_len = (header.count - offset).min(max_chunk);
            let mut sub = *header;
            sub.start_seed = U64LoHi::from_u64(base_seed.wrapping_add(u64::from(offset)));
            sub.count = chunk_len;
            let part = self
                .run_single_chunk(web, pipeline, &sub, query, timeout_ms)
                .await?;
            out.extend(part.into_iter().map(|i| i + offset));
            offset += chunk_len;
        }
        Ok(out)
    }

    async fn run_single_chunk(
        &self,
        web: &WebGpuContext,
        pipeline: &GpuPreflightPipeline,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
        timeout_ms: i32,
    ) -> Result<Vec<u32>, WebGpuError> {
        let mut slot = self.acquire().await?;
        let count = header.count;
        if slot.as_ref().is_none_or(|s| s.capacity < count) {
            slot = Some(PreflightScratch::new(
                &web.ctx.device,
                &pipeline.layouts,
                count,
            ));
        }
        let Some(mut scratch) = slot else {
            return Err(WebGpuError::DeviceLost("missing scratch slot".into()));
        };

        let result =
            run_chunk_on_scratch(web, pipeline, &mut scratch, header, query, timeout_ms).await;
        match result {
            Ok(mut survivors) => {
                self.release(Some(scratch));
                survivors.sort_unstable();
                Ok(survivors)
            }
            Err(err) => {
                // On timeout or device loss, discard the scratch buffers (staging
                // may still have a pending map) and poison the pool.
                drop(scratch);
                self.poison(&err);
                Err(err)
            }
        }
    }
}

/// Creates [`GpuPreflightPipeline`] while checking WebGPU error scopes so
/// shader compilation errors surface immediately as [`WebGpuError::InitFailed`].
///
/// # Errors
/// Returns [`WebGpuError`] if shader setup fails, loses device, or times out.
pub async fn create_preflight_pipeline_checked(
    web: &WebGpuContext,
) -> Result<GpuPreflightPipeline, WebGpuError> {
    web.health.check()?;
    let scopes = WebGpuErrorScopes::push(&web.ctx.device);
    let pipeline = GpuPreflightPipeline::new(&web.ctx, &web.ctx.luts)
        .map_err(|err| map_gpu_error(&web.health, &err))?;
    scopes
        .finish(&web.health, SETUP_TIMEOUT_MS, "Pass 1A pipeline compile")
        .await?;
    Ok(pipeline)
}

/// Warms up optional Stage-A pipelines for `query` under WebGPU error scopes.
///
/// # Errors
/// Returns [`WebGpuError`] if lazy shader compilation fails or times out.
pub async fn warmup_for_query_checked(
    web: &WebGpuContext,
    pipeline: &GpuPreflightPipeline,
    query: &FlatPreflightQuery,
) -> Result<(), WebGpuError> {
    web.health.check()?;
    let scopes = WebGpuErrorScopes::push(&web.ctx.device);
    pipeline
        .warmup_for_query(&web.ctx, query)
        .map_err(|err| map_gpu_error(&web.health, &err))?;
    scopes
        .finish(&web.health, SETUP_TIMEOUT_MS, "Stage-A pipeline warmup")
        .await
}
