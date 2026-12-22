//! Shared compute-dispatch helpers for live GPU integration tests.

use shpd_seedfinder_gpu::{GpuContext, require_gpu_env};

pub fn acquire_gpu_or_skip() -> Option<GpuContext> {
    if let Some(ctx) = GpuContext::try_new().expect("GpuContext::try_new failed") {
        return Some(ctx);
    }
    assert!(
        !require_gpu_env(),
        "SEEDFINDER_REQUIRE_GPU=1 set, but no GPU adapter found"
    );
    None
}

#[allow(clippy::cast_possible_truncation)]
pub fn storage_bgl(dev: &wgpu::Device, label: &str, ro: &[bool]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = ro
        .iter()
        .enumerate()
        .map(|(i, &read_only)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        })
        .collect();
    dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

#[allow(clippy::cast_possible_truncation)]
pub fn storage_bg(
    dev: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    bufs: &[&wgpu::Buffer],
) -> wgpu::BindGroup {
    let entries: Vec<_> = bufs
        .iter()
        .enumerate()
        .map(|(i, buf)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: buf.as_entire_binding(),
        })
        .collect();
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

pub fn dispatch(
    ctx: &GpuContext,
    pipe: &wgpu::ComputePipeline,
    groups: &[(u32, &wgpu::BindGroup)],
    wg_x: u32,
) {
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipe);
        for &(slot, bg) in groups {
            pass.set_bind_group(slot, bg, &[]);
        }
        pass.dispatch_workgroups(wg_x, 1, 1);
    }
    ctx.queue.submit(Some(enc.finish()));
}
