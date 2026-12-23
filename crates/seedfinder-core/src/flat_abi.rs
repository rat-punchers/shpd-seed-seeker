//! Shared WGSL-ready (`std430`) Pod ABI structs for CPU Tier-1 and PR 3 GPU kernels.
//!
//! This is the ONLY file in `shpd-seedfinder-core` with `#[allow(unsafe_code)]`,
//! scoped strictly to `bytemuck`'s `Pod`/`Zeroable` derive macros (zero manual `unsafe`).
#![allow(unsafe_code, clippy::pub_underscore_fields)]

#[path = "flat_abi_jobs.rs"]
mod jobs;

pub use jobs::{FlatGridBuilderJobIn, FlatGridBuilderJobOut, FlatMazeJob, FlatPatchJob};

use core::mem::{align_of as al, offset_of as off, size_of as sz};

use bytemuck::{Pod, Zeroable};

const _: () = assert!(cfg!(target_endian = "little"));

/// Little-endian 64-bit value split into two `u32` words (WGSL `vec2<u32>`).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Pod, Zeroable)]
pub struct U64LoHi {
    pub lo: u32,
    pub hi: u32,
}

impl U64LoHi {
    pub const ZERO: Self = Self { lo: 0, hi: 0 };
    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn from_u64(v: u64) -> Self {
        Self {
            lo: v as u32,
            hi: (v >> 32) as u32,
        }
    }
    #[inline]
    #[must_use]
    pub const fn to_u64(self) -> u64 {
        (self.lo as u64) | ((self.hi as u64) << 32)
    }
    #[inline]
    #[must_use]
    pub const fn from_i64(v: i64) -> Self {
        Self::from_u64(v.cast_unsigned())
    }
    #[inline]
    #[must_use]
    pub const fn to_i64(self) -> i64 {
        self.to_u64().cast_signed()
    }
}

/// Batch header describing a contiguous seed range (32 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatSeedBatchHeader {
    pub start_seed: U64LoHi,
    pub count: u32,
    pub challenges: u32,
    pub max_depth: u32,
    pub flags: u32,
    pub _pad: [u32; 2],
}

impl FlatSeedBatchHeader {
    /// Describes the `count` seeds from `start_seed` on. `vault` also rolls the Imp vault.
    #[must_use]
    pub const fn new(
        start_seed: u64,
        count: u32,
        challenges: u32,
        max_depth: u32,
        vault: bool,
    ) -> Self {
        Self {
            start_seed: U64LoHi::from_u64(start_seed),
            count,
            challenges,
            max_depth,
            flags: if vault { Self::FLAG_GENERATE_VAULT } else { 0 },
            _pad: [0; 2],
        }
    }
}

/// Pre-compiled query bitmasks for Stage-A preflight pruning (256 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Pod, Zeroable)]
pub struct FlatPreflightQuery {
    pub flags: u32,
    pub max_depth: u32,
    pub challenges: u32,
    pub trinket_offer_mask: u32,
    pub trinket_transmute_mask: u32,
    pub trinket_selected_id: u32,
    pub trinket_transmute_limit: u32,
    pub ring_req_mask: u32,
    pub artifact_req_mask: u32,
    pub wand_req_mask: u32,
    pub armor_req_mask: u32,
    pub weapon_req_mask: [u32; 2],
    pub scroll_req_mask: u32,
    pub potion_req_mask: u32,
    pub quest_req_packed: u32,
    pub vault_item_mask: [u32; 4],
    pub vault_tier_min_upg: [u32; 4],
    pub vault_effect_mask: [u32; 2],
    pub vault_slot_count: u32,
    pub floor_req_count: u32,
    pub depth_bounds: [u32; 4],
    pub vault_slot_masks: [[u32; 4]; 4],
    pub floor_feeling_masks: [u32; 8],
    pub reserved: [u32; 8],
}

/// Complete cross-floor persistent run state (1,312 B, `std430` 16B-aligned).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct FlatRunState {
    pub dungeon_seed: U64LoHi,
    pub depth_seed_lcg: U64LoHi,
    pub challenges: u32,
    pub run_flags: u32,
    pub trinket_state: u32,
    pub progress_state: u32,
    pub limited_counts: u32,
    pub limited_flags: u32,
    pub shop_bag_hourglass: u32,
    pub shop_bag_savings: [i32; 4],
    pub _pad_drops_shop: u32,
    pub run_specials: [u32; 5],
    pub special_meta: u32,
    pub region_secrets: [u32; 2],
    pub run_secrets: [u32; 3],
    pub ring_gems: [u32; 3],
    pub _pad_rooms: [u32; 2],
    pub ghost: [u32; 6],
    pub wandmaker: [u32; 6],
    pub blacksmith: [u32; 12],
    pub imp: [u32; 14],
    pub _pad_quests: [u32; 2],
    pub gen_flags: u32,
    pub _pad_gen: [u32; 3],
    pub category_probs: [f32; 24],
    pub cat_seeds: [U64LoHi; 20],
    pub cat_dropped: [u32; 20],
    pub deck_probs: [f32; 160],
    pub artifact_dropped_per_depth: [u32; 8],
}

/// Fixed-size room metadata inside [`FlatBuilderGraph`] (32 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatRoomMeta {
    pub bounds: [i32; 4],
    pub kind_cat_flags: u32,
    pub dims_packed: u32,
    pub dist_price_nb_conn: u32,
    pub aux_index: u32,
}

/// Single-copy shared door edge record (`r0:8 | r1:8 | door_type:8 | flags:8`, 16 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatDoor {
    pub x: i32,
    pub y: i32,
    pub rooms_packed: u32,
    pub _pad: u32,
}

