//! Static room-class flags (re-exported by [`crate::flat_tables`]).

use crate::flat_tables::{
    CONNECTION_KIND_BASE, QUEST_KIND_BASE, ROOM_ROLE_NORMAL, SECRET_KIND_BASE, SPECIAL_KIND_BASE,
};
use crate::room::{
    ConnectionRoomKind, QuestRoomKind, SecretRoomKind, SpecialRoomKind, StandardRoomKind,
};

/// Static room-class flags stored in [`ROOM_FLAGS`].
pub const ROOM_FLAG_IS_STANDARD: u32 = 1 << 0;
pub const ROOM_FLAG_IS_CONNECTION: u32 = 1 << 1;
pub const ROOM_FLAG_IS_SPECIAL: u32 = 1 << 2;
pub const ROOM_FLAG_IS_SECRET: u32 = 1 << 3;
pub const ROOM_FLAG_IS_QUEST: u32 = 1 << 4;
pub const ROOM_FLAG_HAS_SIZE_CAT: u32 = 1 << 5;
pub const ROOM_FLAG_MAX_CONN_ONE: u32 = 1 << 6;
pub const ROOM_FLAG_MAX_CONN_TWO: u32 = 1 << 7;
pub const ROOM_FLAG_BLACKSMITH_TOP_CAP: u32 = 1 << 8;
pub const ROOM_FLAG_ORDINARY_CONNECT_POINTS: u32 = 1 << 9;
pub const ROOM_FLAG_CONNECT_POINT_USES_RNG: u32 = 1 << 10;
pub const ROOM_FLAG_IS_MASS_GRAVE: u32 = 1 << 11;
pub const ROOM_FLAG_MERGE_CLASS_SHIFT: u32 = 12;
pub const ROOM_FLAG_MERGE_CLASS_MASK: u32 = 0b111 << ROOM_FLAG_MERGE_CLASS_SHIFT;
pub const ROOM_FLAG_POINT_DEP_GRASS: u32 = 1 << 15;
pub const ROOM_FLAG_AQUARIUM: u32 = 1 << 16;

/// 3-bit `can_merge` dispatch pre-filter stored at bits `12..15` of [`ROOM_FLAGS`].
pub const MERGE_CLASS_NEVER: u32 = 0;
pub const MERGE_CLASS_STANDARD: u32 = 1;
pub const MERGE_CLASS_CHASM_CONN: u32 = 2;
pub const MERGE_CLASS_WATER_BRIDGE: u32 = 3;
pub const MERGE_CLASS_BURNED_OR_MINEFIELD: u32 = 4;
pub const MERGE_CLASS_CHASM_OR_DECO_BRIDGE: u32 = 5;
pub const MERGE_CLASS_HALLWAY: u32 = 6;
pub const MERGE_CLASS_ALWAYS: u32 = 7;

