//! `Pod` structs shared with the WGSL kernels (`std430` layout), plus the room
//! and door records of the flat builder.
//!
//! `unsafe_code` is allowed only for `bytemuck`'s `Pod`/`Zeroable` derives;
//! there is no manual `unsafe` here.
#![allow(unsafe_code, clippy::pub_underscore_fields)]

#[path = "flat_jobs_preflight.rs"]
mod preflight;

use core::mem::{align_of as al, size_of as sz};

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

/// Fixed-size room metadata used by the flat builder (32 B).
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

const _: () = {
    assert!(sz::<U64LoHi>() == 8 && al::<U64LoHi>() == 8);
    assert!(sz::<FlatSeedBatchHeader>() == 32 && al::<FlatSeedBatchHeader>() == 16);
    assert!(sz::<FlatPreflightQuery>() == 256 && al::<FlatPreflightQuery>() == 16);
    assert!(sz::<FlatRoomMeta>() == 32 && al::<FlatRoomMeta>() == 16);
    assert!(sz::<FlatDoor>() == 16 && al::<FlatDoor>() == 16);
};
