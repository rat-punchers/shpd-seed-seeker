//! Room-class size limits (re-exported by [`crate::flat_tables`]).

use crate::room::{ConnectionRoomKind, QuestRoomKind, RoomKind, SizeCategory, SpecialRoomKind};

pub const STANDARD_KIND_BASE: u8 = 0;
pub const CONNECTION_KIND_BASE: u8 = 44;
pub const SPECIAL_KIND_BASE: u8 = 51;
pub const SECRET_KIND_BASE: u8 = 74;
pub const QUEST_KIND_BASE: u8 = 88;
pub const FLAT_ROOM_KIND_COUNT: usize = 93;

/// Role tag stored in `FlatRoomMeta::kind_cat_flags` bits `8..10`.
pub const ROOM_ROLE_NORMAL: u8 = 0;
pub const ROOM_ROLE_ENTRANCE: u8 = 1;
pub const ROOM_ROLE_EXIT: u8 = 2;

/// Maps a [`RoomKind`] to `(flat_kind_id: u8, role: u8)`.
#[inline]
#[must_use]
pub const fn flat_room_kind_and_role(kind: RoomKind) -> (u8, u8) {
    match kind {
        RoomKind::Standard(k) => (STANDARD_KIND_BASE + k as u8, ROOM_ROLE_NORMAL),
        RoomKind::Entrance(k) => (STANDARD_KIND_BASE + k as u8, ROOM_ROLE_ENTRANCE),
        RoomKind::Exit(k) => (STANDARD_KIND_BASE + k as u8, ROOM_ROLE_EXIT),
        RoomKind::Connection(k) => (CONNECTION_KIND_BASE + k as u8, ROOM_ROLE_NORMAL),
        RoomKind::Special(k) => (SPECIAL_KIND_BASE + k as u8, ROOM_ROLE_NORMAL),
        RoomKind::Secret(k) => (SECRET_KIND_BASE + k as u8, ROOM_ROLE_NORMAL),
        RoomKind::Quest(k) => (QUEST_KIND_BASE + k as u8, ROOM_ROLE_NORMAL),
    }
}

/// Packs `(min_w, max_w, min_h, max_h)` into one `u32`.
#[inline]
#[must_use]
pub const fn pack_limits(min_w: u8, max_w: u8, min_h: u8, max_h: u8) -> u32 {
    (min_w as u32) | ((max_w as u32) << 8) | ((min_h as u32) << 16) | ((max_h as u32) << 24)
}

const fn max_u8(a: u8, b: u8) -> u8 {
    if a > b { a } else { b }
}

const fn std_min_width(idx: usize, base: u8, endpoint: bool) -> u8 {
    let mut min_w = match idx {
        36 => 11,
        0 | 1 | 6 | 7 | 12 | 16 | 18 | 22 | 25 | 31 | 34 | 38 => max_u8(base, 7),
        2 | 3 | 5 | 8 | 10 | 11 | 15 | 21 | 24 | 28 | 32 | 37 => max_u8(base, 5),
        13 | 39 => max_u8(base, 8),
        17 | 23 => max_u8(base, 9),
        26 | 35 => max_u8(base, 6),
        4 => base + 1,
        _ => base,
    };
    if endpoint {
        min_w = match idx {
            2 | 3 | 5 | 8 | 10 | 20 | 21 => max_u8(min_w, 7),
            11 => max_u8(min_w, 8),
            14 => max_u8(min_w, 11),
            17 => max_u8(min_w, 13),
            _ => min_w,
        };
    }
    min_w
}

const fn build_std_min_packed(endpoint: bool) -> [u32; 44] {
    let mut out = [0_u32; 44];
    let mut i = 0;
    while i < 44 {
        let n = std_min_width(i, 4, endpoint);
        let l = std_min_width(i, 10, endpoint);
        let g = std_min_width(i, 14, endpoint);
        out[i] = (n as u32) | ((l as u32) << 8) | ((g as u32) << 16);
        i += 1;
    }
    out
}

/// Packed `(min_normal | min_large<<8 | min_giant<<16)` for all 44 [`crate::room::StandardRoomKind`]s.
pub const STANDARD_MIN_W_PACKED: [u32; 44] = build_std_min_packed(false);
/// Packed `(min_normal | min_large<<8 | min_giant<<16)` for Entrance/Exit endpoints.
pub const ENDPOINT_MIN_W_PACKED: [u32; 44] = build_std_min_packed(true);