/// Per-class static builder & painter flags for all 93 room classes (128-entry LUT).
pub const ROOM_FLAGS: [u32; 128] = {
    let mut f = [0_u32; 128];
    let mut i = 0;
    while i < 44 {
        let mut v = ROOM_FLAG_IS_STANDARD | ROOM_FLAG_HAS_SIZE_CAT;
        if i != StandardRoomKind::SewerPipe as usize {
            v |= ROOM_FLAG_ORDINARY_CONNECT_POINTS;
        }
        let mc = match i {
            0 => MERGE_CLASS_NEVER,
            2 => MERGE_CLASS_WATER_BRIDGE,
            8 | 11 | 12 => MERGE_CLASS_CHASM_OR_DECO_BRIDGE,
            15 => MERGE_CLASS_HALLWAY,
            20 => MERGE_CLASS_ALWAYS,
            27 | 33 => MERGE_CLASS_BURNED_OR_MINEFIELD,
            _ => MERGE_CLASS_STANDARD,
        };
        v |= mc << ROOM_FLAG_MERGE_CLASS_SHIFT;
        if i == StandardRoomKind::Burned as usize {
            v |= ROOM_FLAG_POINT_DEP_GRASS;
        }
        if i == StandardRoomKind::Aquarium as usize {
            v |= ROOM_FLAG_AQUARIUM;
        }
        f[i] = v;
        i += 1;
    }
    let mut c = 0;
    while c < 7 {
        let mut v = ROOM_FLAG_IS_CONNECTION | ROOM_FLAG_ORDINARY_CONNECT_POINTS;
        if c == ConnectionRoomKind::Maze as usize {
            v |= ROOM_FLAG_MAX_CONN_TWO;
        }
        if c == ConnectionRoomKind::Bridge as usize
            || c == ConnectionRoomKind::Walkway as usize
            || c == ConnectionRoomKind::RingBridge as usize
        {
            v |= MERGE_CLASS_CHASM_CONN << ROOM_FLAG_MERGE_CLASS_SHIFT;
        }
        f[CONNECTION_KIND_BASE as usize + c] = v;
        c += 1;
    }
    let mut sp = 0;
    while sp < 23 {
        let mut v = ROOM_FLAG_IS_SPECIAL | ROOM_FLAG_MAX_CONN_ONE;
        if sp == SpecialRoomKind::Sentry as usize {
            v |= ROOM_FLAG_CONNECT_POINT_USES_RNG;
        } else if sp != SpecialRoomKind::CrystalPath as usize {
            v |= ROOM_FLAG_ORDINARY_CONNECT_POINTS;
        }
        f[SPECIAL_KIND_BASE as usize + sp] = v;
        sp += 1;
    }
    let mut sc = 0;
    while sc < 14 {
        let mut v = ROOM_FLAG_IS_SECRET | ROOM_FLAG_MAX_CONN_ONE;
        if sc != SecretRoomKind::Well as usize {
            v |= ROOM_FLAG_ORDINARY_CONNECT_POINTS;
        }
        f[SECRET_KIND_BASE as usize + sc] = v;
        sc += 1;
    }
    f[QUEST_KIND_BASE as usize + QuestRoomKind::MassGrave as usize] = ROOM_FLAG_IS_QUEST
        | ROOM_FLAG_MAX_CONN_ONE
        | ROOM_FLAG_CONNECT_POINT_USES_RNG
        | ROOM_FLAG_IS_MASS_GRAVE;
    f[QUEST_KIND_BASE as usize + QuestRoomKind::RitualSite as usize] = ROOM_FLAG_IS_QUEST
        | ROOM_FLAG_HAS_SIZE_CAT
        | (MERGE_CLASS_STANDARD << ROOM_FLAG_MERGE_CLASS_SHIFT);
    f[QUEST_KIND_BASE as usize + QuestRoomKind::RotGarden as usize] =
        ROOM_FLAG_IS_QUEST | ROOM_FLAG_MAX_CONN_ONE | ROOM_FLAG_ORDINARY_CONNECT_POINTS;
    f[QUEST_KIND_BASE as usize + QuestRoomKind::Blacksmith as usize] =
        ROOM_FLAG_IS_QUEST | ROOM_FLAG_HAS_SIZE_CAT | ROOM_FLAG_BLACKSMITH_TOP_CAP;
    f[QUEST_KIND_BASE as usize + QuestRoomKind::AmbitiousImp as usize] = ROOM_FLAG_IS_QUEST
        | ROOM_FLAG_MAX_CONN_ONE
        | ROOM_FLAG_ORDINARY_CONNECT_POINTS
        | ROOM_FLAG_POINT_DEP_GRASS;
    f
};

/// Returns `true` when `can_connect_point` enforces only the ordinary wall-edge rule.
#[inline]
#[must_use]
pub const fn flat_room_has_ordinary_connect_points(flat_kind: u8, role: u8) -> bool {
    (ROOM_FLAGS[flat_kind as usize] & ROOM_FLAG_ORDINARY_CONNECT_POINTS) != 0
        || (flat_kind == StandardRoomKind::SewerPipe as u8 && role != ROOM_ROLE_NORMAL)
}
