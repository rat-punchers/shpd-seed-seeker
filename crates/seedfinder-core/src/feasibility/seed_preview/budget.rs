//! Accumulate deck-draw bounds while visiting the base room draws.

use crate::catalog::ItemId;
use crate::floor_filters::{RoomSet, RoomType};
use crate::level_prelude::Feeling;
use crate::room::{RoomKind, SecretRoomKind, SpecialRoomKind, StandardRoomKind};

/// Draw bounds and possible rooms on one regular floor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct FloorDrawBudget {
    pub rooms: RoomSet,
    pub overall_min: u8,
    pub overall_max: u8,
    pub direct_artifact_max: u8,
    pub post_room_direct_artifact_max: u8,
    pub direct_wand_max: u8,
    pub direct_ring_max: u8,
    pub bypasses_ring_wand_deck: bool,
    pub trinket_active: bool,
}

impl FloorDrawBudget {
    pub(crate) const fn room_direct_artifact_max(self) -> u8 {
        self.direct_artifact_max
            .saturating_sub(self.post_room_direct_artifact_max)
    }
}

/// Counts retain multiplicity even for repeated rooms of the same class.
#[derive(Default)]
pub(super) struct RoomCounts {
    pub rooms: RoomSet,
    overall: u8,
    crystal_or_shop: u8,
    pits: u8,
    suspicious: u8,
    treasuries: u8,
    chasms: u8,
}

impl RoomCounts {
    pub(super) fn observe(&mut self, kind: RoomKind) {
        self.rooms.0 |= 1 << RoomType::from_kind(kind) as u8;
        match kind {
            RoomKind::Standard(StandardRoomKind::GrassyGrave)
            | RoomKind::Secret(SecretRoomKind::Summoning) => self.overall += 1,
            RoomKind::Standard(StandardRoomKind::SuspiciousChest) => self.suspicious += 1,
            RoomKind::Special(
                SpecialRoomKind::CrystalVault
                | SpecialRoomKind::CrystalChoice
                | SpecialRoomKind::Shop,
            ) => self.crystal_or_shop += 1,
            RoomKind::Special(SpecialRoomKind::Pit) => self.pits += 1,
            RoomKind::Special(SpecialRoomKind::Treasury) => self.treasuries += 1,
            RoomKind::Secret(SecretRoomKind::ChestChasm) => self.chasms += 1,
            _ => {}
        }
    }

    #[allow(clippy::option_option)]
    pub(super) fn budget(
        self,
        depth: u8,
        feeling: Feeling,
        mass_grave_here: bool,
        trinket_active: bool,
        selected_trinket: Option<Option<ItemId>>,
    ) -> FloorDrawBudget {
        let regular_items_max: u8 = if feeling == Feeling::Large { 7 } else { 5 };
        let mimic_tooth =
            trinket_active && matches!(selected_trinket, None | Some(Some(ItemId::MimicTooth)));
        let spyglass = trinket_active
            && matches!(selected_trinket, None | Some(Some(ItemId::CrackedSpyglass)));
        let regular_and_treasury = regular_items_max + 3 * self.treasuries;
        let room_direct_artifact_max = self.crystal_or_shop
            + self.pits
            + 4 * self.chasms
            + if mimic_tooth {
                3 * self.treasuries + self.suspicious
            } else {
                0
            };
        let post_room_direct_artifact_max = if mimic_tooth {
            regular_items_max + 2
        } else {
            0
        } + if spyglass { 2 } else { 0 };
        let direct_artifact_max =
            room_direct_artifact_max.saturating_add(post_room_direct_artifact_max);
        let mut direct_ring_max = self.crystal_or_shop + self.pits + self.suspicious;
        if depth > 1 {
            direct_ring_max = direct_ring_max.saturating_add(regular_and_treasury);
        }
        FloorDrawBudget {
            rooms: self.rooms,
            // Regular items always draw 3..=5 overall cards (5..=7 on Large).
            // Grassy Grave and Summoning each draw once. The Mass Grave
            // draw is conditional, so it only affects the upper bound.
            overall_min: regular_items_max - 2 + self.overall,
            overall_max: regular_items_max + self.overall + u8::from(mass_grave_here),
            direct_artifact_max,
            post_room_direct_artifact_max,
            direct_wand_max: self.crystal_or_shop,
            direct_ring_max,
            bypasses_ring_wand_deck: self.chasms > 0 || mimic_tooth || spyglass,
            trinket_active,
        }
    }
}
