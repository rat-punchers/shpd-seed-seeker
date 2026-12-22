//! Stage-A full GPU search preflight pipeline (`RunInit` + `SeedPreflight` +
//! `Vault 24-Item Superset` + `FlatRunState` packing).

#[path = "preflight_buffers.rs"]
mod buffers;
#[path = "preflight_dispatch.rs"]
mod dispatch;

use std::sync::Mutex;

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

use crate::buffers::GpuLutBuffers;
use crate::device::{GpuContext, GpuError};
use crate::shader::{WgslBundle, validate_wgsl_source};

use self::buffers::{PreflightLayouts, PreflightScratch};

/// Shared Stage-A WGSL helpers (`PreflightParams`, `CompactionBuf`, `rn24_u32`, `RunInit`).
pub const PREFLIGHT_COMMON_WGSL: &str = include_str!("../shaders/preflight_common.wgsl");
/// Floor-prelude, feelings, and `init_base_rooms` RNG advancement WGSL helpers.
pub const PREFLIGHT_ROOMS_WGSL: &str = include_str!("../shaders/preflight_rooms.wgsl");
/// Stage-A Pass 1 compute shader (`run_init_preflight`).
pub const RUN_INIT_PREFLIGHT_WGSL: &str = include_str!("../shaders/run_init_preflight.wgsl");
/// Imp Vault 24-item equipment & refillable-tier WGSL helpers.
pub const VAULT_PREFLIGHT_LOOT_WGSL: &str = include_str!("../shaders/vault_preflight_loot.wgsl");
/// Stage-A Pass 2 compact survivor compute shader (`vault_preflight`).
pub const VAULT_PREFLIGHT_WGSL: &str = include_str!("../shaders/vault_preflight.wgsl");
/// Indirect dispatch argument helper (`prepare_indirect`).
pub const PREFLIGHT_INDIRECT_WGSL: &str = include_str!("../shaders/preflight_indirect.wgsl");
/// Stage-A Pass 3 depth-0 `FlatRunState` packer (`pack_run_states`).
pub const PREFLIGHT_PACK_WGSL: &str = include_str!("../shaders/preflight_pack.wgsl");

pub(super) const WORKGROUP_SIZE: u32 = 64;
pub(super) const INLINE_PACK_MAX_SEEDS: u32 = 65_536;
pub(super) const PACKED_INDEX_MASK: u32 = 0x3FFF_FFFF;

/// Builds the complete baseline WGSL 1.0 bundle for Pass 1 (`run_init_preflight`).
#[must_use]
pub fn run_init_preflight_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_ROOMS_WGSL)
        .with_entry(RUN_INIT_PREFLIGHT_WGSL)
}

/// Builds the complete baseline WGSL 1.0 bundle for Pass 2 (`vault_preflight`).
#[must_use]
pub fn vault_preflight_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(VAULT_PREFLIGHT_LOOT_WGSL)
        .with_entry(VAULT_PREFLIGHT_WGSL)
}

/// Builds the complete baseline WGSL 1.0 bundle for `prepare_indirect`.
#[must_use]
pub fn preflight_indirect_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_INDIRECT_WGSL)
}

/// Builds the complete baseline WGSL 1.0 bundle for Pass 3 (`pack_run_states`).
#[must_use]
pub fn preflight_pack_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_PACK_WGSL)
}

/// Sorted surviving seed offsets (relative to `header.start_seed`) and their
/// matching depth-0 [`FlatRunState`] records (when requested).
#[derive(Clone, Debug, Default)]
pub struct GpuPreflightResult {
    pub survivors: Vec<u32>,
    pub run_states: Vec<FlatRunState>,
}

/// Compiled Stage-A GPU compute pipelines and reusable scratch buffers.
pub struct GpuPreflightPipeline {
    pub(super) layouts: PreflightLayouts,
    pub(super) pass1: wgpu::ComputePipeline,
    pub(super) indirect: wgpu::ComputePipeline,
    pub(super) pass2: wgpu::ComputePipeline,
    pub(super) pack: wgpu::ComputePipeline,
    pub(super) scratch: Mutex<Option<PreflightScratch>>,
}

impl GpuPreflightPipeline {
    /// Validates and compiles all Stage-A baseline WGSL 1.0 compute pipelines.
    ///
    /// # Errors
    /// Returns [`GpuError::ShaderValidation`] if any WGSL bundle fails strict
    /// baseline WGSL 1.0 (`Capabilities::empty()`) validation via `naga`.
    pub fn new(ctx: &GpuContext, luts: &GpuLutBuffers) -> Result<Self, GpuError> {
        let p1_src = run_init_preflight_bundle().build();
        let p2_src = vault_preflight_bundle().build();
        let ind_src = preflight_indirect_bundle().build();
        let pack_src = preflight_pack_bundle().build();
        validate_wgsl_source(&p1_src).map_err(GpuError::ShaderValidation)?;
        validate_wgsl_source(&p2_src).map_err(GpuError::ShaderValidation)?;
        validate_wgsl_source(&ind_src).map_err(GpuError::ShaderValidation)?;
        validate_wgsl_source(&pack_src).map_err(GpuError::ShaderValidation)?;

        let layouts = PreflightLayouts::new(&ctx.device);
        let pass1 = ctx.create_compute_pipeline(
            "shpd-stage-a-run-init",
            &p1_src,
            "run_init_preflight",
            &[&luts.bind_group_layout, &layouts.pass1],
        );
        let indirect = ctx.create_compute_pipeline(
            "shpd-stage-a-indirect",
            &ind_src,
            "prepare_indirect",
            &[&luts.bind_group_layout, &layouts.indirect],
        );
        let pass2 = ctx.create_compute_pipeline(
            "shpd-stage-a-vault",
            &p2_src,
            "vault_preflight",
            &[&luts.bind_group_layout, &layouts.pass2],
        );
        let pack = ctx.create_compute_pipeline(
            "shpd-stage-a-pack",
            &pack_src,
            "pack_run_states",
            &[&luts.bind_group_layout, &layouts.pack],
        );
        Ok(Self {
            layouts,
            pass1,
            indirect,
            pass2,
            pack,
            scratch: Mutex::new(None),
        })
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
        let max_wg = ctx.device.limits().max_compute_workgroups_per_dimension;
        let max_chunk = max_wg.saturating_mul(WORKGROUP_SIZE).min(PACKED_INDEX_MASK);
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