/// Regular-level builder graph handoff (3,888 B; #44 lock #3: `conn_list_u32` stores `nb_id: u8`).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct FlatBuilderGraph {
    pub rng_state: U64LoHi,
    pub depth: u32,
    pub room_count: u32,
    pub builder_kind: u32,
    pub curve_intensity: f32,
    pub curve_offset: f32,
    pub status_flags: u32,
    pub rooms: [FlatRoomMeta; 48],
    pub nb_mask: [U64LoHi; 48],
    pub conn_mask: [U64LoHi; 48],
    pub nb_list_u32: [[u32; 4]; 48],
    pub conn_list_u32: [[u32; 4]; 48],
    pub edge_header: [u32; 4],
}

/// Complete per-floor flat scratchpad (9,408 B; #44 lock #2: 512 B aux block with `aux_meta`).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatFloorScratch {
    pub width: i32,
    pub height: i32,
    pub depth: u32,
    pub feeling: u32,
    pub entrance_cell: u32,
    pub exit_cell: u32,
    pub floor_flags: u32,
    pub _pad_hdr: u32,
    pub map_u32: [u32; 1024],
    pub empty_rows: [U64LoHi; 64],
    pub passable_rows: [U64LoHi; 64],
    pub solid_rows: [U64LoHi; 64],
    pub open_space_rows: [U64LoHi; 64],
    pub heap_rows: [U64LoHi; 64],
    pub mob_rows: [U64LoHi; 64],
    pub trap_rows: [U64LoHi; 64],
    pub destructive_trap_rows: [U64LoHi; 64],
    pub plant_rows: [U64LoHi; 64],
    pub entrance_los_17x17: [u32; 20],
    pub entrance_excl_17x17: [u32; 20],
    pub bridge_rects: [[i32; 4]; 8],
    pub primary_heap_cells: [u32; 16],
    pub aux_meta: [u32; 16],
    pub patch_rows_scratch: [U64LoHi; 32],
}

/// Compact world-item output record (16 B).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatWorldItem {
    pub item_upg_depth: u32,
    pub src_eff_flags_grp: u32,
    pub scenario_mask: U64LoHi,
}

/// Complete searchable world output buffer (4,544 B; #44 lock #1: `ring_gems: [u32; 4]`).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Pod, Zeroable)]
pub struct FlatWorldOut {
    pub seed: U64LoHi,
    pub item_count: u32,
    pub status_flags: u32,
    pub feelings_packed: [u32; 8],
    pub floor_rooms: [[u32; 4]; 20],
    pub quests_summary: [u32; 4],
    pub ring_gems: [u32; 4],
    pub initial_artifact_seed: U64LoHi,
    pub artifact_dropped_count: u32,
    pub _pad_hdr: u32,
    pub artifact_dropped: [u32; 8],
    pub items: [FlatWorldItem; 256],
}

const _: () = {
    assert!(sz::<U64LoHi>() == 8 && al::<U64LoHi>() == 8);
    assert!(sz::<FlatSeedBatchHeader>() == 32 && al::<FlatSeedBatchHeader>() == 16);
    assert!(sz::<FlatPreflightQuery>() == 256 && al::<FlatPreflightQuery>() == 16);
    assert!(sz::<FlatRunState>() == 1_312 && al::<FlatRunState>() == 16);
    assert!(off!(FlatRunState, limited_counts) == 32 && off!(FlatRunState, run_specials) == 64);
    assert!(off!(FlatRunState, ghost) == 128 && off!(FlatRunState, gen_flags) == 288);
    assert!(off!(FlatRunState, cat_seeds) == 400 && off!(FlatRunState, deck_probs) == 640);
    assert!(off!(FlatRunState, artifact_dropped_per_depth) == 1_280);
    assert!(sz::<FlatRoomMeta>() == 32 && al::<FlatRoomMeta>() == 16);
    assert!(sz::<FlatDoor>() == 16 && al::<FlatDoor>() == 16);
    assert!(sz::<FlatBuilderGraph>() == 3_888 && al::<FlatBuilderGraph>() == 16);
    assert!(off!(FlatBuilderGraph, rooms) == 32 && off!(FlatBuilderGraph, nb_mask) == 1_568);
    assert!(
        off!(FlatBuilderGraph, conn_mask) == 1_952 && off!(FlatBuilderGraph, nb_list_u32) == 2_336
    );
    assert!(
        off!(FlatBuilderGraph, conn_list_u32) == 3_104
            && off!(FlatBuilderGraph, edge_header) == 3_872
    );
    assert!(sz::<FlatFloorScratch>() == 9_408 && al::<FlatFloorScratch>() == 16);
    assert!(off!(FlatFloorScratch, map_u32) == 32 && off!(FlatFloorScratch, empty_rows) == 4_128);
    assert!(
        off!(FlatFloorScratch, heap_rows) == 6_176 && off!(FlatFloorScratch, mob_rows) == 6_688
    );
    assert!(
        off!(FlatFloorScratch, entrance_los_17x17) == 8_736
            && off!(FlatFloorScratch, bridge_rects) == 8_896
    );
    assert!(
        off!(FlatFloorScratch, aux_meta) == 9_088
            && off!(FlatFloorScratch, patch_rows_scratch) == 9_152
    );
    assert!(sz::<FlatWorldItem>() == 16 && al::<FlatWorldItem>() == 16);
    assert!(sz::<FlatWorldOut>() == 4_544 && al::<FlatWorldOut>() == 16);
    assert!(
        off!(FlatWorldOut, ring_gems) == 384 && off!(FlatWorldOut, initial_artifact_seed) == 400
    );
    assert!(off!(FlatWorldOut, artifact_dropped) == 416 && off!(FlatWorldOut, items) == 448);
};
