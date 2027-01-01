//! Persistent special- and secret-room queue behavior for regular floors.
//!
//! These queues are initialized under the run seed, then mutated under each
//! floor's generator, so they must be replayed in ascending floor order.

use crate::level_prelude::LimitedDrops;
use crate::rng::RandomStack;
use crate::run::{
    ConsumableSpecialRoom as C, EquipmentSpecialRoom as E, SecretRoomKind, SpecialRoomKind,
    SpecialRoomState,
};

/// A concrete result of `SpecialRoom.createRoom()`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SelectedSpecialRoom {
    Scheduled(SpecialRoomKind),
    Laboratory,
    Pit,
}

const LAB_CODE: u8 = 19;
const PIT_CODE: u8 = 20;
const WEAK_CODE: u8 = E::WeakFloor as u8;
const CRYSTAL_MASK: u32 = (1 << E::CrystalVault as u8)
    | (1 << E::CrystalChoice as u8)
    | (1 << (9 + C::CrystalPath as u8))
    | (1 << PIT_CODE);
const POTION_MASK: u32 = (1 << E::Pool as u8)
    | (1 << E::Sentry as u8)
    | (1 << (9 + C::Storage as u8))
    | (1 << (9 + C::ToxicGas as u8))
    | (1 << (9 + C::MagicalFire as u8))
    | (1 << (9 + C::Traps as u8));
const FLAG_CRYSTAL: u8 = 1 << 0;
const FLAG_POTION: u8 = 1 << 1;
const FLAG_WEAK: u8 = 1 << 2;

#[inline]
const fn special_code(kind: SpecialRoomKind) -> u8 {
    match kind {
        SpecialRoomKind::Equipment(room) => room as u8,
        SpecialRoomKind::Consumable(room) => 9 + room as u8,
    }
}

#[inline]
const fn room_code(room: SelectedSpecialRoom) -> u8 {
    match room {
        SelectedSpecialRoom::Scheduled(kind) => special_code(kind),
        SelectedSpecialRoom::Laboratory => LAB_CODE,
        SelectedSpecialRoom::Pit => PIT_CODE,
    }
}

/// Mutable copy of `SpecialRoom.floorSpecials` for one regular floor.
#[derive(Clone, Debug)]
pub struct FloorSpecialDeck {
    rooms: [SelectedSpecialRoom; 20],
    start: u8,
    len: u8,
    flags: u8,
}

impl PartialEq for FloorSpecialDeck {
    fn eq(&self, other: &Self) -> bool {
        self.rooms() == other.rooms()
    }
}

impl Eq for FloorSpecialDeck {}

impl FloorSpecialDeck {
    #[must_use]
    pub fn rooms(&self) -> &[SelectedSpecialRoom] {
        &self.rooms[usize::from(self.start)..usize::from(self.len)]
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.start == self.len
    }

    #[inline]
    fn remove_by_mask(&mut self, mask: u32) {
        let start = usize::from(self.start);
        let mut write = start;
        for read in start..usize::from(self.len) {
            let room = self.rooms[read];
            if (mask & (1_u32 << room_code(room))) == 0 {
                self.rooms[write] = room;
                write += 1;
            }
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            self.len = write as u8;
        }
    }

    #[inline]
    fn pop_at(&mut self, rel_index: usize) {
        let start = usize::from(self.start);
        if rel_index > 0 {
            self.rooms.copy_within(start..start + rel_index, start + 1);
        }
        self.start += 1;
    }
}

/// Mirrors `SpecialRoom.initForFloor`, including the laboratory-needed draw
/// and immediate limited-drop counter mutation.
pub fn begin_special_floor(
    state: &SpecialRoomState,
    limited_drops: &mut LimitedDrops,
    depth: i32,
    random: &mut RandomStack,
) -> FloorSpecialDeck {
    let mut rooms = [SelectedSpecialRoom::Laboratory; 20];
    let lab = limited_drops.laboratory_needed(depth, random);
    if lab {
        limited_drops.record_laboratory();
    }
    for (slot, &kind) in rooms[1..20].iter_mut().zip(&state.run_specials) {
        *slot = SelectedSpecialRoom::Scheduled(kind);
    }
    FloorSpecialDeck {
        rooms,
        start: u8::from(!lab),
        len: 20,
        flags: 0,
    }
}