/// Packed default `(min_w | max_w<<8 | min_h<<16 | max_h<<24)` for all 93 room classes (128-entry LUT).
pub const ROOM_LIMITS_PACKED: [u32; 128] = {
    let mut t = [0_u32; 128];
    let mut i = 0;
    while i < 44 {
        let mw = (STANDARD_MIN_W_PACKED[i] & 0xFF) as u8;
        t[i] = pack_limits(mw, 10, mw, 10);
        i += 1;
    }
    let mut c = 0;
    while c < 7 {
        let mw = if c == ConnectionRoomKind::RingTunnel as usize
            || c == ConnectionRoomKind::RingBridge as usize
        {
            5
        } else {
            3
        };
        t[CONNECTION_KIND_BASE as usize + c] = pack_limits(mw, 10, mw, 10);
        c += 1;
    }
    let mut sp = 0;
    while sp < 23 {
        let mw = match sp {
            2 | 9 | 17 | 20 => 6,
            4 | 6 | 7 | 8 | 15 | 16 | 18 | 21 => 7,
            _ => 5,
        };
        let xw = match sp {
            20 => 9,
            6 => 7,
            17 => 8,
            _ => 10,
        };
        t[SPECIAL_KIND_BASE as usize + sp] = pack_limits(mw, xw, mw, xw);
        sp += 1;
    }
    let mut sc = 0;
    while sc < 14 {
        let mw = match sc {
            2 | 13 => 7,
            3 => 6,
            7 => 8,
            10 => 14,
            _ => 5,
        };
        let xw = match sc {
            12 | 13 => 7,
            7 => 9,
            10 => 18,
            11 => 8,
            _ => 10,
        };
        t[SECRET_KIND_BASE as usize + sc] = pack_limits(mw, xw, mw, xw);
        sc += 1;
    }
    t[QUEST_KIND_BASE as usize + QuestRoomKind::MassGrave as usize] = pack_limits(11, 11, 10, 10);
    t[QUEST_KIND_BASE as usize + QuestRoomKind::RitualSite as usize] = pack_limits(10, 10, 10, 10);
    t[QUEST_KIND_BASE as usize + QuestRoomKind::RotGarden as usize] = pack_limits(10, 10, 10, 10);
    t[QUEST_KIND_BASE as usize + QuestRoomKind::Blacksmith as usize] = pack_limits(8, 10, 8, 10);
    t[QUEST_KIND_BASE as usize + QuestRoomKind::AmbitiousImp as usize] = pack_limits(9, 9, 9, 9);
    t
};

/// Resolves exact `(min_w, max_w, min_h, max_h)` using [`ROOM_LIMITS_PACKED`] and size tables.
#[inline]
#[must_use]
pub const fn flat_room_size_limits(
    kind: RoomKind,
    size_category: Option<SizeCategory>,
    min_dim_override: Option<u8>,
) -> (u8, u8, u8, u8) {
    let (id, _) = flat_room_kind_and_role(kind);
    let cat_idx = match size_category {
        Some(SizeCategory::Normal) | None => 0_u32,
        Some(SizeCategory::Large) => 1_u32,
        Some(SizeCategory::Giant) => 2_u32,
    };
    let cat_max = match size_category {
        Some(SizeCategory::Normal) | None => 10_u8,
        Some(SizeCategory::Large) => 14_u8,
        Some(SizeCategory::Giant) => 18_u8,
    };
    match kind {
        RoomKind::Standard(k) => {
            let mw = ((STANDARD_MIN_W_PACKED[k as usize] >> (cat_idx * 8)) & 0xFF) as u8;
            (mw, cat_max, mw, cat_max)
        }
        RoomKind::Entrance(k) | RoomKind::Exit(k) => {
            let mw = ((ENDPOINT_MIN_W_PACKED[k as usize] >> (cat_idx * 8)) & 0xFF) as u8;
            (mw, cat_max, mw, cat_max)
        }
        RoomKind::Special(SpecialRoomKind::Shop) => {
            let mw = match min_dim_override {
                Some(v) => v,
                None => 7,
            };
            (mw, 10, mw, 10)
        }
        RoomKind::Quest(QuestRoomKind::RitualSite) => {
            let base = match size_category {
                Some(SizeCategory::Large) => 10,
                Some(SizeCategory::Giant) => 14,
                _ => 4,
            };
            let mw = max_u8(base, 10);
            (mw, cat_max, mw, cat_max)
        }
        RoomKind::Quest(QuestRoomKind::Blacksmith) => {
            let base = match size_category {
                Some(SizeCategory::Large) => 10,
                Some(SizeCategory::Giant) => 14,
                _ => 4,
            };
            let mw = max_u8(base, 8);
            (mw, cat_max, mw, cat_max)
        }
        _ => {
            let p = ROOM_LIMITS_PACKED[id as usize];
            (
                (p & 0xFF) as u8,
                ((p >> 8) & 0xFF) as u8,
                ((p >> 16) & 0xFF) as u8,
                ((p >> 24) & 0xFF) as u8,
            )
        }
    }
}
