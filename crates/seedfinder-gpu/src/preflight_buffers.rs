//! Reusable GPU storage/staging buffer pool and bind-group helpers for
//! Stage-A preflight dispatches (zero `unsafe`).

use core::mem::size_of;
use std::sync::mpsc;

use bytemuck::{Pod, Zeroable};
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

use crate::buffers::{create_staging_readback, create_storage_rw};
use crate::device::GpuError;

/// Packed 304-byte std430 parameter struct matching `PreflightParams` in
/// `preflight_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct PreflightParams {
    pub(crate) header: FlatSeedBatchHeader,
    pub(crate) query: FlatPreflightQuery,
    pub(crate) pack_flags: u32,
    pub(crate) _pad: [u32; 3],
}

const _: () = assert!(size_of::<PreflightParams>() == 304);

pub(crate) const fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) struct PreflightLayouts {
    pub(crate) pass1: wgpu::BindGroupLayout,
    pub(crate) indirect: wgpu::BindGroupLayout,
    pub(crate) pass2: wgpu::BindGroupLayout,
    pub(crate) pack: wgpu::BindGroupLayout,
}

impl PreflightLayouts {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let pass1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-pass1-bgl"),
            entries: &[storage_entry(0, true), storage_entry(1, false)],
        });
        let indirect = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-indirect-bgl"),
            entries: &[storage_entry(0, true), storage_entry(1, false)],
        });
        let pass2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-pass2-bgl"),
            entries: &[
                storage_entry(0, true),
                storage_entry(1, true),
                storage_entry(2, false),
            ],
        });
        let pack = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-pack-bgl"),
            entries: &[
                storage_entry(0, true),
                storage_entry(1, true),
                storage_entry(2, false),
            ],
        });
        Self {
            pass1,
            indirect,
            pass2,
            pack,
        }
    }
}

pub(crate) struct StateBuffers {
    pub(crate) capacity: u32,
    pub(crate) states_buf: wgpu::Buffer,
    pub(crate) states_staging: wgpu::Buffer,
    pub(crate) bg_pack_p1: wgpu::BindGroup,
    pub(crate) bg_pack_p2: wgpu::BindGroup,
}

pub(crate) struct PreflightScratch {
    pub(crate) capacity: u32,
    pub(crate) params_buf: wgpu::Buffer,
    pub(crate) pass1_out: wgpu::Buffer,
    pub(crate) pass2_out: wgpu::Buffer,
    pub(crate) indirect_buf: wgpu::Buffer,
    pub(crate) survivors_staging: wgpu::Buffer,
    pub(crate) bg_pass1: wgpu::BindGroup,
    pub(crate) bg_indirect_p1: wgpu::BindGroup,
    pub(crate) bg_pass2: wgpu::BindGroup,
    pub(crate) bg_indirect_p2: wgpu::BindGroup,
    pub(crate) states: Option<StateBuffers>,
}

fn bg_two(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    b0: &wgpu::Buffer,
    b1: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: b1.as_entire_binding(),
            },
        ],
    })
}

fn bg_three(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    b0: &wgpu::Buffer,
    b1: &wgpu::Buffer,
    b2: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: b1.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: b2.as_entire_binding(),
            },
        ],
    })
}

impl PreflightScratch {
    pub(crate) fn new(device: &wgpu::Device, layouts: &PreflightLayouts, capacity: u32) -> Self {
        let cap = capacity.max(64);
        let compact_bytes = (u64::from(cap) + 1) * 4;
        let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shpd-stage-a-params"),
            size: size_of::<PreflightParams>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pass1_out = create_storage_rw(device, "shpd-stage-a-pass1-out", compact_bytes);
        let pass2_out = create_storage_rw(device, "shpd-stage-a-pass2-out", compact_bytes);
        let indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shpd-stage-a-indirect"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let survivors_staging =
            create_staging_readback(device, "shpd-stage-a-survivors-staging", compact_bytes);

        let bg_pass1 = bg_two(
            device,
            "shpd-stage-a-pass1-bg",
            &layouts.pass1,
            &params_buf,
            &pass1_out,
        );
        let bg_indirect_p1 = bg_two(
            device,
            "shpd-stage-a-indirect-p1-bg",
            &layouts.indirect,
            &pass1_out,
            &indirect_buf,
        );
        let bg_pass2 = bg_three(
            device,
            "shpd-stage-a-pass2-bg",
            &layouts.pass2,
            &params_buf,
            &pass1_out,
            &pass2_out,
        );
        let bg_indirect_p2 = bg_two(
            device,
            "shpd-stage-a-indirect-p2-bg",
            &layouts.indirect,
            &pass2_out,
            &indirect_buf,
        );
        Self {
            capacity: cap,
            params_buf,
            pass1_out,
            pass2_out,
            indirect_buf,
            survivors_staging,
            bg_pass1,
            bg_indirect_p1,
            bg_pass2,
            bg_indirect_p2,
            states: None,
        }
    }

    pub(crate) fn ensure_states(
        &mut self,
        device: &wgpu::Device,
        layouts: &PreflightLayouts,
        min_capacity: u32,
    ) {
        let need = min_capacity.max(64);
        if self.states.as_ref().is_some_and(|s| s.capacity >= need) {
            return;
        }
        let byte_size = u64::from(need) * (size_of::<FlatRunState>() as u64);
        let states_buf = create_storage_rw(device, "shpd-stage-a-states", byte_size);
        let states_staging =
            create_staging_readback(device, "shpd-stage-a-states-staging", byte_size);
        let bg_pack_p1 = bg_three(
            device,
            "shpd-stage-a-pack-p1-bg",
            &layouts.pack,
            &self.params_buf,
            &self.pass1_out,
            &states_buf,
        );
        let bg_pack_p2 = bg_three(
            device,
            "shpd-stage-a-pack-p2-bg",
            &layouts.pack,
            &self.params_buf,
            &self.pass2_out,
            &states_buf,
        );
        self.states = Some(StateBuffers {
            capacity: need,
            states_buf,
            states_staging,
            bg_pack_p1,
            bg_pack_p2,
        });
    }
}

/// Maps an already-populated `MAP_READ` staging buffer and copies `count`
/// `T: Pod` elements back to host memory (zero `unsafe`).
pub(crate) fn map_staging_slice<T: Pod>(
    device: &wgpu::Device,
    staging: &wgpu::Buffer,
    count: usize,
) -> Result<Vec<T>, GpuError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let byte_len = count
        .checked_mul(size_of::<T>())
        .ok_or_else(|| GpuError::BufferReadback("staging readback byte overflow".into()))?;
    let copy_len = u64::try_from(byte_len)
        .map_err(|_| GpuError::BufferReadback("staging readback byte len exceeds u64".into()))?;
    let slice = staging.slice(0..copy_len);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| GpuError::BufferReadback(format!("device poll failed: {err}")))?;
    rx.recv()
        .map_err(|err| GpuError::BufferReadback(format!("map callback closed: {err}")))?
        .map_err(|err| GpuError::BufferReadback(format!("buffer map failed: {err}")))?;
    let view = slice
        .get_mapped_range()
        .map_err(|err| GpuError::BufferReadback(format!("get_mapped_range failed: {err}")))?;
    let out = bytemuck::cast_slice::<u8, T>(&view).to_vec();
    drop(view);
    staging.unmap();
    Ok(out)
}