/// Mirrors one call to `SpecialRoom.createRoom` and mutates both queues.
///
/// # Panics
/// Panics only if a caller asks for more special rooms than the deck supplies.
pub fn select_special_room(
    state: &mut SpecialRoomState,
    floor: &mut FloorSpecialDeck,
    depth: i32,
    random: &mut RandomStack,
) -> SelectedSpecialRoom {
    if state.pit_needed_depth == depth {
        state.pit_needed_depth = -1;
        if (floor.flags & FLAG_CRYSTAL) == 0 {
            floor.flags |= FLAG_CRYSTAL;
            floor.remove_by_mask(CRYSTAL_MASK);
        }
        return SelectedSpecialRoom::Pit;
    }

    let start = usize::from(floor.start);
    if start < usize::from(floor.len) && floor.rooms[start] == SelectedSpecialRoom::Laboratory {
        floor.start += 1;
        return SelectedSpecialRoom::Laboratory;
    }

    if is_boss_depth(depth + 1) && (floor.flags & FLAG_WEAK) == 0 {
        floor.flags |= FLAG_WEAK;
        floor.remove_by_mask(1_u32 << WEAK_CODE);
    }

    let mut index = random
        .chances(&[6.0, 3.0, 1.0])
        .expect("the special-room selection weights are positive");
    let count = usize::from(floor.len - floor.start);
    while index >= count {
        index -= 1;
    }
    let selected = floor.rooms[usize::from(floor.start) + index];
    let SelectedSpecialRoom::Scheduled(kind) = selected else {
        floor.pop_at(index);
        return selected;
    };
    let code = special_code(kind);
    if code == WEAK_CODE {
        state.pit_needed_depth = depth + 1;
        floor.flags |= FLAG_WEAK;
    }
    let bit = 1_u32 << code;
    if (CRYSTAL_MASK & bit) != 0 {
        floor.flags |= FLAG_CRYSTAL;
        floor.remove_by_mask(CRYSTAL_MASK);
    } else if (POTION_MASK & bit) != 0 {
        floor.flags |= FLAG_POTION;
        floor.remove_by_mask(POTION_MASK);
    } else {
        floor.pop_at(index);
        debug_assert!(!floor.rooms().contains(&selected));
    }
    if let Some(pos) = state.run_specials.iter().position(|&room| room == kind) {
        state.run_specials.copy_within(pos + 1..19, pos);
        state.run_specials[18] = kind;
    }
    selected
}

/// Mirrors `SpecialRoom.resetPitRoom`.
pub fn reset_pit_room(state: &mut SpecialRoomState, depth: i32) {
    if state.pit_needed_depth == depth {
        state.pit_needed_depth = -1;
    }
}

/// Returns and removes this floor's secret-room budget exactly as
/// `SecretRoom.secretsForFloor` does.
///
/// # Panics
/// Panics outside the canonical main-dungeon depth range 1..=24.
#[allow(clippy::cast_precision_loss)]
pub fn secrets_for_floor(
    region_secrets: &mut [i32; 5],
    depth: i32,
    random: &mut RandomStack,
) -> i32 {
    if depth == 1 {
        return 0;
    }
    let region = usize::try_from(depth / 5).expect("regular depths are non-negative");
    let floors_left = 5 - (depth % 5);
    let secrets = if floors_left == 0 {
        region_secrets[region] as f32
    } else {
        let divided = region_secrets[region] as f32 / floors_left as f32;
        if random.float() < divided % 1.0 {
            divided.ceil()
        } else {
            divided.floor()
        }
    };
    #[allow(clippy::cast_possible_truncation)]
    let selected = secrets as i32;
    region_secrets[region] -= selected;
    selected
}

/// Mirrors `SecretRoom.createRoom`, including queue rotation.
pub fn select_secret_room(
    run_secrets: &mut [SecretRoomKind; 12],
    random: &mut RandomStack,
) -> SecretRoomKind {
    let index = random.chances(&[6.0, 3.0, 1.0]).unwrap_or_default();
    let selected = run_secrets[index];
    run_secrets.copy_within(index + 1..12, index);
    run_secrets[11] = selected;
    selected
}

#[must_use]
pub const fn is_boss_depth(depth: i32) -> bool {
    matches!(depth, 5 | 10 | 15 | 20 | 25)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_pit_and_secret_queue_basics() {
        let mut s = crate::run::initialize_run(0);
        let mut lim = LimitedDrops::default();
        let mut r = RandomStack::with_base_seed(123);
        let mut fl = begin_special_floor(&s.special_rooms, &mut lim, 4, &mut r);
        assert_eq!(fl.rooms()[0], SelectedSpecialRoom::Laboratory);
        let got = select_special_room(&mut s.special_rooms, &mut fl, 4, &mut r);
        assert_eq!(got, SelectedSpecialRoom::Laboratory);
        assert_eq!(lim.laboratory_rooms, 1);

        s.special_rooms.pit_needed_depth = 7;
        let mut f2 = begin_special_floor(&s.special_rooms, &mut lim, 7, &mut r);
        let pit = select_special_room(&mut s.special_rooms, &mut f2, 7, &mut r);
        assert_eq!(pit, SelectedSpecialRoom::Pit);
        s.special_rooms.pit_needed_depth = 8;
        reset_pit_room(&mut s.special_rooms, 8);
        assert_eq!(s.special_rooms.pit_needed_depth, -1);

        let mut counts = [2, 2, 3, 2, 3];
        assert_eq!(secrets_for_floor(&mut counts, 1, &mut r), 0);
        let sec = select_secret_room(&mut s.secret_rooms.run_secrets, &mut r);
        assert_eq!(s.secret_rooms.run_secrets[11], sec);
    }
}
