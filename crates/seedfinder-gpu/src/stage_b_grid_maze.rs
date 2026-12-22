//! Stage-B GPU compute pipelines for `GridBuilder` (Imp Vault) and `Maze`, plus
//! shared dispatch helpers used by `stage_b_patch_builder`.
//!
//! Pure baseline WGSL 1.0 (`Capabilities::empty()`, zero `unsafe`, workgroup RAM
//! `<= 25 KiB <= 28 KiB`).

use core::mem::size_of;

use bytemuck::Pod;
use shpd_seedfinder_core::flat_abi::{FlatGridBuilderJobIn, FlatGridBuilderJobOut, FlatMazeJob};

use crate::buffers::{create_storage_init, create_storage_rw, read_back_slice};
use crate::device::{GpuContext, GpuError};
use crate::shader::WgslBundle;

/// WGSL source for the Stage-B Imp Vault `GridBuilder` kernel (`64` threads/WG).
pub const GPU_GRID_BUILDER_WGSL: &str = include_str!("../shaders/gpu_grid_builder.wgsl");
/// WGSL source for the Stage-B `Maze::getEmpty` kernel (`64` threads/WG).
pub const GPU_MAZE_WGSL: &str = include_str!("../shaders/gpu_maze.wgsl");

/// Workgroup size (`@workgroup_size(64, 1, 1)`) for `gpu_grid_builder`.
pub const GRID_BUILDER_WORKGROUP_SIZE: u32 = 64;
/// Workgroup size (`@workgroup_size(64, 1, 1)`) for `gpu_maze`.
pub const MAZE_WORKGROUP_SIZE: u32 = 64;

const MAX_WG_PER_DIM: usize = 65_535;

/// Returns the complete bundled WGSL 1.0 source for `gpu_grid_builder`.
#[must_use]
pub fn grid_builder_wgsl_source() -> String {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(GPU_GRID_BUILDER_WGSL)
        .build()
}

/// Returns the complete bundled WGSL 1.0 source for `gpu_maze`.
#[must_use]
pub fn maze_wgsl_source() -> String {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(GPU_MAZE_WGSL)
        .build()
}

fn bgl_entry(binding: u32, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) fn build_stage_b_pipeline(
    ctx: &GpuContext,
    label: &str,
    source: &str,
    entry: &str,
    in_out: bool,
) -> (wgpu::ComputePipeline, wgpu::BindGroupLayout) {
    let ro = wgpu::BufferBindingType::Storage { read_only: true };
    let rw = wgpu::BufferBindingType::Storage { read_only: false };
    let uni = wgpu::BufferBindingType::Uniform;
    let e3 = [bgl_entry(0, ro), bgl_entry(1, rw), bgl_entry(2, uni)];
    let e2 = [bgl_entry(0, rw), bgl_entry(1, uni)];
    let entries: &[wgpu::BindGroupLayoutEntry] = if in_out { &e3 } else { &e2 };
    let bgl = ctx
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries,
        });
    let pipe =
        ctx.create_compute_pipeline(label, source, entry, &[&ctx.luts.bind_group_layout, &bgl]);
    (pipe, bgl)
}

fn create_uniform_u32x4(device: &wgpu::Device, label: &str, values: [u32; 4]) -> wgpu::Buffer {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    buf.slice(0..16)
        .get_mapped_range_mut()
        .expect("mapped_at_creation uniform buffer must be mappable")
        .copy_from_slice(bytemuck::bytes_of(&values));
    buf.unmap();
    buf
}

fn max_jobs_per_dispatch(ctx: &GpuContext, elem_bytes: usize, wg_size: usize) -> usize {
    let by_bind = usize::try_from(ctx.info.max_storage_buffer_binding_size).unwrap_or(usize::MAX)
        / elem_bytes;
    by_bind.min(MAX_WG_PER_DIM.saturating_mul(wg_size)).max(1)
}

fn submit_pass(
    ctx: &GpuContext,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    bgl: &wgpu::BindGroupLayout,
    bufs: &[&wgpu::Buffer],
    wgs: (u32, u32, u32),
) {
    let entries: Vec<_> = bufs
        .iter()
        .enumerate()
        .map(|(i, b)| wgpu::BindGroupEntry {
            binding: u32::try_from(i).expect("binding index fits u32"),
            resource: b.as_entire_binding(),
        })
        .collect();
    let bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: bgl,
        entries: &entries,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(label),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &ctx.luts.bind_group, &[]);
        pass.set_bind_group(1, &bg, &[]);
        pass.dispatch_workgroups(wgs.0, wgs.1, wgs.2);
    }
    ctx.queue.submit(Some(enc.finish()));
}

