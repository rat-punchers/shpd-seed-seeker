//! Stage-B GPU compute pipelines for `Patch::generate` and `RegularLevelBuilder`
//! (`LoopBuilder` + `FigureEightBuilder`) with CPU fallback replay.

use core::mem::size_of;

use shpd_seedfinder_core::builder::{
    BUILDER_KIND_FIGURE_EIGHT, BUILDER_KIND_LOOP, FigureEightBuilder, GRAPH_STATUS_BUILD_FAILED,
    GRAPH_STATUS_NEEDS_CPU_FALLBACK, LoopBuilder, RegularLevelBuilder, build_distance_map_flat,
    export_flat_builder_graph_from_rooms, rooms_from_flat_builder_graph,
};
use shpd_seedfinder_core::flat_abi::{FlatBuilderGraph, FlatPatchJob};
use shpd_seedfinder_core::flat_scratch::BuilderGraphScratch;
use shpd_seedfinder_core::rng::RandomStack;
use shpd_seedfinder_core::room::Room;

use crate::device::{GpuContext, GpuError};
use crate::shader::WgslBundle;
use crate::stage_b_grid_maze::{build_stage_b_pipeline, run_in_out_batch, run_inplace_batch};

pub const GPU_PATCH_FILL_WGSL: &str = include_str!("../shaders/gpu_patch_fill.wgsl");
pub const GPU_BUILDER_CORE_WGSL: &str = include_str!("../shaders/gpu_builder_core.wgsl");
pub const GPU_BUILDER_GRAPH_WGSL: &str = include_str!("../shaders/gpu_builder_graph.wgsl");
pub const GPU_BUILDER_PLACE_WGSL: &str = include_str!("../shaders/gpu_builder_place.wgsl");
pub const GPU_BUILDER_WGSL: &str = include_str!("../shaders/gpu_builder.wgsl");

pub const PATCH_WORKGROUP_SIZE: u32 = 32;
pub const BUILDER_WORKGROUP_SIZE: u32 = 32;

const LCG_MULT: u64 = 0x0005_DEEC_E66D;
const LCG_MULT_INV: u64 = 0xDFE0_5BCB_1365;
const LCG_ADD: u64 = 0xB;
const LCG_MASK: u64 = (1_u64 << 48) - 1;
const MAX_WG_X: u32 = 65_535;

const _: () = assert!((LCG_MULT.wrapping_mul(LCG_MULT_INV) & LCG_MASK) == 1);

/// Returns the complete bundled WGSL 1.0 source for `gpu_patch_fill`.
#[must_use]
pub fn patch_fill_wgsl_source() -> String {
    WgslBundle::new()
        .with_lcg48()
        .with_df64()
        .with_entry(GPU_PATCH_FILL_WGSL)
        .build()
}

/// Returns the complete bundled WGSL 1.0 source for `gpu_builder`.
#[must_use]
pub fn builder_wgsl_source() -> String {
    WgslBundle::new()
        .with_lcg48()
        .with_df64()
        .with_entry(GPU_BUILDER_CORE_WGSL)
        .with_entry(GPU_BUILDER_GRAPH_WGSL)
        .with_entry(GPU_BUILDER_PLACE_WGSL)
        .with_entry(GPU_BUILDER_WGSL)
        .build()
}

/// Constructs a [`RandomStack`] whose active 48-bit Java LCG state equals `raw_state`.
#[must_use]
pub fn random_stack_from_raw_state(raw_state: u64) -> RandomStack {
    RandomStack::with_base_seed(((raw_state & LCG_MASK) ^ LCG_MULT).cast_signed())
}

