//! Zero-allocation Tier-1 adapter for [`crate::regular_items::RegularItemPlacement`].
//!
//! Uses a pooled `Vec<FlatPlacementHeap>` (4 bytes/heap) on `Tier1Pool` and
//! `Level::bits` directly, avoiding per-floor heap allocations while matching
//! [`crate::regular_placement::PaintedRegularPlacement`] bit-for-bit.

use crate::geometry::{Point, terrain};
use crate::level::{HeapKind, Level};
use crate::regular_items::{
    DropCellKind, RegularHeapKind, RegularItem, RegularItemPlacement, RegularMimicKind,
};
use crate::regular_placement::RoomPlacementRules;
use crate::rng::RandomStack;
use crate::room::{QuestRoomKind, Room, RoomId, RoomKind};
use crate::vault_rooms::SmallList;

const KIND_HEAP: u8 = 0;
const KIND_CHEST: u8 = 1;
const KIND_LOCKED_CHEST: u8 = 2;
const KIND_SKELETON: u8 = 3;
const KIND_TOMB: u8 = 4;

/// Compact 4-byte heap record stored in `Tier1Pool::placement_heaps`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FlatPlacementHeap {
    cell: u16,
    kind: u8,
}

/// Zero-alloc Tier-1 [`RegularItemPlacement`] implementation.
pub(crate) struct FlatRegularPlacement<'a, R: RoomPlacementRules> {
    level: &'a mut Level,
    rooms: &'a [Room],
    rules: &'a mut R,
    heaps: &'a mut Vec<FlatPlacementHeap>,
    entrance: RoomId,
    exit_cell: usize,
    std_mask: u64,
    spec_mask: u64,
    special_room_mask: u64,
}

impl<'a, R: RoomPlacementRules> FlatRegularPlacement<'a, R> {
    #[must_use]
    pub(crate) fn new(
        level: &'a mut Level,
        rooms: &'a [Room],
        rules: &'a mut R,
        heaps: &'a mut Vec<FlatPlacementHeap>,
    ) -> Self {
        debug_assert!(level.bits.active && rooms.len() <= 64 && level.len() <= 65_535);
        debug_assert_eq!(level.room_order.len(), rooms.len());
        if !level.bits.terrain_built {
            level.bits.build_terrain_flags(&level.map);
        }

        let (mut entrance, mut std_mask, mut spec_mask, mut special_room_mask) = (0, 0, 0, 0);
        for (idx, room) in rooms.iter().enumerate() {
            let bit = 1_u64 << idx;
            if room.is_entrance() {
                entrance = idx;
            }
            match room.kind {
                RoomKind::Entrance(_)
                | RoomKind::Exit(_)
                | RoomKind::Standard(_)
                | RoomKind::Quest(QuestRoomKind::RitualSite | QuestRoomKind::Blacksmith) => {
                    std_mask |= bit;
                }
                RoomKind::Special(_) => {
                    spec_mask |= bit;
                    special_room_mask |= bit;
                }
                RoomKind::Secret(_) | RoomKind::Quest(_) => spec_mask |= bit,
                RoomKind::Connection(_) => {}
            }
        }
        heaps.clear();
        for i in 0..level.heaps.len() {
            let (cell, hk) = (level.heaps[i].cell, level.heaps[i].kind);
            let kind = match hk {
                HeapKind::Heap => KIND_HEAP,
                HeapKind::Chest => KIND_CHEST,
                HeapKind::Tomb => KIND_TOMB,
            };
            heaps.push(FlatPlacementHeap {
                cell: u16::try_from(cell).expect("u16"),
                kind,
            });
            level.mark_heap(cell);
        }
        for i in 0..level.mobs.len() {
            level.mark_mob(level.mobs[i].cell());
        }
        let exit_cell = level.exit().unwrap_or(0);
        Self {
            level,
            rooms,
            rules,
            heaps,
            entrance,
            exit_cell,
            std_mask,
            spec_mask,
            special_room_mask,
        }
    }

    #[inline]
    fn select_room(&mut self, random: &mut RandomStack, kind: DropCellKind) -> Option<RoomId> {
        random.shuffle_list(&mut self.level.room_order);
        let mask = match kind {
            DropCellKind::StandardRoom => self.std_mask,
            DropCellKind::SpecialRoom => self.spec_mask,
        };
        self.level
            .room_order
            .iter()
            .copied()
            .find(|&r| (mask & (1_u64 << r)) != 0)
    }

    #[inline]
    fn is_valid_cell(&mut self, room_id: RoomId, point: Point, cell: usize) -> bool {
        if !self.level.bits.is_passable(cell)
            || self.level.bits.is_solid(cell)
            || self.exit_cell == cell
            || self.level.has_heap(cell)
        {
            return false;
        }
        let room = &self.rooms[room_id];
        if !room.inside(point)
            || !self
                .rules
                .can_place_item(room_id, room, point, cell, self.level)
            || self.level.has_mob(cell)
        {
            return false;
        }
        if self.rules.use_canonical_destructive_trap_bits() {
            !self.level.has_destructive_trap(cell)
        } else if self.level.has_trap(cell) {
            self.level
                .traps
                .iter()
                .find(|t| t.cell == cell)
                .is_none_or(|t| !self.rules.trap_destroys_items(t, cell, self.level))
        } else {
            true
        }
    }
}

