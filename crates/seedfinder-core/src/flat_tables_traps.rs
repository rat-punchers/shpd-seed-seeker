//! Trap tables and exact 24-bit trap thresholds (re-exported by [`crate::flat_tables`]).

use crate::flat_tables::chances_thresh_24bit;
use crate::level::{TrapKind, TrapSpec};

const TRAP_KINDS: [TrapKind; 33] = [
    TrapKind::Burning,
    TrapKind::Explosive,
    TrapKind::WornDart,
    TrapKind::PoisonDart,
    TrapKind::Gripping,
    TrapKind::Geyser,
    TrapKind::Chilling,
    TrapKind::Shocking,
    TrapKind::Toxic,
    TrapKind::Alarm,
    TrapKind::Ooze,
    TrapKind::Confusion,
    TrapKind::Flock,
    TrapKind::Summoning,
    TrapKind::Teleportation,
    TrapKind::Gateway,
    TrapKind::Frost,
    TrapKind::Storm,
    TrapKind::Corrosion,
    TrapKind::Blazing,
    TrapKind::Disintegration,
    TrapKind::Rockfall,
    TrapKind::Flashing,
    TrapKind::Guardian,
    TrapKind::Weakening,
    TrapKind::Disarming,
    TrapKind::Warping,
    TrapKind::Cursing,
    TrapKind::Pitfall,
    TrapKind::Distortion,
    TrapKind::Grim,
    TrapKind::GnollRockfall,
    TrapKind::VaultFlame,
];

/// Decodes a packed [`TRAP_TABLES_PACKED`] entry into its [`TrapSpec`].
#[inline]
#[must_use]
pub const fn unpack_trap(packed: u32) -> TrapSpec {
    TrapSpec {
        kind: TRAP_KINDS[(packed & 0xFF) as usize],
        avoids_closed_spaces: (packed & (1 << 8)) != 0,
        can_be_hidden: (packed & (1 << 9)) != 0,
    }
}

const fn trap_entry(kind: TrapKind, avoids_closed: bool, can_be_hidden: bool) -> u32 {
    (kind as u32) | ((avoids_closed as u32) << 8) | ((can_be_hidden as u32) << 9)
}

