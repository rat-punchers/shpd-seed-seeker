//! Shared compute-dispatch helpers for live GPU integration tests.

use bytemuck::Pod;
use shpd_seedfinder_gpu::{
    GpuContext, create_staging_readback, create_storage_init_bytes, require_gpu_env,
};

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

/// Creates a read-only storage buffer holding `data`.
pub fn create_storage_init<T: Pod>(dev: &wgpu::Device, label: &str, data: &[T]) -> wgpu::Buffer {
    create_storage_init_bytes(dev, label, bytemuck::cast_slice(data))
}

/// Copies `count` elements out of `src`, waiting for all submitted work.
pub fn read_back_slice<T: Pod>(
    dev: &wgpu::Device,
    queue: &wgpu::Queue,
    src: &wgpu::Buffer,
    count: usize,
) -> Vec<T> {
    let bytes = (count * size_of::<T>()) as u64;
    let staging = create_staging_readback(dev, "test-readback", bytes);
    let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_buffer_to_buffer(src, 0, &staging, 0, bytes);
    queue.submit(Some(enc.finish()));
    let slice = staging.slice(0..bytes);
    slice.map_async(wgpu::MapMode::Read, |res| res.expect("map readback buffer"));
    dev.poll(wgpu::PollType::wait_indefinitely())
        .expect("wait for readback");
    let view = slice.get_mapped_range().expect("mapped readback range");
    bytemuck::cast_slice::<u8, T>(&view).to_vec()
}
