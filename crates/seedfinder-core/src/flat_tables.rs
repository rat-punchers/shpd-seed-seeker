//! Single-source-of-truth constant tables for CPU Tier-1 and PR 3 GPU kernels.
//!
//! All 24-bit threshold LUTs match [`crate::rng::RandomStack::chances`] bit-for-bit
//! across all `16,777,216` outputs of `JavaRandom::next_bits(24)`.

#[path = "flat_tables_decks.rs"]
mod decks;
#[path = "flat_tables_flags.rs"]
mod flags;
#[path = "flat_tables_rooms.rs"]
mod rooms;
#[path = "flat_tables_traps.rs"]
mod traps;

pub use decks::*;
pub use flags::*;
pub use rooms::*;
pub use traps::*;

use crate::geometry::terrain;
use crate::room::StandardRoomKind;

/// Exact 24-bit cumulative thresholds for [`crate::rng::RandomStack::chances`].
///
/// For any 24-bit draw `u in 0..(1 << 24)`, the smallest index `i` with
/// `u < thresh[i]` equals `RandomStack::chances(&weights)`.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::manual_midpoint)]
pub const fn chances_thresh_24bit<const N: usize>(weights: [f32; N]) -> [u32; N] {
    let mut prefix = [0.0_f32; N];
    let mut sum = 0.0_f32;
    let mut i = 0;
    while i < N {
        let w = if weights[i] > 0.0 { weights[i] } else { 0.0 };
        sum += w;
        prefix[i] = sum;
        i += 1;
    }
    let mut out = [0_u32; N];
    if sum <= 0.0 {
        return out;
    }
    let mut j = 0;
    while j < N {
        let target = prefix[j];
        let mut lo = 0_u32;
        let mut hi = 1_u32 << 24;
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            let lhs = ((mid as f32) / 16_777_216.0_f32) * sum;
            if lhs < target {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        out[j] = lo;
        j += 1;
    }
    out
}

/// Static configuration for one regular main-dungeon region (0=Sewers..4=Halls).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionConfig {
    pub water_fill: f32,
    pub water_feeling_fill: f32,
    pub water_smoothness: u32,
    pub grass_fill: f32,
    pub grass_feeling_fill: f32,
    pub grass_smoothness: u32,
    pub std_room_base: u8,
    pub std_room_max: u8,
    pub std_room_count_lut: u8,
    pub spec_room_base: u8,
    pub spec_room_max: u8,
    pub spec_room_count_lut: u8,
    pub trap_offset_d1: u8,
    pub trap_len_d1: u8,
    pub trap_offset: u8,
    pub trap_len: u8,
    pub prequeued_torches: u8,
    pub transition_rooms: [StandardRoomKind; 4],
}

/// Unified table replacing the five per-region configuration modules.
pub const REGION_CONFIGS: [RegionConfig; 5] = [
    RegionConfig {
        water_fill: 0.30,
        water_feeling_fill: 0.85,
        water_smoothness: 5,
        grass_fill: 0.20,
        grass_feeling_fill: 0.80,
        grass_smoothness: 4,
        std_room_base: 4,
        std_room_max: 6,
        std_room_count_lut: 0,
        spec_room_base: 1,
        spec_room_max: 2,
        spec_room_count_lut: 3,
        trap_offset_d1: 0,
        trap_len_d1: 1,
        trap_offset: 1,
        trap_len: 11,
        prequeued_torches: 0,
        transition_rooms: [
            StandardRoomKind::WaterBridge,
            StandardRoomKind::RegionDecoPatch,
            StandardRoomKind::Ring,
            StandardRoomKind::CircleBasin,
        ],
    },
    RegionConfig {
        water_fill: 0.30,
        water_feeling_fill: 0.90,
        water_smoothness: 4,
        grass_fill: 0.20,
        grass_feeling_fill: 0.80,
        grass_smoothness: 3,
        std_room_base: 5,
        std_room_max: 6,
        std_room_count_lut: 1,
        spec_room_base: 1,
        spec_room_max: 3,
        spec_room_count_lut: 0,
        trap_offset_d1: 12,
        trap_len_d1: 14,
        trap_offset: 12,
        trap_len: 14,
        prequeued_torches: 0,
        transition_rooms: [
            StandardRoomKind::RegionDecoLine,
            StandardRoomKind::ChasmBridge,
            StandardRoomKind::Pillars,
            StandardRoomKind::CellBlock,
        ],
    },
    RegionConfig {
        water_fill: 0.30,
        water_feeling_fill: 0.85,
        water_smoothness: 6,
        grass_fill: 0.15,
        grass_feeling_fill: 0.65,
        grass_smoothness: 3,
        std_room_base: 6,
        std_room_max: 7,
        std_room_count_lut: 2,
        spec_room_base: 2,
        spec_room_max: 3,
        spec_room_count_lut: 4,
        trap_offset_d1: 26,
        trap_len_d1: 14,
        trap_offset: 26,
        trap_len: 14,
        prequeued_torches: 0,
        transition_rooms: [
            StandardRoomKind::Cave,
            StandardRoomKind::RegionDecoBridge,
            StandardRoomKind::CavesFissure,
            StandardRoomKind::CircleWall,
        ],
    },
    RegionConfig {
        water_fill: 0.30,
        water_feeling_fill: 0.90,
        water_smoothness: 4,
        grass_fill: 0.20,
        grass_feeling_fill: 0.80,
        grass_smoothness: 3,
        std_room_base: 6,
        std_room_max: 8,
        std_room_count_lut: 0,
        spec_room_base: 2,
        spec_room_max: 3,
        spec_room_count_lut: 2,
        trap_offset_d1: 40,
        trap_len_d1: 17,
        trap_offset: 40,
        trap_len: 17,
        prequeued_torches: 0,
        transition_rooms: [
            StandardRoomKind::Hallway,
            StandardRoomKind::Statues,
            StandardRoomKind::LibraryHall,
            StandardRoomKind::LibraryRing,
        ],
    },
    RegionConfig {
        water_fill: 0.15,
        water_feeling_fill: 0.70,
        water_smoothness: 6,
        grass_fill: 0.10,
        grass_feeling_fill: 0.65,
        grass_smoothness: 3,
        std_room_base: 8,
        std_room_max: 9,
        std_room_count_lut: 2,
        spec_room_base: 2,
        spec_room_max: 3,
        spec_room_count_lut: 1,
        trap_offset_d1: 57,
        trap_len_d1: 18,
        trap_offset: 57,
        trap_len: 18,
        prequeued_torches: 2,
        transition_rooms: [
            StandardRoomKind::RegionDecoPatch,
            StandardRoomKind::Ruins,
            StandardRoomKind::Chasm,
            StandardRoomKind::Ritual,
        ],
    },
];

/// Terrain flag bitmask for terrain IDs `0..40` (160 B, 16B-aligned).
#[allow(clippy::cast_sign_loss)]
pub const TERRAIN_FLAGS_U32: [u32; 40] = {
    let mut out = [0_u32; 40];
    let mut i = 0;
    while i < 40 {
        out[i] = terrain::FLAGS[i] as u32;
        i += 1;
    }
    out
};
