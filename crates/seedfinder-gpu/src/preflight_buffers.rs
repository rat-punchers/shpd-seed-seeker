//! Reusable GPU storage/staging buffer pool and bind-group helpers for
//! Stage-A preflight dispatches (zero `unsafe`).

use core::mem::size_of;

use bytemuck::{Pod, Zeroable};
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

use crate::buffers::{create_staging_readback, create_storage_rw};
use crate::device::GpuError;

use super::readback::FAST_INLINE_WORDS;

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

pub(crate) struct VaultBuffers {
    pub(crate) pass2_out: wgpu::Buffer,
    pub(crate) bg_pass2: wgpu::BindGroup,
    pub(crate) bg_indirect_p2: wgpu::BindGroup,
}

pub(crate) struct StateBuffers {
    pub(crate) capacity: u32,
    pub(crate) states_buf: wgpu::Buffer,
    pub(crate) states_staging: wgpu::Buffer,
    pub(crate) bg_pack_p1: wgpu::BindGroup,
    pub(crate) bg_pack_p2: Option<wgpu::BindGroup>,
}

pub(crate) struct PreflightScratch {
    pub(crate) capacity: u32,
    pub(crate) params_buf: wgpu::Buffer,
    pub(crate) pass1_out: wgpu::Buffer,
    pub(crate) indirect_buf: wgpu::Buffer,
    pub(crate) survivors_staging: wgpu::Buffer,
    pub(crate) staging_words: usize,
    pub(crate) bg_pass1: wgpu::BindGroup,
    pub(crate) bg_indirect_p1: wgpu::BindGroup,
    pub(crate) vault: Option<VaultBuffers>,
    pub(crate) states: Option<StateBuffers>,
}

fn create_bg(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    bufs: &[&wgpu::Buffer],
) -> wgpu::BindGroup {
    let entries: Vec<_> = bufs
        .iter()
        .enumerate()
        .map(|(i, buf)| wgpu::BindGroupEntry {
            binding: u32::try_from(i).expect("bind group index fits u32"),
            resource: buf.as_entire_binding(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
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
        let indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shpd-stage-a-indirect"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let staging_bytes = (FAST_INLINE_WORDS as u64) * 4;
        let survivors_staging =
            create_staging_readback(device, "shpd-stage-a-survivors-staging", staging_bytes);

        let bg_pass1 = create_bg(
            device,
            "shpd-stage-a-pass1-bg",
            &layouts.pass1,
            &[&params_buf, &pass1_out],
        );
        let bg_indirect_p1 = create_bg(
            device,
            "shpd-stage-a-indirect-p1-bg",
            &layouts.indirect,
            &[&pass1_out, &indirect_buf],
        );
        Self {
            capacity: cap,
            params_buf,
            pass1_out,
            indirect_buf,
            survivors_staging,
            staging_words: FAST_INLINE_WORDS,
            bg_pass1,
            bg_indirect_p1,
            vault: None,
            states: None,
        }
    }

    pub(crate) fn ensure_vault(&mut self, device: &wgpu::Device, layouts: &PreflightLayouts) {
        if self.vault.is_some() {
            return;
        }
        let compact_bytes = (u64::from(self.capacity) + 1) * 4;
        let pass2_out = create_storage_rw(device, "shpd-stage-a-pass2-out", compact_bytes);
        let bg_pass2 = create_bg(
            device,
            "shpd-stage-a-pass2-bg",
            &layouts.pass2,
            &[&self.params_buf, &self.pass1_out, &pass2_out],
        );
        let bg_indirect_p2 = create_bg(
            device,
            "shpd-stage-a-indirect-p2-bg",
            &layouts.indirect,
            &[&pass2_out, &self.indirect_buf],
        );
        if let Some(st) = &mut self.states {
            st.bg_pack_p2 = Some(create_bg(
                device,
                "shpd-stage-a-pack-p2-bg",
                &layouts.pack,
                &[&self.params_buf, &pass2_out, &st.states_buf],
            ));
        }
        self.vault = Some(VaultBuffers {
            pass2_out,
            bg_pass2,
            bg_indirect_p2,
        });
    }

    pub(crate) fn ensure_staging(&mut self, device: &wgpu::Device, min_words: usize) {
        if self.staging_words >= min_words {
            return;
        }
        let words = min_words.max(FAST_INLINE_WORDS);
        let bytes = (words as u64).saturating_mul(4);
        self.survivors_staging =
            create_staging_readback(device, "shpd-stage-a-survivors-staging", bytes);
        self.staging_words = words;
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
        let bg_pack_p1 = create_bg(
            device,
            "shpd-stage-a-pack-p1-bg",
            &layouts.pack,
            &[&self.params_buf, &self.pass1_out, &states_buf],
        );
        let bg_pack_p2 = self.vault.as_ref().map(|v| {
            create_bg(
                device,
                "shpd-stage-a-pack-p2-bg",
                &layouts.pack,
                &[&self.params_buf, &v.pass2_out, &states_buf],
            )
        });
        self.states = Some(StateBuffers {
            capacity: need,
            states_buf,
            states_staging,
            bg_pack_p1,
            bg_pack_p2,
        });
    }

    pub(crate) fn final_output(&self, run_vault: bool) -> Result<&wgpu::Buffer, GpuError> {
        if run_vault {
            self.vault
                .as_ref()
                .map(|v| &v.pass2_out)
                .ok_or_else(|| GpuError::BufferReadback("missing vault pass2 buffer".into()))
        } else {
            Ok(&self.pass1_out)
        }
    }
}
