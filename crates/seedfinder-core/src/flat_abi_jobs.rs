//! Stage-B GPU job descriptors (re-exported by [`crate::flat_abi`]).

use core::mem::{align_of, offset_of, size_of};

use bytemuck::{Pod, Zeroable};

use crate::flat_abi::U64LoHi;

#[path = "flat_jobs_cpu.rs"]
pub mod cpu;
#[cfg(test)]
#[path = "flat_jobs_tests.rs"]
mod tests;

#[allow(unused_imports)]
pub use cpu::{
    eval_preflight_batch_cpu, run_grid_builder_job_cpu, run_maze_job_cpu, run_patch_job_cpu,
};

/// Stage-B Imp Vault `GridBuilder` job input (128 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatGridBuilderJobIn {
    pub rng_in: U64LoHi,
    pub room_count: u32,
    pub entrance_idx: u32,
    pub exit_idx: u32,
    pub max_width: i32,
    pub max_height: i32,
    pub flags: u32,
    pub room_kinds_packed: [u32; 8],
    pub room_dims_packed: [u32; 16],
}

/// Stage-B Imp Vault `GridBuilder` job output (512 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatGridBuilderJobOut {
    pub rng_out: U64LoHi,
    pub status_flags: u32,
    pub placed_count: u32,
    pub occ_bitboard: U64LoHi,
    pub entry_xy: u32,
    pub failure_count: u32,
    pub bounds_packed: [[u32; 2]; 24],
    pub conn_masks: [u32; 24],
    pub conn_list_u32: [[u32; 2]; 24],
}

/// Stage-B `Patch::generate` cellular-automata job descriptor (544 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct FlatPatchJob {
    pub rng_in: U64LoHi,
    pub rng_out: U64LoHi,
    pub dims_packed: u32,
    pub fill: f32,
    pub fill_thresh_24bit: u32,
    pub params_status: u32,
    pub rows: [U64LoHi; 64],
}

/// Stage-B `Maze::getEmpty` job descriptor (256 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatMazeJob {
    pub rng_in: U64LoHi,
    pub rng_out: U64LoHi,
    pub width: i32,
    pub height: i32,
    pub status_flags: u32,
    pub _pad: u32,
    pub cols: [U64LoHi; 28],
}

const _: () = {
    assert!(size_of::<FlatGridBuilderJobIn>() == 128 && align_of::<FlatGridBuilderJobIn>() == 16);
    assert!(offset_of!(FlatGridBuilderJobIn, room_kinds_packed) == 32);
    assert!(offset_of!(FlatGridBuilderJobIn, room_dims_packed) == 64);

    assert!(size_of::<FlatGridBuilderJobOut>() == 512 && align_of::<FlatGridBuilderJobOut>() == 16);
    assert!(offset_of!(FlatGridBuilderJobOut, bounds_packed) == 32);
    assert!(offset_of!(FlatGridBuilderJobOut, conn_masks) == 224);
    assert!(offset_of!(FlatGridBuilderJobOut, conn_list_u32) == 320);

    assert!(size_of::<FlatPatchJob>() == 544 && align_of::<FlatPatchJob>() == 16);
    assert!(offset_of!(FlatPatchJob, dims_packed) == 16);
    assert!(offset_of!(FlatPatchJob, rows) == 32);

    assert!(size_of::<FlatMazeJob>() == 256 && align_of::<FlatMazeJob>() == 16);
    assert!(offset_of!(FlatMazeJob, width) == 16);
    assert!(offset_of!(FlatMazeJob, cols) == 32);
};
