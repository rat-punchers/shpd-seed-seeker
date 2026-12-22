//! Stage-A full GPU search preflight pipeline (Pass 1A fast filters + Pass 1B
//! room-deck/quest scheduling + Pass 2 Vault-24 Superset + Pass 3 `FlatRunState`
//! packing).

#[path = "preflight_buffers.rs"]
mod buffers;
#[path = "preflight_dispatch.rs"]
mod dispatch;
#[path = "preflight_plan.rs"]
mod plan;
#[path = "preflight_readback.rs"]
mod readback;
#[path = "preflight_shaders.rs"]
mod shaders;
#[path = "preflight_stream.rs"]
mod stream;
#[cfg(target_arch = "wasm32")]
#[path = "preflight_wasm.rs"]
mod wasm;

use std::sync::{Mutex, OnceLock};

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

use crate::buffers::GpuLutBuffers;
use crate::device::{GpuContext, GpuError};
use crate::shader::{WgslBundle, validate_wgsl_checked};

use self::buffers::PreflightScratch;
use self::plan::{DispatchPlan, Pass1Mode, PreflightLayouts};
pub use self::plan::{
    PIPE_FAST, PIPE_QUESTS_COMPACT, PIPE_QUESTS_DIRECT, PIPE_VAULT, required_pipeline_mask,
};
pub use self::shaders::{
    PREFLIGHT_COMMON_WGSL, PREFLIGHT_FAST_WGSL, PREFLIGHT_INDIRECT_WGSL, PREFLIGHT_PACK_WGSL,
    PREFLIGHT_QUESTS_WGSL, PREFLIGHT_ROOMS_WGSL, RUN_INIT_PREFLIGHT_WGSL,
    VAULT_PREFLIGHT_LOOT_WGSL, VAULT_PREFLIGHT_WGSL, preflight_fast_bundle,
    preflight_indirect_bundle, preflight_pack_bundle, preflight_quests_bundle,
    run_init_preflight_bundle, vault_preflight_bundle,
};
pub use self::stream::{GpuPreflightStream, PendingPreflightBatch};
#[cfg(target_arch = "wasm32")]
pub use self::wasm::{
    WasmPreflightPool, create_preflight_pipeline_checked, warmup_for_query_checked,
};

pub(super) const WORKGROUP_SIZE: u32 = 64;
/// Maximum batch size allowed to fuse Pass 3 (`pack_run_states`) into the same
/// GPU submission (`4,096 × 1,312 B ≈ 5.1 MiB` per buffer). Larger batches use
/// deferred readback sized to the actual survivor count so mobile drivers
/// (e.g. Adreno KGSL) never allocate multi-dozen-MiB worst-case buffers or trip
/// hangcheck timers.
pub(super) const INLINE_PACK_MAX_SEEDS: u32 = 4_096;
pub(super) const PACKED_INDEX_MASK: u32 = 0x3FFF_FFFF;

type LazyPipeline = OnceLock<Result<wgpu::ComputePipeline, String>>;

/// Sorted surviving seed offsets (relative to `header.start_seed`) and their
/// matching depth-0 [`FlatRunState`] records (when requested).
#[derive(Clone, Debug, Default)]
pub struct GpuPreflightResult {
    pub survivors: Vec<u32>,
    pub run_states: Vec<FlatRunState>,
}

/// Compiled Stage-A GPU compute pipelines and reusable scratch buffers.
///
/// Pass 1A (`run_init_preflight_fast`) compiles eagerly in [`Self::new`]; Pass
/// 1B (`run_init_preflight_quests_direct` / `run_init_preflight_quests_compact`),
/// Pass 2 (`vault_preflight`), `prepare_indirect`, and Pass 3 (`pack_run_states`)
/// compile lazily on first use so queries only pay for the shaders they run.
pub struct GpuPreflightPipeline {
    pub(super) layouts: PreflightLayouts,
    pub(super) pass1_fast: wgpu::ComputePipeline,
    quests_direct: LazyPipeline,
    quests_compact: LazyPipeline,
    indirect: LazyPipeline,
    pass2: LazyPipeline,
    pack: LazyPipeline,
    pub(super) scratch: Mutex<Option<PreflightScratch>>,
}