/// Concatenated trap specs across all 6 regular tables (75 active + 1 pad = 76, 16B-aligned).
pub const TRAP_TABLES_PACKED: [u32; 76] = [
    // [0..1] Sewer D1
    trap_entry(TrapKind::WornDart, true, false),
    // [1..12] Sewer D2-4 (11)
    trap_entry(TrapKind::Chilling, false, true),
    trap_entry(TrapKind::Shocking, false, true),
    trap_entry(TrapKind::Toxic, false, true),
    trap_entry(TrapKind::WornDart, true, false),
    trap_entry(TrapKind::Alarm, false, true),
    trap_entry(TrapKind::Ooze, false, true),
    trap_entry(TrapKind::Confusion, false, true),
    trap_entry(TrapKind::Flock, false, true),
    trap_entry(TrapKind::Summoning, false, true),
    trap_entry(TrapKind::Teleportation, false, true),
    trap_entry(TrapKind::Gateway, true, true),
    // [12..26] Prison (14)
    trap_entry(TrapKind::Chilling, false, true),
    trap_entry(TrapKind::Shocking, false, true),
    trap_entry(TrapKind::Toxic, false, true),
    trap_entry(TrapKind::Burning, false, true),
    trap_entry(TrapKind::PoisonDart, true, false),
    trap_entry(TrapKind::Alarm, false, true),
    trap_entry(TrapKind::Ooze, false, true),
    trap_entry(TrapKind::Gripping, true, true),
    trap_entry(TrapKind::Confusion, false, true),
    trap_entry(TrapKind::Flock, false, true),
    trap_entry(TrapKind::Summoning, false, true),
    trap_entry(TrapKind::Teleportation, false, true),
    trap_entry(TrapKind::Gateway, true, true),
    trap_entry(TrapKind::Geyser, false, true),
    // [26..40] Caves (14)
    trap_entry(TrapKind::Burning, false, true),
    trap_entry(TrapKind::PoisonDart, true, false),
    trap_entry(TrapKind::Frost, false, true),
    trap_entry(TrapKind::Storm, false, true),
    trap_entry(TrapKind::Corrosion, false, true),
    trap_entry(TrapKind::Gripping, true, true),
    trap_entry(TrapKind::Rockfall, true, false),
    trap_entry(TrapKind::Guardian, false, true),
    trap_entry(TrapKind::Confusion, false, true),
    trap_entry(TrapKind::Summoning, false, true),
    trap_entry(TrapKind::Warping, false, true),
    trap_entry(TrapKind::Pitfall, false, true),
    trap_entry(TrapKind::Gateway, true, true),
    trap_entry(TrapKind::Geyser, false, true),
    // [40..57] City (17)
    trap_entry(TrapKind::Frost, false, true),
    trap_entry(TrapKind::Storm, false, true),
    trap_entry(TrapKind::Corrosion, false, true),
    trap_entry(TrapKind::Blazing, false, true),
    trap_entry(TrapKind::Disintegration, true, false),
    trap_entry(TrapKind::Rockfall, true, false),
    trap_entry(TrapKind::Flashing, true, true),
    trap_entry(TrapKind::Guardian, false, true),
    trap_entry(TrapKind::Weakening, false, true),
    trap_entry(TrapKind::Disarming, false, true),
    trap_entry(TrapKind::Summoning, false, true),
    trap_entry(TrapKind::Warping, false, true),
    trap_entry(TrapKind::Cursing, false, true),
    trap_entry(TrapKind::Pitfall, false, true),
    trap_entry(TrapKind::Distortion, false, true),
    trap_entry(TrapKind::Gateway, true, true),
    trap_entry(TrapKind::Geyser, false, true),
    // [57..75] Halls (18)
    trap_entry(TrapKind::Frost, false, true),
    trap_entry(TrapKind::Storm, false, true),
    trap_entry(TrapKind::Corrosion, false, true),
    trap_entry(TrapKind::Blazing, false, true),
    trap_entry(TrapKind::Disintegration, true, false),
    trap_entry(TrapKind::Rockfall, true, false),
    trap_entry(TrapKind::Flashing, true, true),
    trap_entry(TrapKind::Guardian, false, true),
    trap_entry(TrapKind::Weakening, false, true),
    trap_entry(TrapKind::Disarming, false, true),
    trap_entry(TrapKind::Summoning, false, true),
    trap_entry(TrapKind::Warping, false, true),
    trap_entry(TrapKind::Cursing, false, true),
    trap_entry(TrapKind::Grim, true, false),
    trap_entry(TrapKind::Pitfall, false, true),
    trap_entry(TrapKind::Distortion, false, true),
    trap_entry(TrapKind::Gateway, true, true),
    trap_entry(TrapKind::Geyser, false, true),
    0,
];

/// Exact 24-bit cumulative thresholds paired 1:1 with [`TRAP_TABLES_PACKED`].
pub const TRAP_THRESH_24BIT: [u32; 76] = {
    let mut out = [0_u32; 76];
    let s1 = chances_thresh_24bit([1.0]);
    let s2 = chances_thresh_24bit([4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
    let pr = chances_thresh_24bit([
        4.0, 4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    ]);
    let ci = chances_thresh_24bit([
        4.0, 4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    ]);
    let ha = chances_thresh_24bit([
        4.0, 4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    ]);
    out[0] = s1[0];
    let mut i = 0;
    while i < 11 {
        out[1 + i] = s2[i];
        i += 1;
    }
    i = 0;
    while i < 14 {
        out[12 + i] = pr[i];
        out[26 + i] = pr[i];
        i += 1;
    }
    i = 0;
    while i < 17 {
        out[40 + i] = ci[i];
        i += 1;
    }
    i = 0;
    while i < 18 {
        out[57 + i] = ha[i];
        i += 1;
    }
    out
};