/// Extracts the exact active 48-bit Java LCG state of `rng` without mutating it.
#[must_use]
pub fn random_stack_raw_state(rng: &RandomStack) -> u64 {
    let mut p = rng.clone();
    let [x0, x1, x2] = [0; 3].map(|_| u64::from(p.int().cast_unsigned()));
    for lo in 0_u64..65_536 {
        let s1 = (x0 << 16) | lo;
        let s2 = s1.wrapping_mul(LCG_MULT).wrapping_add(LCG_ADD) & LCG_MASK;
        if (s2 >> 16) == x1
            && ((s2.wrapping_mul(LCG_MULT).wrapping_add(LCG_ADD) & LCG_MASK) >> 16) == x2
        {
            return s1.wrapping_sub(LCG_ADD).wrapping_mul(LCG_MULT_INV) & LCG_MASK;
        }
    }
    unreachable!("every valid 48-bit Java LCG state has a unique 3-word preimage")
}

/// Packs a [`RegularLevelBuilder`], initial rooms, RNG state, and depth into a
/// [`FlatBuilderGraph`] job input (`single_attempt = false` runs retry-until-success).
#[must_use]
pub fn pack_builder_job(
    builder: &RegularLevelBuilder,
    initial_rooms: &[Room],
    rng_state: u64,
    depth: u32,
    single_attempt: bool,
) -> FlatBuilderGraph {
    let mode = u32::from(single_attempt);
    let mut scratch = BuilderGraphScratch::new();
    if scratch.init_from_rooms(initial_rooms).is_ok() {
        builder.export_flat_graph(&scratch, rng_state, depth, true, false, mode)
    } else {
        let mut g = builder.export_flat_graph(&scratch, rng_state, depth, true, true, mode);
        g.room_count = u32::try_from(initial_rooms.len()).unwrap_or(u32::MAX);
        g
    }
}

fn export_flat(
    b: &RegularLevelBuilder,
    s: &mut BuilderGraphScratch,
    rng: &RandomStack,
    depth: u32,
    ok: bool,
    att: u32,
) -> FlatBuilderGraph {
    if ok && let Some(e) = (0..usize::from(s.room_count)).find(|&i| s.rooms[i].is_entrance()) {
        let _ = build_distance_map_flat(s, e, false);
    }
    for i in 0..usize::from(s.room_count).min(s.nb_list.len()) {
        s.nb_list[i][usize::from(s.nb_len[i]).min(16)..].fill(0);
        s.conn_list[i][usize::from(s.conn_len[i]).min(16)..].fill(0);
    }
    let mut out = b.export_flat_graph(s, random_stack_raw_state(rng), depth, ok, false, att);
    if !ok {
        out.status_flags = GRAPH_STATUS_BUILD_FAILED;
    }
    out
}

/// Executes one [`FlatBuilderGraph`] job on the canonical CPU [`RegularLevelBuilder`]
/// path, producing the exact ABI output expected from `gpu_builder`.
#[must_use]
pub fn run_builder_job_cpu<F>(job: &FlatBuilderGraph, hook: &mut F) -> FlatBuilderGraph
where
    F: FnMut(&mut Room, &mut RandomStack),
{
    let fb = || FlatBuilderGraph {
        status_flags: GRAPH_STATUS_NEEDS_CPU_FALLBACK,
        ..*job
    };
    let mut b = match job.builder_kind {
        BUILDER_KIND_LOOP => RegularLevelBuilder::Loop(LoopBuilder::default().set_loop_shape(
            2,
            job.curve_intensity,
            job.curve_offset,
        )),
        BUILDER_KIND_FIGURE_EIGHT => RegularLevelBuilder::FigureEight(
            FigureEightBuilder::default().set_loop_shape(2, job.curve_intensity, job.curve_offset),
        ),
        _ => return fb(),
    };
    let clean = FlatBuilderGraph {
        status_flags: 0,
        ..*job
    };
    let mut init = Vec::with_capacity(job.room_count as usize);
    if rooms_from_flat_builder_graph(&clean, &mut init).is_err() {
        return fb();
    }
    let mut rng = random_stack_from_raw_state(job.rng_state.to_u64());
    let mut s = BuilderGraphScratch::new();
    if job.edge_header[3] == 1 {
        return if s.init_from_rooms(&init).is_err() {
            fb()
        } else {
            b.build_with_scratch(&mut s, job.depth, &mut rng, hook)
                .map_or_else(
                    |_| fb(),
                    |ok| export_flat(&b, &mut s, &rng, job.depth, ok, 1),
                )
        };
    }
    let mut out = Vec::with_capacity(init.len() + 8);
    let (att, flat) =
        b.build_until_success_with_scratch(&init, &mut s, &mut out, job.depth, &mut rng, hook);
    if flat {
        export_flat(&b, &mut s, &rng, job.depth, true, att)
    } else {
        let st = random_stack_raw_state(&rng);
        export_flat_builder_graph_from_rooms(
            &out,
            st,
            job.depth,
            job.builder_kind,
            job.curve_intensity,
            job.curve_offset,
            true,
            att,
        )
    }
}

