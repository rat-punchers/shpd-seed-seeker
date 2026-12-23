//! Storage/staging buffer helpers and single-upload [`GpuLutBuffers`].

use core::mem::size_of;
use std::sync::mpsc;

use bytemuck::Pod;
use shpd_seedfinder_core::{flat_gpu_luts as gpu_luts, flat_tables as tables};

use crate::device::GpuError;

/// Exact packed byte length of the `LutTables` std430 struct in `abi_types.wgsl`.
pub const LUT_TABLES_BYTE_LEN: usize = 11_056;

/// Expected byte offsets of every field in `LutTables` (verified by `naga` reflection).
pub const LUT_TABLES_FIELD_OFFSETS: &[(&str, u32)] = &[
    ("jump_pow2", 0),
    ("jump_32", 768),
    ("depth_pair_jump", 1_280),
    ("fast_rem31", 2_304),
    ("grid_dist_thresh_24bit", 3_344),
    ("high_grass_thresh_24bit", 5_408),
    ("df64_tan", 5_456),
    ("df64_atan", 5_984),
    ("terrain_flags", 6_512),
    ("standard_room_thresh_24bit", 6_672),
    ("standard_room_class_map", 7_120),
    ("connection_thresh_24bit", 7_232),
    ("entrance_exit_thresh_24bit", 7_424),
    ("tier_thresh_24bit", 7_456),
    ("room_count_thresh_24bit", 7_616),
    ("trap_tables_packed", 7_712),
    ("trap_thresh_24bit", 8_016),
    ("standard_min_w_packed", 8_320),
    ("endpoint_min_w_packed", 8_496),
    ("room_limits_packed", 8_672),
    ("room_flags", 9_184),
    ("default_category_probs", 9_696),
    ("first_category_probs", 9_792),
    ("second_category_probs", 9_888),
    ("primary_deck_probs", 9_984),
    ("potion_alt_probs", 10_624),
    ("potion_total_probs", 10_672),
    ("deck_offset", 10_720),
    ("deck_len", 10_800),
    ("cat_to_deck_slot", 10_880),
    ("deck_slot_to_cat", 10_976),
];

fn extend_u32s(dst: &mut Vec<u8>, words: &[u32]) {
    dst.extend_from_slice(bytemuck::cast_slice::<u32, u8>(words));
}

fn extend_f32s(dst: &mut Vec<u8>, floats: &[f32]) {
    dst.extend_from_slice(bytemuck::cast_slice::<f32, u8>(floats));
}

fn extend_into_u32<T: Copy + Into<u32>>(dst: &mut Vec<u8>, vals: &[T]) {
    for &v in vals {
        dst.extend_from_slice(&v.into().to_le_bytes());
    }
}

/// Packs all single-source-of-truth LUTs from `shpd_seedfinder_core` into one
/// 16B-aligned `std430` byte buffer matching `LutTables` in `abi_types.wgsl`.
///
/// # Panics
/// Panics if the serialized byte length does not equal [`LUT_TABLES_BYTE_LEN`].
#[must_use]
pub fn pack_lut_tables_bytes() -> Vec<u8> {
    let mut out = Vec::with_capacity(LUT_TABLES_BYTE_LEN);
    extend_u32s(&mut out, gpu_luts::JUMP_POW2_U32.as_flattened());
    extend_u32s(&mut out, gpu_luts::JUMP_32_U32.as_flattened());
    extend_u32s(&mut out, gpu_luts::DEPTH_PAIR_JUMP_U32.as_flattened());
    extend_u32s(&mut out, gpu_luts::FAST_REM31_LUT.as_flattened());
    extend_u32s(&mut out, &gpu_luts::GRID_DIST_THRESH_24BIT);
    extend_u32s(&mut out, &gpu_luts::HIGH_GRASS_THRESH_24BIT);
    extend_f32s(&mut out, gpu_luts::DF64_TAN_LUT.as_flattened());
    extend_f32s(&mut out, gpu_luts::DF64_ATAN_LUT.as_flattened());
    extend_u32s(&mut out, &tables::TERRAIN_FLAGS_U32);
    extend_u32s(&mut out, tables::STANDARD_ROOM_THRESH_24BIT.as_flattened());
    out.extend_from_slice(tables::STANDARD_ROOM_CLASS_MAP.as_flattened());
    extend_u32s(&mut out, tables::CONNECTION_THRESH_24BIT.as_flattened());
    extend_u32s(&mut out, tables::ENTRANCE_EXIT_THRESH_24BIT.as_flattened());
    extend_u32s(&mut out, tables::TIER_THRESH_24BIT.as_flattened());
    extend_u32s(&mut out, tables::ROOM_COUNT_THRESH_24BIT.as_flattened());
    extend_u32s(&mut out, &tables::TRAP_TABLES_PACKED);
    extend_u32s(&mut out, &tables::TRAP_THRESH_24BIT);
    extend_u32s(&mut out, &tables::STANDARD_MIN_W_PACKED);
    extend_u32s(&mut out, &tables::ENDPOINT_MIN_W_PACKED);
    extend_u32s(&mut out, &tables::ROOM_LIMITS_PACKED);
    extend_u32s(&mut out, &tables::ROOM_FLAGS);
    extend_f32s(&mut out, &tables::DEFAULT_CATEGORY_PROBS);
    extend_f32s(&mut out, &tables::FIRST_CATEGORY_PROBS);
    extend_f32s(&mut out, &tables::SECOND_CATEGORY_PROBS);
    extend_f32s(&mut out, &tables::PRIMARY_DECK_PROBS);
    extend_f32s(&mut out, &tables::POTION_ALT_PROBS);
    extend_f32s(&mut out, &tables::POTION_TOTAL_PROBS);
    extend_into_u32(&mut out, &tables::DECK_OFFSET);
    extend_into_u32(&mut out, &tables::DECK_LEN);
    extend_into_u32(&mut out, &tables::CAT_TO_DECK_SLOT);
    extend_into_u32(&mut out, &tables::DECK_SLOT_TO_CAT);
    assert_eq!(out.len(), LUT_TABLES_BYTE_LEN);
    out
}

