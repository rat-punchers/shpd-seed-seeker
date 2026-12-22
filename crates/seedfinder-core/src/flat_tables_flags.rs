//! Static room-class flags and scanline ellipse LUT (re-exported by [`crate::flat_tables`]).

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

/// Exact `f64::sqrt` in `const` via IEEE-754 bit-pattern binary search (`x >= 0`).
#[allow(clippy::manual_midpoint)]
const fn const_sqrt_f64(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut lo = 0_u64;
    let mut hi = (x + 1.0).to_bits();
    while lo + 1 < hi {
        let mid = lo + ((hi - lo) >> 1);
        let d = f64::from_bits(mid);
        if d * d <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let d0 = f64::from_bits(lo);
    let d1 = f64::from_bits(lo + 1);
    let m = 0.5 * (d0 + d1);
    if x < m * m {
        d0
    } else if x > m * m || (lo & 1) == 1 {
        d1
    } else {
        d0
    }
}

/// Exact `adjusted_width` per scanline for ellipses of size `w, h in 3..=18`,
/// indexed as `ELLIPSE_HALFWIDTHS[w - 3][h - 3][row]` (offset = `(w - adj_w) / 2`).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub const ELLIPSE_HALFWIDTHS: [[[u8; 18]; 16]; 16] = {
    let mut tbl = [[[0_u8; 18]; 16]; 16];
    let mut wi = 3_usize;
    while wi <= 18 {
        let mut hi = 3_usize;
        while hi <= 18 {
            let rh = (hi as f32 / 2.0_f32) as f64;
            let rw = (wi as f32 / 2.0_f32) as f64;
            let rh2 = rh * rh;
            let rw2 = rw * rw;
            let mut row = 0_usize;
            while row < hi {
                let ry = -rh + 0.5 + (row as f64);
                let row_w = 2.0 * const_sqrt_f64(rw2 * (1.0 - (ry * ry) / rh2));
                let adj = if wi % 2 == 0 {
                    (((row_w / 2.0) + 0.5) as i32) * 2
                } else {
                    ((row_w / 2.0) as i32) * 2 + 1
                };
                tbl[wi - 3][hi - 3][row] = adj as u8;
                row += 1;
            }
            hi += 1;
        }
        wi += 1;
    }
    tbl
};