/// GPU compute pipeline executing [`FlatPatchJob`] batches via `gpu_patch_fill.wgsl`.
pub struct GpuPatchPipeline(wgpu::ComputePipeline, wgpu::BindGroupLayout);

impl GpuPatchPipeline {
    /// Compiles and caches the Stage-B `gpu_patch_fill` compute pipeline.
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let (p, l) = build_stage_b_pipeline(
            ctx,
            "shpd-gpu-patch-fill",
            &patch_fill_wgsl_source(),
            "gpu_patch_fill",
            false,
        );
        Self(p, l)
    }

    /// Executes a batch of `Patch::generate` jobs on the GPU (`1` workgroup per patch).
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if GPU staging readback fails.
    pub fn run_batch(
        &self,
        ctx: &GpuContext,
        jobs: &[FlatPatchJob],
    ) -> Result<Vec<FlatPatchJob>, GpuError> {
        let cap = usize::try_from(ctx.info.max_storage_buffer_binding_size).unwrap_or(usize::MAX)
            / size_of::<FlatPatchJob>();
        run_inplace_batch(
            ctx,
            "gpu-patch-fill",
            &self.0,
            &self.1,
            cap,
            |n| {
                let x = n.min(MAX_WG_X);
                ([n, x, 0, 0], (x, n.div_ceil(x), 1))
            },
            jobs,
        )
    }
}

/// GPU compute pipeline executing [`FlatBuilderGraph`] batches via `gpu_builder.wgsl`.
pub struct GpuBuilderPipeline(wgpu::ComputePipeline, wgpu::BindGroupLayout);

impl GpuBuilderPipeline {
    /// Compiles and caches the Stage-B `gpu_builder` compute pipeline.
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let (p, l) = build_stage_b_pipeline(
            ctx,
            "shpd-gpu-builder",
            &builder_wgsl_source(),
            "gpu_builder",
            true,
        );
        Self(p, l)
    }

    /// Executes a batch of regular-level builder jobs on the GPU without CPU replay.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if GPU staging readback fails.
    pub fn run_batch(
        &self,
        ctx: &GpuContext,
        jobs: &[FlatBuilderGraph],
    ) -> Result<Vec<FlatBuilderGraph>, GpuError> {
        run_in_out_batch(
            ctx,
            "gpu-builder",
            &self.0,
            &self.1,
            BUILDER_WORKGROUP_SIZE,
            jobs,
        )
    }

    /// Runs `jobs` on the GPU and replays any [`GRAPH_STATUS_NEEDS_CPU_FALLBACK`] job on CPU.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if GPU staging readback fails.
    pub fn run_batch_with_cpu_fallback<F>(
        &self,
        ctx: &GpuContext,
        jobs: &[FlatBuilderGraph],
        mut shop_size_hook: F,
    ) -> Result<(Vec<FlatBuilderGraph>, usize), GpuError>
    where
        F: FnMut(usize, &mut Room, &mut RandomStack),
    {
        let mut results = self.run_batch(ctx, jobs)?;
        let mut fallbacks = 0_usize;
        for (i, (inp, out)) in jobs.iter().zip(results.iter_mut()).enumerate() {
            if (out.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK) != 0 {
                fallbacks += 1;
                *out = run_builder_job_cpu(inp, &mut |r, rng| shop_size_hook(i, r, rng));
            }
        }
        Ok((results, fallbacks))
    }
}