fn get_or_compile<'a>(
    cell: &'a LazyPipeline,
    ctx: &GpuContext,
    label: &str,
    bundle: fn() -> WgslBundle,
    entry: &str,
    bgl: &wgpu::BindGroupLayout,
) -> Result<&'a wgpu::ComputePipeline, GpuError> {
    let res = cell.get_or_init(|| {
        let src = bundle().build();
        validate_wgsl_checked(&src)?;
        Ok(ctx.create_compute_pipeline(label, &src, entry, &[&ctx.luts.bind_group_layout, bgl]))
    });
    res.as_ref()
        .map_err(|err| GpuError::ShaderValidation(err.clone()))
}

impl GpuPreflightPipeline {
    /// Validates and compiles Pass 1A (`run_init_preflight_fast`); Pass 1B,
    /// Pass 2, indirect, and Pass 3 pipelines compile lazily on first use.
    ///
    /// # Errors
    /// Returns [`GpuError::ShaderValidation`] if the Pass 1A WGSL bundle fails
    /// strict baseline WGSL 1.0 (`Capabilities::empty()`) validation via `naga`.
    pub fn new(ctx: &GpuContext, luts: &GpuLutBuffers) -> Result<Self, GpuError> {
        let p1_src = preflight_fast_bundle().build();
        validate_wgsl_checked(&p1_src).map_err(GpuError::ShaderValidation)?;
        let layouts = PreflightLayouts::new(&ctx.device);
        let pass1_fast = ctx.create_compute_pipeline(
            "shpd-stage-a-fast",
            &p1_src,
            "run_init_preflight_fast",
            &[&luts.bind_group_layout, &layouts.pass1],
        );
        Ok(Self {
            layouts,
            pass1_fast,
            quests_direct: OnceLock::new(),
            quests_compact: OnceLock::new(),
            indirect: OnceLock::new(),
            pass2: OnceLock::new(),
            pack: OnceLock::new(),
            scratch: Mutex::new(None),
        })
    }

    /// Pre-compiles only the optional Stage-A shaders required by `query`
    /// (never compiling `pack_run_states`, and compiling only the exact Pass 1B
    /// variant and Pass 2 pipeline that `query` will dispatch).
    ///
    /// # Errors
    /// Returns [`GpuError::ShaderValidation`] if a lazily compiled bundle fails.
    pub fn warmup_for_query(
        &self,
        ctx: &GpuContext,
        query: &FlatPreflightQuery,
    ) -> Result<(), GpuError> {
        if (query.flags & FlatPreflightQuery::FLAG_UNSATISFIABLE) != 0 {
            return Ok(());
        }
        ctx.check_device_fault()?;
        let plan = DispatchPlan::for_query(query);
        match plan.pass1 {
            Pass1Mode::FastOnly => {}
            Pass1Mode::QuestsDirect => {
                let _ = self.quests_direct_pipeline(ctx)?;
            }
            Pass1Mode::FastThenQuests => {
                let _ = self.indirect_pipeline(ctx)?;
                let _ = self.quests_compact_pipeline(ctx)?;
            }
        }
        if plan.run_vault {
            let _ = self.indirect_pipeline(ctx)?;
            let _ = self.pass2_pipeline(ctx)?;
        }
        ctx.check_device_fault()
    }

    /// Returns the bitmask of Stage-A pipelines (`PIPE_*`) required by `query`.
    #[must_use]
    pub const fn required_pipeline_mask(query: &FlatPreflightQuery) -> u8 {
        required_pipeline_mask(query)
    }

    /// Creates a double-buffered asynchronous preflight stream (`2` independent
    /// GPU scratch slots) bound to `ctx` and `self`.
    #[must_use]
    pub fn stream<'a>(&'a self, ctx: &'a GpuContext) -> GpuPreflightStream<'a> {
        GpuPreflightStream::new(ctx, self)
    }