pub(crate) fn run_in_out_batch<I: Pod, O: Pod>(
    ctx: &GpuContext,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    bgl: &wgpu::BindGroupLayout,
    wg_size: u32,
    jobs: &[I],
) -> Result<Vec<O>, GpuError> {
    if jobs.is_empty() {
        return Ok(Vec::new());
    }
    let cap = max_jobs_per_dispatch(ctx, size_of::<I>().max(size_of::<O>()), wg_size as usize);
    let mut out = Vec::with_capacity(jobs.len());
    for chunk in jobs.chunks(cap) {
        let n = u32::try_from(chunk.len())
            .map_err(|_| GpuError::BufferReadback(format!("{label} batch exceeds u32")))?;
        let in_buf = create_storage_init(&ctx.device, label, chunk, true);
        let out_buf = create_storage_rw(&ctx.device, label, (chunk.len() * size_of::<O>()) as u64);
        let info_buf = create_uniform_u32x4(&ctx.device, label, [n, 0, 0, 0]);
        submit_pass(
            ctx,
            label,
            pipeline,
            bgl,
            &[&in_buf, &out_buf, &info_buf],
            (n.div_ceil(wg_size), 1, 1),
        );
        out.extend(read_back_slice::<O>(
            &ctx.device,
            &ctx.queue,
            &out_buf,
            chunk.len(),
        )?);
    }
    Ok(out)
}

pub(crate) fn run_inplace_batch<T: Pod>(
    ctx: &GpuContext,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    bgl: &wgpu::BindGroupLayout,
    chunk_cap: usize,
    dispatch_fn: impl Fn(u32) -> ([u32; 4], (u32, u32, u32)),
    jobs: &[T],
) -> Result<Vec<T>, GpuError> {
    if jobs.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(jobs.len());
    for chunk in jobs.chunks(chunk_cap.max(1)) {
        let n = u32::try_from(chunk.len())
            .map_err(|_| GpuError::BufferReadback(format!("{label} batch exceeds u32")))?;
        let (info, wgs) = dispatch_fn(n);
        let io_buf = create_storage_init(&ctx.device, label, chunk, false);
        let info_buf = create_uniform_u32x4(&ctx.device, label, info);
        submit_pass(ctx, label, pipeline, bgl, &[&io_buf, &info_buf], wgs);
        out.extend(read_back_slice::<T>(
            &ctx.device,
            &ctx.queue,
            &io_buf,
            chunk.len(),
        )?);
    }
    Ok(out)
}

/// GPU compute pipeline executing [`FlatGridBuilderJobIn`] batches via `gpu_grid_builder.wgsl`.
pub struct GpuGridBuilderPipeline {
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
}

impl GpuGridBuilderPipeline {
    /// Compiles and caches the Stage-B `gpu_grid_builder` compute pipeline.
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let src = grid_builder_wgsl_source();
        let (pipeline, bind_group_layout) =
            build_stage_b_pipeline(ctx, "shpd-gpu-grid-builder", &src, "gpu_grid_builder", true);
        Self {
            pipeline,
            bind_group_layout,
        }
    }

    /// Executes a batch of Imp Vault `GridBuilder` jobs on the GPU.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if GPU staging readback fails.
    pub fn run_batch(
        &self,
        ctx: &GpuContext,
        jobs: &[FlatGridBuilderJobIn],
    ) -> Result<Vec<FlatGridBuilderJobOut>, GpuError> {
        run_in_out_batch(
            ctx,
            "gpu-grid-builder",
            &self.pipeline,
            &self.bind_group_layout,
            GRID_BUILDER_WORKGROUP_SIZE,
            jobs,
        )
    }
}

/// GPU compute pipeline executing [`FlatMazeJob`] batches via `gpu_maze.wgsl`.
pub struct GpuMazePipeline {
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
}

impl GpuMazePipeline {
    /// Compiles and caches the Stage-B `gpu_maze` compute pipeline.
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let src = maze_wgsl_source();
        let (pipeline, bind_group_layout) =
            build_stage_b_pipeline(ctx, "shpd-gpu-maze", &src, "gpu_maze", false);
        Self {
            pipeline,
            bind_group_layout,
        }
    }

    /// Executes a batch of `Maze::getEmpty` jobs on the GPU.
    ///
    /// # Errors
    /// Returns [`GpuError::BufferReadback`] if GPU staging readback fails.
    pub fn run_batch(
        &self,
        ctx: &GpuContext,
        jobs: &[FlatMazeJob],
    ) -> Result<Vec<FlatMazeJob>, GpuError> {
        let cap =
            max_jobs_per_dispatch(ctx, size_of::<FlatMazeJob>(), MAZE_WORKGROUP_SIZE as usize);
        run_inplace_batch(
            ctx,
            "gpu-maze",
            &self.pipeline,
            &self.bind_group_layout,
            cap,
            |n| ([n, 0, 0, 0], (n.div_ceil(MAZE_WORKGROUP_SIZE), 1, 1)),
            jobs,
        )
    }
}
