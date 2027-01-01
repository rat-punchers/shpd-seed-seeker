//! Standard room draw tables for both preflight and level generation.

use super::{
    ALL_STANDARD_KINDS, RandomStack, RoomKind, SizeCategory, StandardRoomKind,
    size_category_probabilities_for,
};

const STANDARD_ROOM_CLASSES: [StandardRoomKind; 35] = [
    StandardRoomKind::SewerPipe,
    StandardRoomKind::Ring,
    StandardRoomKind::WaterBridge,
    StandardRoomKind::RegionDecoPatch,
    StandardRoomKind::CircleBasin,
    StandardRoomKind::RegionDecoLine,
    StandardRoomKind::Segmented,
    StandardRoomKind::Pillars,
    StandardRoomKind::ChasmBridge,
    StandardRoomKind::CellBlock,
    StandardRoomKind::Cave,
    StandardRoomKind::RegionDecoBridge,
    StandardRoomKind::CavesFissure,
    StandardRoomKind::CirclePit,
    StandardRoomKind::CircleWall,
    StandardRoomKind::Hallway,
    StandardRoomKind::LibraryHall,
    StandardRoomKind::LibraryRing,
    StandardRoomKind::Statues,
    StandardRoomKind::SegmentedLibrary,
    StandardRoomKind::Ruins,
    StandardRoomKind::RegionDecoPatch,
    StandardRoomKind::Chasm,
    StandardRoomKind::Skulls,
    StandardRoomKind::Ritual,
    StandardRoomKind::Plants,
    StandardRoomKind::Aquarium,
    StandardRoomKind::Platform,
    StandardRoomKind::Burned,
    StandardRoomKind::Fissure,
    StandardRoomKind::GrassyGrave,
    StandardRoomKind::Striped,
    StandardRoomKind::Study,
    StandardRoomKind::SuspiciousChest,
    StandardRoomKind::Minefield,
];

struct DrawTable {
    slots: [StandardRoomKind; 50],
    total: f32,
}

// The 35 class weights are small nonnegative integers. Expand each positive
// weight into that many slots, in the same order as Random.chances.
const fn draw_table(depth: usize) -> DrawTable {
    let (start, weights) = match depth {
        1..=4 => (0, [16, 8, 8, 4, 4]),
        5 => (0, [16, 8, 8, 4, 0]),
        6..=10 => (5, [10, 10, 10, 5, 5]),
        11..=15 => (10, [16, 8, 8, 4, 4]),
        16..=20 => (15, [10, 10, 10, 5, 5]),
        21..=26 => (20, [10, 10, 10, 5, 5]),
        _ => panic!("invalid regular room depth"),
    };
    let extra = match depth {
        1 => [1, 0, 1, 0, 1, 0, 1, 1, 0, 0],
        5 => [0; 10],
        _ => [1; 10],
    };
    let mut slots = [StandardRoomKind::SewerPipe; 50];
    let mut total = 0_u8;
    let mut i = 0;
    while i < 15 {
        let (class, weight) = if i < 5 {
            (start + i, weights[i])
        } else {
            (25 + i - 5, extra[i - 5])
        };
        let end = total + weight;
        while total < end {
            slots[total as usize] = STANDARD_ROOM_CLASSES[class];
            total += 1;
        }
        i += 1;
    }
    DrawTable {
        slots,
        total: total as f32,
    }
}

static TABLES: [DrawTable; 26] = {
    let mut tables = [const { draw_table(1) }; 26];
    let mut i = 1;
    while i < tables.len() {
        tables[i] = draw_table(i + 1);
        i += 1;
    }
    tables
};

/// Keep Java's single-precision multiply before taking the integer part.
/// Each slot covers exactly the same half-open interval as the prefix scan.
#[inline]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn draw_standard_kind(depth: u32, rng: &mut RandomStack) -> StandardRoomKind {
    let table = &TABLES[depth as usize - 1];
    table.slots[(rng.float() * table.total) as usize]
}

// Truncating the weight vector to the remaining value only changes the
// total. Prefixes up to the last eligible category stay unchanged.
static SIZE_PREFIXES: [[f32; 3]; ALL_STANDARD_KINDS.len()] = {
    let mut table = [[0.0; 3]; ALL_STANDARD_KINDS.len()];
    let mut index = 0;
    while index < table.len() {
        let kind = RoomKind::Standard(ALL_STANDARD_KINDS[index]);
        let [a, b, c] = size_category_probabilities_for(kind);
        table[index] = [a, a + b, a + b + c];
        index += 1;
    }
    table
};

#[inline]
pub(crate) fn draw_standard_size(
    kind: StandardRoomKind,
    max_ordinal: usize,
    rng: &mut RandomStack,
) -> Option<SizeCategory> {
    // The constructor always makes one draw before setSizeCatForValue.
    // A candidate with no eligible size skips the second draw and retries.
    rng.float();
    let prefix = SIZE_PREFIXES[kind as usize];
    let total = prefix[max_ordinal.min(2)];
    if total <= 0.0 {
        return None;
    }
    let roll = rng.float() * total;
    let ordinal = usize::from(roll >= prefix[0]) + usize::from(roll >= prefix[1]);
    Some(SizeCategory::from_ordinal(ordinal))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard_room_probabilities(depth: u32) -> [f32; 35] {
        assert!((1..=26).contains(&depth), "regular depth must be 1..=26");
        let mut probabilities = [0.0; 35];
        match depth {
            1..=5 => probabilities[..5].copy_from_slice(&[16.0, 8.0, 8.0, 4.0, 4.0]),
            6..=10 => probabilities[5..10].copy_from_slice(&[10.0, 10.0, 10.0, 5.0, 5.0]),
            11..=15 => probabilities[10..15].copy_from_slice(&[16.0, 8.0, 8.0, 4.0, 4.0]),
            16..=20 => probabilities[15..20].copy_from_slice(&[10.0, 10.0, 10.0, 5.0, 5.0]),
            21..=26 => probabilities[20..25].copy_from_slice(&[10.0, 10.0, 10.0, 5.0, 5.0]),
            _ => unreachable!(),
        }
        match depth {
            1 => {
                probabilities[25..]
                    .copy_from_slice(&[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
            }
            2..=4 | 6..=26 => probabilities[25..].fill(1.0),
            5 => probabilities[4] = 0.0,
            _ => unreachable!(),
        }
        probabilities
    }

    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn table_matches_ordered_chances_at_each_slot_boundary() {
        for depth in 1..=26 {
            let weights = standard_room_probabilities(depth);
            let table = &TABLES[depth as usize - 1];
            let total = weights.iter().sum::<f32>();
            assert_eq!(total.to_bits(), table.total.to_bits());
            // Include the representable values immediately on either side
            // of each boundary, where rounding the product matters.
            for slot in 0..=total as u8 {
                let boundary = f32::from(slot) / total;
                for draw in [boundary.next_down(), boundary, boundary.next_up()] {
                    if !(0.0..1.0).contains(&draw) {
                        continue;
                    }
                    let scaled = draw * total;
                    let mut prefix = 0.0;
                    let index = weights
                        .iter()
                        .position(|weight| {
                            prefix += weight;
                            scaled < prefix
                        })
                        .unwrap();
                    assert_eq!(table.slots[scaled as usize], STANDARD_ROOM_CLASSES[index]);
                }
            }
        }
    }
}