    pub(super) fn quests_direct_pipeline(
        &self,
        ctx: &GpuContext,
    ) -> Result<&wgpu::ComputePipeline, GpuError> {
        get_or_compile(
            &self.quests_direct,
            ctx,
            "shpd-stage-a-quests-direct",
            preflight_quests_bundle,
            "run_init_preflight_quests_direct",
            &self.layouts.pass1,
        )
    }

    pub(super) fn quests_compact_pipeline(
        &self,
        ctx: &GpuContext,
    ) -> Result<&wgpu::ComputePipeline, GpuError> {
        get_or_compile(
            &self.quests_compact,
            ctx,
            "shpd-stage-a-quests-compact",
            preflight_quests_bundle,
            "run_init_preflight_quests_compact",
            &self.layouts.quests_compact,
        )
    }

    pub(super) fn indirect_pipeline(
        &self,
        ctx: &GpuContext,
    ) -> Result<&wgpu::ComputePipeline, GpuError> {
        get_or_compile(
            &self.indirect,
            ctx,
            "shpd-stage-a-indirect",
            preflight_indirect_bundle,
            "prepare_indirect",
            &self.layouts.indirect,
        )
    }

    pub(super) fn pass2_pipeline(
        &self,
        ctx: &GpuContext,
    ) -> Result<&wgpu::ComputePipeline, GpuError> {
        get_or_compile(
            &self.pass2,
            ctx,
            "shpd-stage-a-vault",
            vault_preflight_bundle,
            "vault_preflight",
            &self.layouts.pass2,
        )
    }

    pub(super) fn pack_pipeline(
        &self,
        ctx: &GpuContext,
    ) -> Result<&wgpu::ComputePipeline, GpuError> {
        get_or_compile(
            &self.pack,
            ctx,
            "shpd-stage-a-pack",
            preflight_pack_bundle,
            "pack_run_states",
            &self.layouts.pack,
        )
    }

    /// Maximum seeds that fit in a single Stage-A compute dispatch on `ctx`.
    #[must_use]
    pub fn max_chunk_seeds(ctx: &GpuContext) -> u32 {
        ctx.device
            .limits()
            .max_compute_workgroups_per_dimension
            .saturating_mul(WORKGROUP_SIZE)
            .min(PACKED_INDEX_MASK)
    }

    /// Evaluates Stage-A preflight filtering over `header` on the GPU, returning
    /// ascending sorted `survivors` and matching depth-0 [`FlatRunState`]s.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] on buffer mapping or chunk failure.
    pub fn run_preflight_batch(
        &self,
        ctx: &GpuContext,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<GpuPreflightResult, GpuError> {
        self.run_preflight_batch_with_options(ctx, header, query, true)
    }

    /// Evaluates Stage-A preflight filtering over `header` on the GPU, skipping
    /// Pass 3 (`FlatRunState` packing/readback) when `emit_run_states` is `false`.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] on buffer mapping or chunk failure.
    pub fn run_preflight_batch_with_options(
        &self,
        ctx: &GpuContext,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
        emit_run_states: bool,
    ) -> Result<GpuPreflightResult, GpuError> {
        if header.count == 0 || (query.flags & FlatPreflightQuery::FLAG_UNSATISFIABLE) != 0 {
            return Ok(GpuPreflightResult::default());
        }
        let max_chunk = Self::max_chunk_seeds(ctx);
        if header.count <= max_chunk {
            return self.run_single_chunk(ctx, header, query, emit_run_states);
        }
        let mut out = GpuPreflightResult::default();
        let base_seed = header.start_seed.to_u64();
        let mut offset = 0_u32;
        while offset < header.count {
            let chunk_len = (header.count - offset).min(max_chunk);
            let mut sub = *header;
            sub.start_seed = shpd_seedfinder_core::flat_abi::U64LoHi::from_u64(
                base_seed.wrapping_add(u64::from(offset)),
            );
            sub.count = chunk_len;
            let part = self.run_single_chunk(ctx, &sub, query, emit_run_states)?;
            out.survivors
                .extend(part.survivors.into_iter().map(|i| i + offset));
            out.run_states.extend(part.run_states);
            offset += chunk_len;
        }
        Ok(out)
    }
}
