//! Room-selection 24-bit threshold LUTs and generator deck metadata (re-exported by [`crate::flat_tables`]).

use crate::flat_tables::chances_thresh_24bit;
use crate::generator::FLOOR_SET_TIER_PROBABILITIES;
use crate::room::{ConnectionRoomKind, StandardRoomKind};
use crate::run::{GENERATOR_CATEGORIES, GENERATOR_CATEGORY_COUNT, GeneratorCategory};

/// Standard-room profile index (`0..7`) for regular/boss depths `1..=26`.
#[inline]
#[must_use]
pub const fn standard_room_profile_index(depth: u32) -> usize {
    match depth {
        1 => 0,
        2..=4 => 1,
        5 => 2,
        6..=10 => 3,
        11..=15 => 4,
        16..=20 => 5,
        _ => 6,
    }
}

/// Exact 24-bit thresholds for `create_standard_room` across the 7 depth profiles (15 active + 1 pad).
pub const STANDARD_ROOM_THRESH_24BIT: [[u32; 16]; 7] = [
    chances_thresh_24bit([
        16.0, 8.0, 8.0, 4.0, 4.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0,
    ]),
    chances_thresh_24bit([
        16.0, 8.0, 8.0, 4.0, 4.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
    ]),
    chances_thresh_24bit([
        16.0, 8.0, 8.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ]),
    chances_thresh_24bit([
        10.0, 10.0, 10.0, 5.0, 5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
    ]),
    chances_thresh_24bit([
        16.0, 8.0, 8.0, 4.0, 4.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
    ]),
    chances_thresh_24bit([
        10.0, 10.0, 10.0, 5.0, 5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
    ]),
    chances_thresh_24bit([
        10.0, 10.0, 10.0, 5.0, 5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
    ]),
];

const fn std_class_row(
    r0: StandardRoomKind,
    r1: StandardRoomKind,
    r2: StandardRoomKind,
    r3: StandardRoomKind,
    r4: StandardRoomKind,
) -> [u8; 16] {
    [
        r0 as u8,
        r1 as u8,
        r2 as u8,
        r3 as u8,
        r4 as u8,
        StandardRoomKind::Plants as u8,
        StandardRoomKind::Aquarium as u8,
        StandardRoomKind::Platform as u8,
        StandardRoomKind::Burned as u8,
        StandardRoomKind::Fissure as u8,
        StandardRoomKind::GrassyGrave as u8,
        StandardRoomKind::Striped as u8,
        StandardRoomKind::Study as u8,
        StandardRoomKind::SuspiciousChest as u8,
        StandardRoomKind::Minefield as u8,
        0,
    ]
}

/// [`StandardRoomKind`] ordinals paired with [`STANDARD_ROOM_THRESH_24BIT`].
pub const STANDARD_ROOM_CLASS_MAP: [[u8; 16]; 7] = [
    std_class_row(
        StandardRoomKind::SewerPipe,
        StandardRoomKind::Ring,
        StandardRoomKind::WaterBridge,
        StandardRoomKind::RegionDecoPatch,
        StandardRoomKind::CircleBasin,
    ),
    std_class_row(
        StandardRoomKind::SewerPipe,
        StandardRoomKind::Ring,
        StandardRoomKind::WaterBridge,
        StandardRoomKind::RegionDecoPatch,
        StandardRoomKind::CircleBasin,
    ),
    std_class_row(
        StandardRoomKind::SewerPipe,
        StandardRoomKind::Ring,
        StandardRoomKind::WaterBridge,
        StandardRoomKind::RegionDecoPatch,
        StandardRoomKind::CircleBasin,
    ),
    std_class_row(
        StandardRoomKind::RegionDecoLine,
        StandardRoomKind::Segmented,
        StandardRoomKind::Pillars,
        StandardRoomKind::ChasmBridge,
        StandardRoomKind::CellBlock,
    ),
    std_class_row(
        StandardRoomKind::Cave,
        StandardRoomKind::RegionDecoBridge,
        StandardRoomKind::CavesFissure,
        StandardRoomKind::CirclePit,
        StandardRoomKind::CircleWall,
    ),
    std_class_row(
        StandardRoomKind::Hallway,
        StandardRoomKind::LibraryHall,
        StandardRoomKind::LibraryRing,
        StandardRoomKind::Statues,
        StandardRoomKind::SegmentedLibrary,
    ),
    std_class_row(
        StandardRoomKind::Ruins,
        StandardRoomKind::RegionDecoPatch,
        StandardRoomKind::Chasm,
        StandardRoomKind::Skulls,
        StandardRoomKind::Ritual,
    ),
];