/// Read-only GPU storage buffer and `@group(0) @binding(0)` bind group holding
/// all constant lookup tables uploaded once at device initialization.
pub struct GpuLutBuffers {
    pub buffer: wgpu::Buffer,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
}

impl GpuLutBuffers {
    /// Uploads all `flat_gpu_luts` and `flat_tables` tables once to a read-only
    /// `var<storage, read>` GPU buffer (`std430`, matching #44 lock #4).
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let bytes = pack_lut_tables_bytes();
        let buffer = create_storage_init_bytes(device, "shpd-lut-tables", &bytes, true);
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-lut-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shpd-lut-bg"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            buffer,
            bind_group_layout,
            bind_group,
        }
    }
}

const fn align_buffer_size(bytes: u64) -> u64 {
    let clamped = if bytes < 16 { 16 } else { bytes };
    clamped.next_multiple_of(4)
}

/// Creates a storage buffer initialized with raw bytes via `mapped_at_creation`.
///
/// # Panics
/// Panics if mapping the newly created buffer fails.
#[must_use]
pub fn create_storage_init_bytes(
    device: &wgpu::Device,
    label: &str,
    bytes: &[u8],
    read_only: bool,
) -> wgpu::Buffer {
    let usage = if read_only {
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST
    } else {
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST
    };
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: align_buffer_size(bytes.len() as u64),
        usage,
        mapped_at_creation: true,
    });
    if !bytes.is_empty() {
        let mut view = buffer
            .slice(0..bytes.len() as u64)
            .get_mapped_range_mut()
            .expect("mapped_at_creation buffer slice must be mappable");
        view.copy_from_slice(bytes);
    }
    buffer.unmap();
    buffer
}

/// Creates a GPU storage buffer initialized from a `Pod` slice (zero `unsafe`).
#[must_use]
pub fn create_storage_init<T: Pod>(
    device: &wgpu::Device,
    label: &str,
    data: &[T],
    read_only: bool,
) -> wgpu::Buffer {
    create_storage_init_bytes(device, label, bytemuck::cast_slice(data), read_only)
}

/// Creates a zeroed read-write GPU storage buffer (`STORAGE | COPY_SRC | COPY_DST`).
#[must_use]
pub fn create_storage_rw(device: &wgpu::Device, label: &str, byte_size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: align_buffer_size(byte_size),
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Creates a CPU-readable staging buffer (`MAP_READ | COPY_DST`) for readbacks.
#[must_use]
pub fn create_staging_readback(device: &wgpu::Device, label: &str, byte_size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: align_buffer_size(byte_size),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Reads `count` elements of `T: Pod` back from `src` through a caller-supplied
/// `MAP_READ | COPY_DST` staging buffer.
///
/// # Errors
/// Returns [`GpuError::BufferReadback`] on size overflow, poll error, or map error.
pub fn read_back_with_staging<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    src: &wgpu::Buffer,
    staging: &wgpu::Buffer,
    count: usize,
) -> Result<Vec<T>, GpuError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let byte_len = count
        .checked_mul(size_of::<T>())
        .ok_or_else(|| GpuError::BufferReadback("readback byte count overflow".into()))?;
    let copy_len = u64::try_from(byte_len)
        .map_err(|_| GpuError::BufferReadback("readback byte count exceeds u64".into()))?;
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("shpd-readback-copy"),
    });
    encoder.copy_buffer_to_buffer(src, 0, staging, 0, copy_len);
    queue.submit(Some(encoder.finish()));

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
    let result = bytemuck::cast_slice::<u8, T>(&view).to_vec();
    drop(view);
    staging.unmap();
    Ok(result)
}

/// Reads `count` elements of `T: Pod` back from a GPU storage buffer using a
/// temporary staging buffer.
///
/// # Errors
/// Propagates [`read_back_with_staging`] errors.
pub fn read_back_slice<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    src: &wgpu::Buffer,
    count: usize,
) -> Result<Vec<T>, GpuError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let byte_len = count
        .checked_mul(size_of::<T>())
        .ok_or_else(|| GpuError::BufferReadback("readback byte count overflow".into()))?;
    let staging = create_staging_readback(device, "shpd-readback-staging", byte_len as u64);
    read_back_with_staging(device, queue, src, &staging, count)
}