impl<R: RoomPlacementRules> RegularItemPlacement for FlatRegularPlacement<'_, R> {
    type HeapHandle = u16;

    #[inline]
    fn fresh_journal(&self) -> bool {
        self.level.journal.is_fresh()
    }

    fn ebony_mimic_cell(&mut self, random: &mut RandomStack) -> i32 {
        let mut cands: SmallList<u16, 128> = SmallList::new();
        if random.int_bound(2) == 0 {
            for heap in self.heaps.iter() {
                let cell = usize::from(heap.cell);
                if heap.kind != KIND_HEAP || self.level.has_mob(cell) {
                    continue;
                }
                let pt = self.level.map.cell_to_point(cell);
                let mut mask = self.special_room_mask;
                let mut special = false;
                while mask != 0 {
                    let r = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    if self.rooms[r].inside(pt) {
                        special = true;
                        break;
                    }
                }
                if !special {
                    cands.push(heap.cell);
                }
            }
            cands.sort_unstable();
        }
        if cands.is_empty() {
            let exit = self.level.exit().expect("regular floor exit");
            if random.int_bound(5) == 0 && !self.level.has_mob(exit) {
                cands.push(u16::try_from(exit).expect("fits u16"));
            } else {
                for (cell, &tile) in self.level.map.cells.iter().enumerate() {
                    if tile == terrain::DOOR && !self.level.has_mob(cell) {
                        cands.push(u16::try_from(cell).expect("fits u16"));
                    }
                }
            }
        }
        let bound = i32::try_from(cands.len()).expect("fits i32");
        let idx = usize::try_from(random.int_bound(bound)).expect("nonneg");
        i32::from(cands[idx])
    }

    fn random_drop_cell(&mut self, random: &mut RandomStack, kind: DropCellKind) -> i32 {
        for _ in 0..100 {
            let Some(room_id) = self.select_room(random, kind) else {
                return -1;
            };
            if room_id == self.entrance {
                continue;
            }
            let b = self.rooms[room_id].bounds;
            let pt = Point::new(
                random.int_range(b.left + 1, b.right - 1),
                random.int_range(b.top + 1, b.bottom - 1),
            );
            let cell = self.level.point_to_cell(pt);
            if self.is_valid_cell(room_id, pt, cell) {
                return i32::try_from(cell).expect("flat cell fits i32");
            }
        }
        -1
    }

    #[inline]
    fn clear_grass_if_needed(&mut self, cell: i32) {
        let cell = usize::try_from(cell).expect("valid cell");
        if matches!(
            self.level.map.cells[cell],
            terrain::HIGH_GRASS | terrain::FURROWED_GRASS
        ) {
            self.level.map.cells[cell] = terrain::GRASS;
        }
    }

    #[inline]
    fn has_mob(&mut self, cell: i32) -> bool {
        usize::try_from(cell).is_ok_and(|c| self.level.has_mob(c))
    }

    #[inline]
    fn drop_item(&mut self, cell: i32, _item: RegularItem) -> Self::HeapHandle {
        let cell = usize::try_from(cell).expect("valid cell");
        let cell_u16 = u16::try_from(cell).expect("fits u16");
        if self.level.has_heap(cell) {
            if let Some(i) = self.heaps.iter().position(|h| h.cell == cell_u16) {
                return u16::try_from(i).expect("fits u16");
            }
        }
        let idx = u16::try_from(self.heaps.len()).expect("fits u16");
        self.heaps.push(FlatPlacementHeap {
            cell: cell_u16,
            kind: KIND_HEAP,
        });
        self.level.mark_heap(cell);
        idx
    }

    #[inline]
    fn is_primary_heap(&self, cell: i32, heap: &Self::HeapHandle) -> bool {
        u16::try_from(cell)
            .is_ok_and(|c| self.heaps.iter().position(|h| h.cell == c) == Some(usize::from(*heap)))
    }

    #[inline]
    fn set_heap_type(&mut self, heap: &Self::HeapHandle, kind: RegularHeapKind) {
        self.heaps[usize::from(*heap)].kind = match kind {
            RegularHeapKind::Heap => KIND_HEAP,
            RegularHeapKind::Chest => KIND_CHEST,
            RegularHeapKind::LockedChest => KIND_LOCKED_CHEST,
            RegularHeapKind::Skeleton => KIND_SKELETON,
        };
    }

    #[inline]
    fn set_haunted_if_cursed(&mut self, _heap: &Self::HeapHandle) {}

    #[inline]
    fn spawn_mimic(&mut self, cell: i32, _kind: RegularMimicKind, _items: &[RegularItem]) {
        self.level
            .mark_mob(usize::try_from(cell).expect("valid cell"));
    }
}