/// Exact 24-bit thresholds for `create_connection_room` (`0:D1-4, 1:D5|21, 2:D6-10, 3:D11-15, 4:D16-20, 5:D22-26`).
pub const CONNECTION_THRESH_24BIT: [[u32; 8]; 6] = [
    chances_thresh_24bit([20.0, 1.0, 0.0, 2.0, 2.0, 1.0, 0.0, 0.0]),
    chances_thresh_24bit([20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    chances_thresh_24bit([0.0, 0.0, 22.0, 3.0, 0.0, 0.0, 0.0, 0.0]),
    chances_thresh_24bit([12.0, 0.0, 0.0, 5.0, 5.0, 3.0, 0.0, 0.0]),
    chances_thresh_24bit([0.0, 0.0, 18.0, 3.0, 3.0, 1.0, 0.0, 0.0]),
    chances_thresh_24bit([15.0, 4.0, 0.0, 2.0, 3.0, 2.0, 0.0, 0.0]),
];

pub const CONNECTION_CLASS_MAP: [ConnectionRoomKind; 6] = [
    ConnectionRoomKind::Tunnel,
    ConnectionRoomKind::Bridge,
    ConnectionRoomKind::Perimeter,
    ConnectionRoomKind::Walkway,
    ConnectionRoomKind::RingTunnel,
    ConnectionRoomKind::RingBridge,
];

/// Exact 24-bit thresholds for `create_entrance_room` / `create_exit_room` (`0:[4,3,0,0]`, `1:[4,3,2,1]`).
pub const ENTRANCE_EXIT_THRESH_24BIT: [[u32; 4]; 2] = [
    chances_thresh_24bit([4.0, 3.0, 0.0, 0.0]),
    chances_thresh_24bit([4.0, 3.0, 2.0, 1.0]),
];

/// Exact 24-bit thresholds for `FLOOR_SET_TIER_PROBABILITIES` (5 tiers padded to 8).
pub const TIER_THRESH_24BIT: [[u32; 8]; 5] = {
    let mut out = [[0_u32; 8]; 5];
    let mut r = 0;
    while r < 5 {
        let p = FLOOR_SET_TIER_PROBABILITIES[r];
        out[r] = chances_thresh_24bit([p[0], p[1], p[2], p[3], p[4], 0.0, 0.0, 0.0]);
        r += 1;
    }
    out
};

/// Exact 24-bit thresholds for room-count & special-room draws (`[1,3,1],[1,1],[2,1],[1,4],[4,1],[6,3,1]`).
pub const ROOM_COUNT_THRESH_24BIT: [[u32; 4]; 6] = [
    chances_thresh_24bit([1.0, 3.0, 1.0, 0.0]),
    chances_thresh_24bit([1.0, 1.0, 0.0, 0.0]),
    chances_thresh_24bit([2.0, 1.0, 0.0, 0.0]),
    chances_thresh_24bit([1.0, 4.0, 0.0, 0.0]),
    chances_thresh_24bit([4.0, 1.0, 0.0, 0.0]),
    chances_thresh_24bit([6.0, 3.0, 1.0, 0.0]),
];

pub const SEEDED_DECK_COUNT: usize = 19;
pub const TOTAL_DECK_FLOATS: usize = 155;

/// Starting float offset in `FlatRunState::deck_probs` for each seeded deck slot `0..19` (`[19]=155`).
pub const DECK_OFFSET: [u16; 20] = [
    0, 17, 23, 30, 36, 43, 50, 54, 57, 60, 63, 66, 79, 91, 104, 107, 119, 131, 143, 155,
];
/// Float length of each seeded deck slot `0..19` (sum = `155`; `[19]=0`).
pub const DECK_LEN: [u8; 20] = [
    17, 6, 7, 6, 7, 7, 4, 3, 3, 3, 3, 13, 12, 13, 3, 12, 12, 12, 12, 0,
];
/// Maps `GeneratorCategory as usize` (`0..23`) to seeded deck slot `0..19` (`0xFF` = unseeded).
pub const CAT_TO_DECK_SLOT: [u8; 24] = [
    0, 0xFF, 1, 2, 3, 4, 5, 0xFF, 0xFF, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 0xFF, 0xFF,
];
/// Inverse of [`CAT_TO_DECK_SLOT`]: maps seeded deck slot `0..19` to `GeneratorCategory as u8`.
pub const DECK_SLOT_TO_CAT: [u8; 20] = [
    0, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 0xFF,
];

const fn build_cat_probs(mode: u8) -> [f32; 24] {
    let mut out = [0.0_f32; 24];
    let mut i = 0;
    while i < GENERATOR_CATEGORY_COUNT {
        let cat = GENERATOR_CATEGORIES[i];
        out[i] = match mode {
            0 => cat.first_probability() + cat.second_probability(),
            1 => cat.first_probability(),
            _ => cat.second_probability(),
        };
        i += 1;
    }
    out
}

pub const DEFAULT_CATEGORY_PROBS: [f32; 24] = build_cat_probs(0);
pub const FIRST_CATEGORY_PROBS: [f32; 24] = build_cat_probs(1);
pub const SECOND_CATEGORY_PROBS: [f32; 24] = build_cat_probs(2);

/// Concatenated primary probabilities for all 19 seeded decks (`155` active + 5 pad).
pub const PRIMARY_DECK_PROBS: [f32; 160] = {
    let mut out = [0.0_f32; 160];
    let mut slot = 0;
    while slot < SEEDED_DECK_COUNT {
        let cat = GENERATOR_CATEGORIES[DECK_SLOT_TO_CAT[slot] as usize];
        if let Some(src) = cat.primary_probabilities() {
            let off = DECK_OFFSET[slot] as usize;
            let mut k = 0;
            while k < src.len() {
                out[off + k] = src[k];
                k += 1;
            }
        }
        slot += 1;
    }
    out
};

pub const POTION_ALT_PROBS: [f32; 12] =
    [0.0, 3.0, 2.0, 2.0, 1.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0];
pub const SCROLL_ALT_PROBS: [f32; 12] = POTION_ALT_PROBS;
pub const POTION_TOTAL_PROBS: [f32; 12] =
    [0.0, 6.0, 4.0, 3.0, 3.0, 3.0, 2.0, 2.0, 2.0, 2.0, 2.0, 1.0];
pub const SCROLL_TOTAL_PROBS: [f32; 12] = POTION_TOTAL_PROBS;

const _: () = {
    let mut sum = 0_usize;
    let mut i = 0;
    while i < SEEDED_DECK_COUNT {
        assert!(DECK_OFFSET[i] as usize == sum);
        let cat = GENERATOR_CATEGORIES[DECK_SLOT_TO_CAT[i] as usize];
        assert!(CAT_TO_DECK_SLOT[cat as usize] as usize == i);
        let Some(p) = cat.primary_probabilities() else {
            panic!("expected seeded deck")
        };
        assert!(p.len() == DECK_LEN[i] as usize);
        sum += p.len();
        i += 1;
    }
    assert!(sum == TOTAL_DECK_FLOATS && DECK_OFFSET[SEEDED_DECK_COUNT] as usize == sum);
    assert!(CAT_TO_DECK_SLOT[GeneratorCategory::Gold as usize] == 0xFF);
};
