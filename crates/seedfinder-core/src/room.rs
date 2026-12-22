//! Room graph primitives for Shattered Pixel Dungeon v3.3.8 regular levels.
//!
//! The upstream room graph is identity based (`ArrayList<Room>` and
//! `LinkedHashMap<Room, Door>`).  [`RoomId`] is the corresponding identity in
//! this data-oriented port, while `Vec` preserves both `ArrayList` and
//! `LinkedHashMap` insertion order.  Room rectangles are inclusive on their
//! right and bottom edges even though [`Rect`] itself is not; consequently the
//! room width and height helpers add one.
//!
//! Painting is deliberately outside this module.  The graph, dimensions,
//! point-specific connection rules, and door selection are complete enough
//! for a later painter to consume without changing RNG order.

// Public constructors enforce Java class invariants with assertions; callers
// use the typed factories below rather than supplying unchecked game data.
#![allow(clippy::missing_panics_doc)]

use std::ops::{Deref, DerefMut};

use crate::geometry::{Point, Rect};
use crate::java_math::{div_i32, rem_i32};
use crate::rng::RandomStack;

/// Stable identity of a room while a graph is being built.
pub type RoomId = usize;

/// `Room.ALL`, `LEFT`, `TOP`, `RIGHT`, and `BOTTOM` in declaration order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum Direction {
    All = 0,
    Left = 1,
    Top = 2,
    Right = 3,
    Bottom = 4,
}

/// `StandardRoom.SizeCategory` in Java declaration order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum SizeCategory {
    Normal = 0,
    Large = 1,
    Giant = 2,
}

impl SizeCategory {
    #[must_use]
    pub const fn min_dimension(self) -> i32 {
        match self {
            Self::Normal => 4,
            Self::Large => 10,
            Self::Giant => 14,
        }
    }

    #[must_use]
    pub const fn max_dimension(self) -> i32 {
        match self {
            Self::Normal => 10,
            Self::Large => 14,
            Self::Giant => 18,
        }
    }

    #[must_use]
    pub const fn room_value(self) -> i32 {
        self as i32 + 1
    }

    fn from_ordinal(ordinal: usize) -> Self {
        match ordinal {
            0 => Self::Normal,
            1 => Self::Large,
            2 => Self::Giant,
            _ => panic!("invalid StandardRoom.SizeCategory ordinal: {ordinal}"),
        }
    }
}

/// Standard-room classes selected by all five regular main-path regions.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum StandardRoomKind {
    SewerPipe,
    Ring,
    WaterBridge,
    RegionDecoPatch,
    CircleBasin,
    RegionDecoLine,
    Segmented,
    Pillars,
    ChasmBridge,
    CellBlock,
    Cave,
    RegionDecoBridge,
    CavesFissure,
    CirclePit,
    CircleWall,
    Hallway,
    LibraryHall,
    LibraryRing,
    Statues,
    SegmentedLibrary,
    Ruins,
    Chasm,
    Skulls,
    Ritual,
    Plants,
    Aquarium,
    Platform,
    Burned,
    Fissure,
    GrassyGrave,
    Striped,
    Study,
    SuspiciousChest,
    Minefield,
    MineEntrance,
    MineSmall,
    MineLarge,
    MineGiant,
    SewerBossEntrance,
    SewerBossExit,
    DiamondGoo,
    WalledGoo,
    ThinPillarsGoo,
    ThickPillarsGoo,
}

/// Concrete connection-room painter classes.  Their spatial behavior is
/// observable before painting, so the class is retained in the graph.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum ConnectionRoomKind {
    Tunnel,
    Bridge,
    Perimeter,
    Walkway,
    RingTunnel,
    RingBridge,
    Maze,
}

/// Special rooms available to the regular-level room queue in v3.3.8.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum SpecialRoomKind {
    WeakFloor,
    Crypt,
    Pool,
    Armory,
    Sentry,
    Statue,
    CrystalVault,
    CrystalChoice,
    Sacrifice,
    Runestone,
    Garden,
    Library,
    Storage,
    Treasury,
    MagicWell,
    ToxicGas,
    MagicalFire,
    Traps,
    CrystalPath,
    /// Forced by `Dungeon.labRoomNeeded`; it is not part of the shuffled
    /// nineteen-room run queue.
    Laboratory,
    Pit,
    Shop,
    /// Mandatory single-connection room appended by every regular Halls floor.
    DemonSpawner,
}

/// Secret-room classes in `SecretRoom.ALL_SECRETS` order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum SecretRoomKind {
    Garden,
    Laboratory,
    Library,
    Larder,
    Well,
    Runestone,
    Artillery,
    ChestChasm,
    Honeypot,
    Hoard,
    Maze,
    Summoning,
    Mine,
    RatKing,
}

/// Quest rooms appended by the Wandmaker, Blacksmith, and Ambitious Imp
/// quest schedulers on regular main-path floors.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum QuestRoomKind {
    MassGrave,
    RitualSite,
    RotGarden,
    Blacksmith,
    AmbitiousImp,
}

/// The Java runtime class information which affects room graph generation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RoomKind {
    Entrance(StandardRoomKind),
    Exit(StandardRoomKind),
    Standard(StandardRoomKind),
    Connection(ConnectionRoomKind),
    Special(SpecialRoomKind),
    Secret(SecretRoomKind),
    Quest(QuestRoomKind),
}

const ALL_STANDARD_KINDS: [StandardRoomKind; 44] = [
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
    StandardRoomKind::MineEntrance,
    StandardRoomKind::MineSmall,
    StandardRoomKind::MineLarge,
    StandardRoomKind::MineGiant,
    StandardRoomKind::SewerBossEntrance,
    StandardRoomKind::SewerBossExit,
    StandardRoomKind::DiamondGoo,
    StandardRoomKind::WalledGoo,
    StandardRoomKind::ThinPillarsGoo,
    StandardRoomKind::ThickPillarsGoo,
];

const ALL_CONNECTION_KINDS: [ConnectionRoomKind; 7] = [
    ConnectionRoomKind::Tunnel,
    ConnectionRoomKind::Bridge,
    ConnectionRoomKind::Perimeter,
    ConnectionRoomKind::Walkway,
    ConnectionRoomKind::RingTunnel,
    ConnectionRoomKind::RingBridge,
    ConnectionRoomKind::Maze,
];

const ALL_SPECIAL_KINDS: [SpecialRoomKind; 23] = [
    SpecialRoomKind::WeakFloor,
    SpecialRoomKind::Crypt,
    SpecialRoomKind::Pool,
    SpecialRoomKind::Armory,
    SpecialRoomKind::Sentry,
    SpecialRoomKind::Statue,
    SpecialRoomKind::CrystalVault,
    SpecialRoomKind::CrystalChoice,
    SpecialRoomKind::Sacrifice,
    SpecialRoomKind::Runestone,
    SpecialRoomKind::Garden,
    SpecialRoomKind::Library,
    SpecialRoomKind::Storage,
    SpecialRoomKind::Treasury,
    SpecialRoomKind::MagicWell,
    SpecialRoomKind::ToxicGas,
    SpecialRoomKind::MagicalFire,
    SpecialRoomKind::Traps,
    SpecialRoomKind::CrystalPath,
    SpecialRoomKind::Laboratory,
    SpecialRoomKind::Pit,
    SpecialRoomKind::Shop,
    SpecialRoomKind::DemonSpawner,
];

const ALL_SECRET_KINDS: [SecretRoomKind; 14] = [
    SecretRoomKind::Garden,
    SecretRoomKind::Laboratory,
    SecretRoomKind::Library,
    SecretRoomKind::Larder,
    SecretRoomKind::Well,
    SecretRoomKind::Runestone,
    SecretRoomKind::Artillery,
    SecretRoomKind::ChestChasm,
    SecretRoomKind::Honeypot,
    SecretRoomKind::Hoard,
    SecretRoomKind::Maze,
    SecretRoomKind::Summoning,
    SecretRoomKind::Mine,
    SecretRoomKind::RatKing,
];

const ALL_QUEST_KINDS: [QuestRoomKind; 5] = [
    QuestRoomKind::MassGrave,
    QuestRoomKind::RitualSite,
    QuestRoomKind::RotGarden,
    QuestRoomKind::Blacksmith,
    QuestRoomKind::AmbitiousImp,
];

/// Inverse of `crate::flat_tables::flat_room_kind_and_role`.
#[inline]
#[must_use]
pub(crate) const fn room_kind_from_flat(flat_kind: u8, role: u8) -> Option<RoomKind> {
    if flat_kind < 44 {
        let kind = ALL_STANDARD_KINDS[flat_kind as usize];
        match role {
            0 => Some(RoomKind::Standard(kind)),
            1 => Some(RoomKind::Entrance(kind)),
            2 => Some(RoomKind::Exit(kind)),
            _ => None,
        }
    } else if flat_kind < 51 {
        Some(RoomKind::Connection(
            ALL_CONNECTION_KINDS[(flat_kind - 44) as usize],
        ))
    } else if flat_kind < 74 {
        Some(RoomKind::Special(
            ALL_SPECIAL_KINDS[(flat_kind - 51) as usize],
        ))
    } else if flat_kind < 88 {
        Some(RoomKind::Secret(
            ALL_SECRET_KINDS[(flat_kind - 74) as usize],
        ))
    } else if flat_kind < 93 {
        Some(RoomKind::Quest(ALL_QUEST_KINDS[(flat_kind - 88) as usize]))
    } else {
        None
    }
}

const _: () = {
    let mut i = 0;
    while i < ALL_CONNECTION_KINDS.len() {
        assert!(ALL_CONNECTION_KINDS[i] as usize == i);
        i += 1;
    }
    let mut i = 0;
    while i < ALL_SPECIAL_KINDS.len() {
        assert!(ALL_SPECIAL_KINDS[i] as usize == i);
        i += 1;
    }
    let mut i = 0;
    while i < ALL_SECRET_KINDS.len() {
        assert!(ALL_SECRET_KINDS[i] as usize == i);
        i += 1;
    }
    let mut i = 0;
    while i < ALL_QUEST_KINDS.len() {
        assert!(ALL_QUEST_KINDS[i] as usize == i);
        i += 1;
    }
};

const fn max_u8(a: u8, b: u8) -> u8 {
    if a > b { a } else { b }
}

const fn compute_standard_min_width(kind: StandardRoomKind, base: u8, endpoint: bool) -> u8 {
    let mut min_w = match kind {
        StandardRoomKind::MineLarge => 11,
        StandardRoomKind::SewerBossEntrance
        | StandardRoomKind::SewerPipe
        | StandardRoomKind::Ring
        | StandardRoomKind::Segmented
        | StandardRoomKind::Pillars
        | StandardRoomKind::CavesFissure
        | StandardRoomKind::Statues
        | StandardRoomKind::Skulls
        | StandardRoomKind::LibraryHall
        | StandardRoomKind::Aquarium
        | StandardRoomKind::Study
        | StandardRoomKind::MineEntrance => max_u8(base, 7),
        StandardRoomKind::RegionDecoPatch
        | StandardRoomKind::WaterBridge
        | StandardRoomKind::RegionDecoLine
        | StandardRoomKind::Cave
        | StandardRoomKind::RegionDecoBridge
        | StandardRoomKind::ChasmBridge
        | StandardRoomKind::Hallway
        | StandardRoomKind::Chasm
        | StandardRoomKind::Plants
        | StandardRoomKind::Fissure
        | StandardRoomKind::SuspiciousChest
        | StandardRoomKind::MineGiant => max_u8(base, 5),
        StandardRoomKind::SewerBossExit | StandardRoomKind::CirclePit => max_u8(base, 8),
        StandardRoomKind::LibraryRing | StandardRoomKind::Ritual => max_u8(base, 9),
        StandardRoomKind::Platform | StandardRoomKind::MineSmall => max_u8(base, 6),
        StandardRoomKind::CircleBasin => base + 1,
        StandardRoomKind::CellBlock
        | StandardRoomKind::CircleWall
        | StandardRoomKind::SegmentedLibrary
        | StandardRoomKind::Ruins
        | StandardRoomKind::Burned
        | StandardRoomKind::GrassyGrave
        | StandardRoomKind::Striped
        | StandardRoomKind::Minefield
        | StandardRoomKind::DiamondGoo
        | StandardRoomKind::WalledGoo
        | StandardRoomKind::ThinPillarsGoo
        | StandardRoomKind::ThickPillarsGoo => base,
    };
    if endpoint {
        min_w = match kind {
            StandardRoomKind::WaterBridge
            | StandardRoomKind::RegionDecoPatch
            | StandardRoomKind::RegionDecoLine
            | StandardRoomKind::ChasmBridge
            | StandardRoomKind::Cave
            | StandardRoomKind::Chasm
            | StandardRoomKind::Ruins => max_u8(min_w, 7),
            StandardRoomKind::RegionDecoBridge => max_u8(min_w, 8),
            StandardRoomKind::CircleWall => max_u8(min_w, 11),
            StandardRoomKind::LibraryRing => max_u8(min_w, 13),
            _ => min_w,
        };
    }
    min_w
}

const fn build_standard_min_table(endpoint: bool) -> [[u8; 3]; 44] {
    let mut table = [[0_u8; 3]; 44];
    let bases = [4_u8, 10_u8, 14_u8];
    let mut i = 0;
    while i < ALL_STANDARD_KINDS.len() {
        let kind = ALL_STANDARD_KINDS[i];
        assert!(kind as usize == i);
        let mut c = 0;
        while c < 3 {
            table[i][c] = compute_standard_min_width(kind, bases[c], endpoint);
            c += 1;
        }
        i += 1;
    }
    table
}

const STANDARD_MIN_WIDTH: [[u8; 3]; 44] = build_standard_min_table(false);
const ENDPOINT_MIN_WIDTH: [[u8; 3]; 44] = build_standard_min_table(true);

const CONNECTION_MIN_WIDTH: [u8; 7] = {
    let mut t = [3_u8; 7];
    t[ConnectionRoomKind::RingTunnel as usize] = 5;
    t[ConnectionRoomKind::RingBridge as usize] = 5;
    t
};

const SPECIAL_MIN_WIDTH: [u8; 23] = {
    let mut t = [5_u8; 23];
    t[SpecialRoomKind::Pit as usize] = 6;
    t[SpecialRoomKind::Pool as usize] = 6;
    t[SpecialRoomKind::Runestone as usize] = 6;
    t[SpecialRoomKind::Traps as usize] = 6;
    t[SpecialRoomKind::Sentry as usize] = 7;
    t[SpecialRoomKind::CrystalVault as usize] = 7;
    t[SpecialRoomKind::CrystalChoice as usize] = 7;
    t[SpecialRoomKind::Sacrifice as usize] = 7;
    t[SpecialRoomKind::ToxicGas as usize] = 7;
    t[SpecialRoomKind::MagicalFire as usize] = 7;
    t[SpecialRoomKind::CrystalPath as usize] = 7;
    t[SpecialRoomKind::Shop as usize] = 7;
    t
};

const SPECIAL_MAX_WIDTH: [u8; 23] = {
    let mut t = [10_u8; 23];
    t[SpecialRoomKind::Pit as usize] = 9;
    t[SpecialRoomKind::CrystalVault as usize] = 7;
    t[SpecialRoomKind::Traps as usize] = 8;
    t
};

const SECRET_MIN_WIDTH: [u8; 14] = {
    let mut t = [5_u8; 14];
    t[SecretRoomKind::Library as usize] = 7;
    t[SecretRoomKind::RatKing as usize] = 7;
    t[SecretRoomKind::Larder as usize] = 6;
    t[SecretRoomKind::ChestChasm as usize] = 8;
    t[SecretRoomKind::Maze as usize] = 14;
    t
};

const SECRET_MAX_WIDTH: [u8; 14] = {
    let mut t = [10_u8; 14];
    t[SecretRoomKind::Mine as usize] = 7;
    t[SecretRoomKind::RatKing as usize] = 7;
    t[SecretRoomKind::ChestChasm as usize] = 9;
    t[SecretRoomKind::Maze as usize] = 18;
    t[SecretRoomKind::Summoning as usize] = 8;
    t
};

/// `Room.Door.Type` declaration order is also its priority order.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum DoorType {
    Empty,
    Tunnel,
    Water,
    Regular,
    Unlocked,
    Hidden,
    Barricade,
    Locked,
    Crystal,
    Wall,
}

/// A selected door point and its painter-assigned type.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Door {
    pub point: Point,
    pub door_type: DoorType,
    pub type_locked: bool,
}

impl Door {
    #[must_use]
    pub const fn new(point: Point) -> Self {
        Self {
            point,
            door_type: DoorType::Empty,
            type_locked: false,
        }
    }

    /// Mirrors `Door.set`: types can only increase unless changes are locked.
    pub fn set_type(&mut self, door_type: DoorType) {
        if !self.type_locked && door_type > self.door_type {
            self.door_type = door_type;
        }
    }

    pub fn lock_type_changes(&mut self, lock: bool) {
        self.type_locked = lock;
    }
}

/// One insertion-ordered entry in `Room.connected`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoomConnection {
    pub room: RoomId,
    pub door: Option<Door>,
}

const INLINE_NEIGHBOUR_CAP: usize = 32;
const INLINE_CONN_CAP: usize = 16;
const HIGH_ID_FLAG: u8 = 0x80;
const LEN_MASK: u8 = 0x7F;
const EMPTY_CONNECTION: RoomConnection = RoomConnection {
    room: 0,
    door: None,
};

/// Zero-heap inline neighbour list with O(1) `u64` membership mask and
/// heap-backed overflow only if `len > 32`.
#[derive(Debug)]
#[allow(clippy::box_collection)] // 8 B niche pointer vs 24 B Option<Vec> keeps Room compact.
pub struct InlineRoomIds {
    buf: [RoomId; INLINE_NEIGHBOUR_CAP],
    len: u8,
    mask: u64,
    overflow: Option<Box<Vec<RoomId>>>,
}

impl Default for InlineRoomIds {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for InlineRoomIds {
    #[inline]
    fn clone(&self) -> Self {
        let mut out = Self {
            buf: [0; INLINE_NEIGHBOUR_CAP],
            len: self.len,
            mask: self.mask,
            overflow: self.overflow.clone(),
        };
        if self.overflow.is_none() {
            let n = usize::from(self.len & LEN_MASK);
            out.buf[..n].copy_from_slice(&self.buf[..n]);
        }
        out
    }

    #[inline]
    fn clone_from(&mut self, source: &Self) {
        self.len = source.len;
        self.mask = source.mask;
        if let Some(src_ov) = &source.overflow {
            if let Some(dst_ov) = &mut self.overflow {
                dst_ov.clone_from(src_ov);
            } else {
                self.overflow = Some(src_ov.clone());
            }
        } else {
            let n = usize::from(source.len & LEN_MASK);
            if n > 0 {
                self.buf[..n].copy_from_slice(&source.buf[..n]);
            }
            if self.overflow.is_some() {
                self.overflow = None;
            }
        }
    }
}

impl PartialEq for InlineRoomIds {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for InlineRoomIds {}

impl InlineRoomIds {
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [0; INLINE_NEIGHBOUR_CAP],
            len: 0,
            mask: 0,
            overflow: None,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[RoomId] {
        if let Some(ov) = &self.overflow {
            ov.as_slice()
        } else {
            &self.buf[..usize::from(self.len & LEN_MASK)]
        }
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        if let Some(ov) = &self.overflow {
            ov.len()
        } else {
            usize::from(self.len & LEN_MASK)
        }
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    #[must_use]
    pub const fn mask(&self) -> u64 {
        self.mask
    }

    /// O(1) membership test via `mask` for all `id < 64`.
    #[inline]
    #[must_use]
    pub fn contains(&self, id: &RoomId) -> bool {
        let id = *id;
        if id < 64 {
            (self.mask & (1_u64 << id)) != 0
        } else if (self.len & HIGH_ID_FLAG) == 0 {
            false
        } else {
            self.as_slice().contains(&id)
        }
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, RoomId> {
        self.as_slice().iter()
    }

    #[inline]
    pub fn push(&mut self, id: RoomId) {
        if id < 64 {
            self.mask |= 1_u64 << id;
        } else {
            self.len |= HIGH_ID_FLAG;
        }
        if let Some(ov) = &mut self.overflow {
            ov.push(id);
            return;
        }
        let n = usize::from(self.len & LEN_MASK);
        if n < INLINE_NEIGHBOUR_CAP {
            self.buf[n] = id;
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = (self.len & HIGH_ID_FLAG) | ((n + 1) as u8);
            }
        } else {
            let mut v = Vec::with_capacity(INLINE_NEIGHBOUR_CAP * 2);
            v.extend_from_slice(&self.buf);
            v.push(id);
            self.overflow = Some(Box::new(v));
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Option<RoomId> {
        let popped = if let Some(ov) = &mut self.overflow {
            ov.pop()
        } else {
            let n = usize::from(self.len & LEN_MASK);
            if n == 0 {
                return None;
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = (self.len & HIGH_ID_FLAG) | ((n - 1) as u8);
            }
            Some(self.buf[n - 1])
        };
        if popped.is_some() {
            self.recompute_mask();
        }
        popped
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
        self.mask = 0;
        if self.overflow.is_some() {
            self.overflow = None;
        }
    }

    pub fn retain<F: FnMut(&RoomId) -> bool>(&mut self, mut keep: F) {
        if let Some(ov) = &mut self.overflow {
            ov.retain(keep);
        } else {
            let n = usize::from(self.len & LEN_MASK);
            let mut write = 0_usize;
            for read in 0..n {
                let id = self.buf[read];
                if keep(&id) {
                    self.buf[write] = id;
                    write += 1;
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = (self.len & HIGH_ID_FLAG) | (write as u8);
            }
        }
        self.recompute_mask();
    }

    pub(crate) fn remap(&mut self, map: &[usize]) {
        if let Some(ov) = &mut self.overflow {
            for id in ov.iter_mut() {
                *id = map[*id];
                debug_assert_ne!(*id, usize::MAX);
            }
        } else {
            let n = usize::from(self.len & LEN_MASK);
            for id in &mut self.buf[..n] {
                *id = map[*id];
                debug_assert_ne!(*id, usize::MAX);
            }
        }
        self.recompute_mask();
    }

    #[inline]
    pub(crate) fn set_from_u8_slice(&mut self, ids: &[u8], mask: u64) {
        if ids.len() <= INLINE_NEIGHBOUR_CAP {
            if self.overflow.is_some() {
                self.overflow = None;
            }
            for (dst, &id) in self.buf.iter_mut().zip(ids) {
                *dst = usize::from(id);
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = ids.len() as u8;
            }
            self.mask = mask;
        } else {
            self.clear();
            for &id in ids {
                self.push(usize::from(id));
            }
        }
    }

    fn recompute_mask(&mut self) {
        let mut mask = 0_u64;
        let mut high = 0_u8;
        for &id in self.as_slice() {
            if id < 64 {
                mask |= 1_u64 << id;
            } else {
                high = HIGH_ID_FLAG;
            }
        }
        self.mask = mask;
        self.len = (self.len & LEN_MASK) | high;
    }
}

impl Deref for InlineRoomIds {
    type Target = [RoomId];

    #[inline]
    fn deref(&self) -> &[RoomId] {
        self.as_slice()
    }
}

impl<'a> IntoIterator for &'a InlineRoomIds {
    type Item = &'a RoomId;
    type IntoIter = std::slice::Iter<'a, RoomId>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl From<&[RoomId]> for InlineRoomIds {
    fn from(slice: &[RoomId]) -> Self {
        let mut out = Self::new();
        for &id in slice {
            out.push(id);
        }
        out
    }
}

impl From<Vec<RoomId>> for InlineRoomIds {
    fn from(vec: Vec<RoomId>) -> Self {
        Self::from(vec.as_slice())
    }
}

impl FromIterator<RoomId> for InlineRoomIds {
    fn from_iter<T: IntoIterator<Item = RoomId>>(iter: T) -> Self {
        let mut out = Self::new();
        for id in iter {
            out.push(id);
        }
        out
    }
}

/// Zero-heap inline connection list with O(1) `u64` room-id membership mask
/// and heap-backed overflow only if `len > 16`.
#[derive(Debug)]
#[allow(clippy::box_collection)] // 8 B niche pointer vs 24 B Option<Vec> keeps Room compact.
pub struct InlineConnections {
    buf: [RoomConnection; INLINE_CONN_CAP],
    len: u8,
    mask: u64,
    overflow: Option<Box<Vec<RoomConnection>>>,
}

impl Default for InlineConnections {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for InlineConnections {
    #[inline]
    fn clone(&self) -> Self {
        let mut out = Self {
            buf: [EMPTY_CONNECTION; INLINE_CONN_CAP],
            len: self.len,
            mask: self.mask,
            overflow: self.overflow.clone(),
        };
        if self.overflow.is_none() {
            let n = usize::from(self.len & LEN_MASK);
            out.buf[..n].copy_from_slice(&self.buf[..n]);
        }
        out
    }

    #[inline]
    fn clone_from(&mut self, source: &Self) {
        self.len = source.len;
        self.mask = source.mask;
        if let Some(src_ov) = &source.overflow {
            if let Some(dst_ov) = &mut self.overflow {
                dst_ov.clone_from(src_ov);
            } else {
                self.overflow = Some(src_ov.clone());
            }
        } else {
            let n = usize::from(source.len & LEN_MASK);
            if n > 0 {
                self.buf[..n].copy_from_slice(&source.buf[..n]);
            }
            if self.overflow.is_some() {
                self.overflow = None;
            }
        }
    }
}

impl PartialEq for InlineConnections {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for InlineConnections {}

impl InlineConnections {
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [EMPTY_CONNECTION; INLINE_CONN_CAP],
            len: 0,
            mask: 0,
            overflow: None,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[RoomConnection] {
        if let Some(ov) = &self.overflow {
            ov.as_slice()
        } else {
            &self.buf[..usize::from(self.len & LEN_MASK)]
        }
    }

    #[inline]
    #[must_use]
    pub fn as_mut_slice(&mut self) -> &mut [RoomConnection] {
        if let Some(ov) = &mut self.overflow {
            ov.as_mut_slice()
        } else {
            &mut self.buf[..usize::from(self.len & LEN_MASK)]
        }
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        if let Some(ov) = &self.overflow {
            ov.len()
        } else {
            usize::from(self.len & LEN_MASK)
        }
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    #[must_use]
    pub const fn mask(&self) -> u64 {
        self.mask
    }

    /// O(1) membership test via `mask` for all `room < 64`.
    #[inline]
    #[must_use]
    pub fn contains_room(&self, room: RoomId) -> bool {
        if room < 64 {
            (self.mask & (1_u64 << room)) != 0
        } else if (self.len & HIGH_ID_FLAG) == 0 {
            false
        } else {
            self.as_slice().iter().any(|entry| entry.room == room)
        }
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, RoomConnection> {
        self.as_slice().iter()
    }

    #[inline]
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, RoomConnection> {
        self.as_mut_slice().iter_mut()
    }

    #[inline]
    pub fn push(&mut self, entry: RoomConnection) {
        if entry.room < 64 {
            self.mask |= 1_u64 << entry.room;
        } else {
            self.len |= HIGH_ID_FLAG;
        }
        if let Some(ov) = &mut self.overflow {
            ov.push(entry);
            return;
        }
        let n = usize::from(self.len & LEN_MASK);
        if n < INLINE_CONN_CAP {
            self.buf[n] = entry;
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = (self.len & HIGH_ID_FLAG) | ((n + 1) as u8);
            }
        } else {
            let mut v = Vec::with_capacity(INLINE_CONN_CAP * 2);
            v.extend_from_slice(&self.buf);
            v.push(entry);
            self.overflow = Some(Box::new(v));
        }
    }

    #[inline]
    pub fn pop(&mut self) -> Option<RoomConnection> {
        let popped = if let Some(ov) = &mut self.overflow {
            ov.pop()
        } else {
            let n = usize::from(self.len & LEN_MASK);
            if n == 0 {
                return None;
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = (self.len & HIGH_ID_FLAG) | ((n - 1) as u8);
            }
            Some(self.buf[n - 1])
        };
        if popped.is_some() {
            self.recompute_mask();
        }
        popped
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
        self.mask = 0;
        if self.overflow.is_some() {
            self.overflow = None;
        }
    }

    pub fn retain<F: FnMut(&RoomConnection) -> bool>(&mut self, mut keep: F) {
        if let Some(ov) = &mut self.overflow {
            ov.retain(keep);
        } else {
            let n = usize::from(self.len & LEN_MASK);
            let mut write = 0_usize;
            for read in 0..n {
                let entry = self.buf[read];
                if keep(&entry) {
                    self.buf[write] = entry;
                    write += 1;
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = (self.len & HIGH_ID_FLAG) | (write as u8);
            }
        }
        self.recompute_mask();
    }

    pub(crate) fn remap(&mut self, map: &[usize]) {
        for entry in self.as_mut_slice() {
            entry.room = map[entry.room];
            debug_assert_ne!(entry.room, usize::MAX);
        }
        self.recompute_mask();
    }

    #[inline]
    pub(crate) fn set_from_u8_rooms(&mut self, rooms: &[u8], mask: u64) {
        if rooms.len() <= INLINE_CONN_CAP {
            if self.overflow.is_some() {
                self.overflow = None;
            }
            for (dst, &room) in self.buf.iter_mut().zip(rooms) {
                *dst = RoomConnection {
                    room: usize::from(room),
                    door: None,
                };
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.len = rooms.len() as u8;
            }
            self.mask = mask;
        } else {
            self.clear();
            for &room in rooms {
                self.push(RoomConnection {
                    room: usize::from(room),
                    door: None,
                });
            }
        }
    }

    fn recompute_mask(&mut self) {
        let mut mask = 0_u64;
        let mut high = 0_u8;
        for entry in self.as_slice() {
            if entry.room < 64 {
                mask |= 1_u64 << entry.room;
            } else {
                high = HIGH_ID_FLAG;
            }
        }
        self.mask = mask;
        self.len = (self.len & LEN_MASK) | high;
    }
}

impl Deref for InlineConnections {
    type Target = [RoomConnection];

    #[inline]
    fn deref(&self) -> &[RoomConnection] {
        self.as_slice()
    }
}

impl DerefMut for InlineConnections {
    #[inline]
    fn deref_mut(&mut self) -> &mut [RoomConnection] {
        self.as_mut_slice()
    }
}

impl<'a> IntoIterator for &'a InlineConnections {
    type Item = &'a RoomConnection;
    type IntoIter = std::slice::Iter<'a, RoomConnection>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a> IntoIterator for &'a mut InlineConnections {
    type Item = &'a mut RoomConnection;
    type IntoIter = std::slice::IterMut<'a, RoomConnection>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

impl From<&[RoomConnection]> for InlineConnections {
    fn from(slice: &[RoomConnection]) -> Self {
        let mut out = Self::new();
        for &entry in slice {
            out.push(entry);
        }
        out
    }
}

impl From<Vec<RoomConnection>> for InlineConnections {
    fn from(vec: Vec<RoomConnection>) -> Self {
        Self::from(vec.as_slice())
    }
}

impl FromIterator<RoomConnection> for InlineConnections {
    fn from_iter<T: IntoIterator<Item = RoomConnection>>(iter: T) -> Self {
        let mut out = Self::new();
        for entry in iter {
            out.push(entry);
        }
        out
    }
}

/// Stack-inline `Copy` door list replacing per-room `room_doors() -> Vec` allocations.
#[derive(Clone, Copy, Debug)]
pub struct SmallDoors {
    buf: [(RoomId, Point); INLINE_CONN_CAP],
    len: u8,
}

impl Default for SmallDoors {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for SmallDoors {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for SmallDoors {}

impl SmallDoors {
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [(0, Point::new(0, 0)); INLINE_CONN_CAP],
            len: 0,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[(RoomId, Point)] {
        &self.buf[..usize::from(self.len)]
    }

    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn push(&mut self, item: (RoomId, Point)) {
        let n = usize::from(self.len);
        assert!(n < INLINE_CONN_CAP, "SmallDoors capacity (16) exceeded");
        self.buf[n] = item;
        #[allow(clippy::cast_possible_truncation)]
        {
            self.len = (n + 1) as u8;
        }
    }

    /// Collects all placed door `(neighbour, point)` pairs from `room` with zero heap allocations.
    #[inline]
    #[must_use]
    pub fn from_room(room: &Room) -> Self {
        let mut doors = Self::new();
        for entry in &room.connected {
            let point = entry.door.expect("door is placed before painting").point;
            doors.push((entry.room, point));
        }
        doors
    }
}

impl Deref for SmallDoors {
    type Target = [(RoomId, Point)];

    #[inline]
    fn deref(&self) -> &[(RoomId, Point)] {
        self.as_slice()
    }
}

/// By-value iterator over [`SmallDoors`].
#[derive(Clone, Debug)]
pub struct SmallDoorsIter {
    doors: SmallDoors,
    idx: usize,
}

impl Iterator for SmallDoorsIter {
    type Item = (RoomId, Point);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let len = usize::from(self.doors.len);
        if self.idx < len {
            let item = self.doors.buf[self.idx];
            self.idx += 1;
            Some(item)
        } else {
            None
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = usize::from(self.doors.len).saturating_sub(self.idx);
        (rem, Some(rem))
    }
}

impl ExactSizeIterator for SmallDoorsIter {}

impl IntoIterator for SmallDoors {
    type Item = (RoomId, Point);
    type IntoIter = SmallDoorsIter;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        SmallDoorsIter {
            doors: self,
            idx: 0,
        }
    }
}

impl<'a> IntoIterator for &'a SmallDoors {
    type Item = &'a (RoomId, Point);
    type IntoIter = std::slice::Iter<'a, (RoomId, Point)>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

/// Zero-allocation stack-inline helper collecting placed doors for `rooms[room]`.
#[inline]
#[must_use]
pub fn room_doors(rooms: &[Room], room: RoomId) -> SmallDoors {
    SmallDoors::from_room(&rooms[room])
}

/// Positioned room state used by builders and, later, painters.
#[derive(Debug, Eq, PartialEq)]
pub struct Room {
    pub bounds: Rect,
    pub kind: RoomKind,
    pub size_category: Option<SizeCategory>,
    /// Cached dynamic minimum used by `ShopRoom.minWidth/minHeight`.
    ///
    /// Ordinary rooms leave this unset.  The regular builder populates it at
    /// the first shop size query, after `findFreeSpace`, so stock generation
    /// consumes the parent RNG at the same point as Java.
    pub minimum_dimension_override: Option<i32>,
    /// Java `ArrayList` order, including no duplicates.
    pub neighbours: InlineRoomIds,
    /// Java `LinkedHashMap` key order.
    pub connected: InlineConnections,
    pub distance: i32,
    pub price: i32,
}

impl Clone for Room {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            bounds: self.bounds,
            kind: self.kind,
            size_category: self.size_category,
            minimum_dimension_override: self.minimum_dimension_override,
            neighbours: self.neighbours.clone(),
            connected: self.connected.clone(),
            distance: self.distance,
            price: self.price,
        }
    }

    #[inline]
    fn clone_from(&mut self, source: &Self) {
        self.bounds = source.bounds;
        self.kind = source.kind;
        self.size_category = source.size_category;
        self.minimum_dimension_override = source.minimum_dimension_override;
        self.neighbours.clone_from(&source.neighbours);
        self.connected.clone_from(&source.connected);
        self.distance = source.distance;
        self.price = source.price;
    }
}

impl Room {
    /// Creates a non-standard room. Standard rooms must use one of the
    /// category-drawing constructors below so their constructor RNG draw is
    /// not accidentally omitted.
    #[must_use]
    pub fn new(kind: RoomKind) -> Self {
        assert!(
            !matches!(
                kind,
                RoomKind::Entrance(_)
                    | RoomKind::Exit(_)
                    | RoomKind::Standard(_)
                    | RoomKind::Quest(QuestRoomKind::RitualSite | QuestRoomKind::Blacksmith)
            ),
            "standard rooms require a size-category draw"
        );
        Self::with_category(kind, None)
    }

    fn with_category(kind: RoomKind, size_category: Option<SizeCategory>) -> Self {
        Self {
            bounds: Rect::default(),
            kind,
            size_category,
            minimum_dimension_override: None,
            neighbours: InlineRoomIds::new(),
            connected: InlineConnections::new(),
            distance: 0,
            price: 1,
        }
    }

    /// Mirrors construction of a concrete `StandardRoom`: its instance
    /// initializer invokes the virtual `setSizeCat()` exactly once.
    pub fn standard(kind: StandardRoomKind, rng: &mut RandomStack) -> Self {
        let mut room = Self::with_category(RoomKind::Standard(kind), None);
        assert!(room.set_size_category(0, 2, rng));
        room
    }

    pub(crate) fn entrance(kind: StandardRoomKind, rng: &mut RandomStack) -> Self {
        let mut room = Self::with_category(RoomKind::Entrance(kind), None);
        assert!(room.set_size_category(0, 2, rng));
        room
    }

    pub(crate) fn exit(kind: StandardRoomKind, rng: &mut RandomStack) -> Self {
        let mut room = Self::with_category(RoomKind::Exit(kind), None);
        assert!(room.set_size_category(0, 2, rng));
        room
    }

    #[must_use]
    pub fn connection(kind: ConnectionRoomKind) -> Self {
        Self::new(RoomKind::Connection(kind))
    }

    #[must_use]
    pub fn special(kind: SpecialRoomKind) -> Self {
        Self::new(RoomKind::Special(kind))
    }

    #[must_use]
    pub fn secret(kind: SecretRoomKind) -> Self {
        Self::new(RoomKind::Secret(kind))
    }

    /// Constructs one of the quest rooms which `initRooms` can append. The
    /// two `StandardRoom` subclasses perform their constructor category draw;
    /// the three `SpecialRoom` subclasses do not.
    pub fn quest(kind: QuestRoomKind, rng: &mut RandomStack) -> Self {
        let mut room = Self::with_category(RoomKind::Quest(kind), None);
        if matches!(kind, QuestRoomKind::RitualSite | QuestRoomKind::Blacksmith) {
            assert!(room.set_size_category(0, 2, rng));
        }
        room
    }

    #[inline]
    #[must_use]
    pub const fn is_entrance(&self) -> bool {
        matches!(self.kind, RoomKind::Entrance(_))
    }

    #[inline]
    #[must_use]
    pub const fn is_exit(&self) -> bool {
        matches!(self.kind, RoomKind::Exit(_))
    }

    #[inline]
    #[must_use]
    pub const fn is_standard(&self) -> bool {
        matches!(
            self.kind,
            RoomKind::Entrance(_)
                | RoomKind::Exit(_)
                | RoomKind::Standard(_)
                | RoomKind::Quest(QuestRoomKind::RitualSite | QuestRoomKind::Blacksmith)
        )
    }

    #[inline]
    #[must_use]
    pub const fn is_secret(&self) -> bool {
        matches!(self.kind, RoomKind::Secret(_))
    }

    #[inline]
    #[must_use]
    pub const fn is_connection(&self) -> bool {
        matches!(self.kind, RoomKind::Connection(_))
    }

    #[inline]
    #[must_use]
    pub const fn is_shop(&self) -> bool {
        matches!(self.kind, RoomKind::Special(SpecialRoomKind::Shop))
    }

    /// Stores the already-generated `ShopRoom.minWidth/minHeight` result.
    ///
    /// # Panics
    ///
    /// Panics when applied to a non-shop room or to a dimension outside the
    /// room's inherited maximum.
    pub fn set_shop_minimum_dimension(&mut self, dimension: i32) {
        assert!(
            self.is_shop(),
            "dynamic shop sizing belongs only to ShopRoom"
        );
        assert!(
            (7..=10).contains(&dimension),
            "canonical ShopRoom minimum must fit its inherited 7..=10 range"
        );
        self.minimum_dimension_override = Some(dimension);
    }

    /// Inclusive room width (`Room.width()`), unlike `Rect.width()`.
    #[inline]
    #[must_use]
    pub const fn width(&self) -> i32 {
        self.bounds.width().wrapping_add(1)
    }

    /// Inclusive room height (`Room.height()`), unlike `Rect.height()`.
    #[inline]
    #[must_use]
    pub const fn height(&self) -> i32 {
        self.bounds.height().wrapping_add(1)
    }

    pub fn set_empty(&mut self) {
        self.bounds.set_empty();
    }

    pub fn set_position(&mut self, x: i32, y: i32) {
        self.bounds.set_pos(x, y);
    }

    pub fn shift(&mut self, x: i32, y: i32) {
        self.bounds.shift(x, y);
    }

    fn resize(&mut self, width: i32, height: i32) {
        self.bounds.resize(width, height);
        // CircleBasinRoom cannot roll even inclusive dimensions. `resize` is
        // virtual in Java, so this also applies to size-limit truncation.
        if matches!(
            self.kind,
            RoomKind::Entrance(StandardRoomKind::CircleBasin)
                | RoomKind::Exit(StandardRoomKind::CircleBasin)
                | RoomKind::Standard(StandardRoomKind::CircleBasin)
        ) {
            if rem_i32(self.width(), 2) == 0 {
                self.bounds.right = self.bounds.right.wrapping_sub(1);
            }
            if rem_i32(self.height(), 2) == 0 {
                self.bounds.bottom = self.bounds.bottom.wrapping_sub(1);
            }
        }
        // LibraryRingRoom's giant layout requires even inclusive dimensions.
        if matches!(
            self.kind,
            RoomKind::Entrance(StandardRoomKind::LibraryRing)
                | RoomKind::Exit(StandardRoomKind::LibraryRing)
                | RoomKind::Standard(StandardRoomKind::LibraryRing)
        ) && self.size_category == Some(SizeCategory::Giant)
        {
            if rem_i32(self.width(), 2) == 1 {
                self.bounds.right = self.bounds.right.wrapping_sub(1);
            }
            if rem_i32(self.height(), 2) == 1 {
                self.bounds.bottom = self.bounds.bottom.wrapping_sub(1);
            }
        }
    }

    /// A point strictly inside the one-tile perimeter.
    #[must_use]
    pub const fn inside(&self, point: Point) -> bool {
        point.x > self.bounds.left
            && point.y > self.bounds.top
            && point.x < self.bounds.right
            && point.y < self.bounds.bottom
    }

    #[must_use]
    pub fn point_inside(&self, from: Point, amount: i32) -> Point {
        let mut point = from;
        if from.x == self.bounds.left {
            point.x = point.x.wrapping_add(amount);
        } else if from.x == self.bounds.right {
            point.x = point.x.wrapping_sub(amount);
        } else if from.y == self.bounds.top {
            point.y = point.y.wrapping_add(amount);
        } else if from.y == self.bounds.bottom {
            point.y = point.y.wrapping_sub(amount);
        }
        point
    }

    /// Mirrors `Room.center()`, including its conditional x-then-y draws.
    pub fn center(&self, rng: &mut RandomStack) -> Point {
        let x_jitter = if rem_i32(self.bounds.right.wrapping_sub(self.bounds.left), 2) == 1 {
            rng.int_bound(2)
        } else {
            0
        };
        let y_jitter = if rem_i32(self.bounds.bottom.wrapping_sub(self.bounds.top), 2) == 1 {
            rng.int_bound(2)
        } else {
            0
        };
        Point::new(
            div_i32(self.bounds.left.wrapping_add(self.bounds.right), 2).wrapping_add(x_jitter),
            div_i32(self.bounds.top.wrapping_add(self.bounds.bottom), 2).wrapping_add(y_jitter),
        )
    }

    /// `StandardRoom.setSizeCat(minOrdinal, maxOrdinal)`.
    pub fn set_size_category(
        &mut self,
        min_ordinal: usize,
        max_ordinal: usize,
        rng: &mut RandomStack,
    ) -> bool {
        if !self.is_standard() || min_ordinal > max_ordinal || min_ordinal >= 3 {
            return false;
        }
        let max_ordinal = max_ordinal.min(2);
        let mut probabilities = self.size_category_probabilities();
        for probability in &mut probabilities[..min_ordinal] {
            *probability = 0.0;
        }
        for probability in &mut probabilities[max_ordinal + 1..] {
            *probability = 0.0;
        }
        let Some(ordinal) = rng.chances(&probabilities) else {
            return false;
        };
        self.size_category = Some(SizeCategory::from_ordinal(ordinal));
        true
    }

    /// The overload which assumes `roomValue == ordinal + 1`.
    pub fn set_size_category_for_value(
        &mut self,
        max_room_value: i32,
        rng: &mut RandomStack,
    ) -> bool {
        if max_room_value <= 0 {
            return false;
        }
        self.set_size_category(
            0,
            usize::try_from(max_room_value - 1).expect("positive room value"),
            rng,
        )
    }

    #[must_use]
    pub fn size_category_probabilities(&self) -> [f32; 3] {
        size_category_probabilities_for(self.kind)
    }

    #[inline]
    #[must_use]
    pub fn size_factor(&self) -> i32 {
        self.size_category.map_or(1, SizeCategory::room_value)
    }

    #[inline]
    #[must_use]
    pub fn connection_weight(&self) -> i32 {
        self.size_factor().wrapping_mul(self.size_factor())
    }

    #[inline]
    #[must_use]
    pub fn min_width(&self) -> i32 {
        match self.kind {
            RoomKind::Standard(kind) => {
                let category = self
                    .size_category
                    .expect("a StandardRoom always has a size category");
                i32::from(STANDARD_MIN_WIDTH[kind as usize][category as usize])
            }
            RoomKind::Entrance(kind) | RoomKind::Exit(kind) => {
                let category = self
                    .size_category
                    .expect("a StandardRoom always has a size category");
                i32::from(ENDPOINT_MIN_WIDTH[kind as usize][category as usize])
            }
            RoomKind::Connection(kind) => i32::from(CONNECTION_MIN_WIDTH[kind as usize]),
            RoomKind::Special(SpecialRoomKind::Shop) => {
                self.minimum_dimension_override.unwrap_or(7)
            }
            RoomKind::Special(kind) => i32::from(SPECIAL_MIN_WIDTH[kind as usize]),
            RoomKind::Secret(kind) => i32::from(SECRET_MIN_WIDTH[kind as usize]),
            RoomKind::Quest(kind) => match kind {
                QuestRoomKind::MassGrave => 11,
                QuestRoomKind::RitualSite => self
                    .size_category
                    .expect("RitualSiteRoom has a size category")
                    .min_dimension()
                    .max(10),
                QuestRoomKind::RotGarden => 10,
                QuestRoomKind::Blacksmith => self
                    .size_category
                    .expect("BlacksmithRoom has a size category")
                    .min_dimension()
                    .max(8),
                QuestRoomKind::AmbitiousImp => 9,
            },
        }
    }

    #[inline]
    #[must_use]
    pub fn max_width(&self) -> i32 {
        match self.kind {
            RoomKind::Entrance(_) | RoomKind::Exit(_) | RoomKind::Standard(_) => self
                .size_category
                .expect("a StandardRoom always has a size category")
                .max_dimension(),
            RoomKind::Connection(_) => 10,
            RoomKind::Special(kind) => i32::from(SPECIAL_MAX_WIDTH[kind as usize]),
            RoomKind::Secret(kind) => i32::from(SECRET_MAX_WIDTH[kind as usize]),
            RoomKind::Quest(kind) => match kind {
                QuestRoomKind::RitualSite | QuestRoomKind::Blacksmith => self
                    .size_category
                    .expect("quest StandardRoom has a size category")
                    .max_dimension(),
                QuestRoomKind::AmbitiousImp => 9,
                QuestRoomKind::MassGrave => 11,
                QuestRoomKind::RotGarden => 10,
            },
        }
    }

    #[inline]
    #[must_use]
    pub fn min_height(&self) -> i32 {
        // Every graph-relevant override is symmetric except the fixed 11x10
        // v4.0.0 MassGraveRoom.
        match self.kind {
            RoomKind::Quest(QuestRoomKind::MassGrave) => 10,
            _ => self.min_width(),
        }
    }

    #[inline]
    #[must_use]
    pub fn max_height(&self) -> i32 {
        match self.kind {
            RoomKind::Quest(QuestRoomKind::MassGrave) => 10,
            _ => self.max_width(),
        }
    }

    /// Returns `(min_width, max_width, min_height, max_height)` in one dispatch.
    #[inline]
    pub(crate) fn size_limits(&self) -> (i32, i32, i32, i32) {
        let min_w = self.min_width();
        let max_w = self.max_width();
        if matches!(self.kind, RoomKind::Quest(QuestRoomKind::MassGrave)) {
            (min_w, max_w, 10, 10)
        } else {
            (min_w, max_w, min_w, max_w)
        }
    }

    /// `Room.setSize()`.
    pub fn set_size(&mut self, rng: &mut RandomStack) -> bool {
        let (min_w, max_w, min_h, max_h) = self.size_limits();
        if min_w > max_w || min_h > max_h {
            return false;
        }
        self.resize(
            rng.normal_int_range(min_w, max_w).wrapping_sub(1),
            rng.normal_int_range(min_h, max_h).wrapping_sub(1),
        );
        true
    }

    pub fn force_size(&mut self, width: i32, height: i32, rng: &mut RandomStack) -> bool {
        self.set_size_in_range(width, width, height, height, rng)
    }

    /// `Room.setSizeWithLimit`, including its unconditional two size draws
    /// once the minimum-dimension check succeeds.
    #[inline]
    pub fn set_size_with_limit(&mut self, width: i32, height: i32, rng: &mut RandomStack) -> bool {
        let min_w = self.min_width();
        let is_mass_grave = matches!(self.kind, RoomKind::Quest(QuestRoomKind::MassGrave));
        let min_h = if is_mass_grave { 10 } else { min_w };
        if width < min_w || height < min_h {
            return false;
        }
        let max_w = self.max_width();
        let max_h = if is_mass_grave { 10 } else { max_w };
        debug_assert!(min_w <= max_w && min_h <= max_h);
        if min_w <= max_w && min_h <= max_h {
            self.resize(
                rng.normal_int_range(min_w, max_w).wrapping_sub(1),
                rng.normal_int_range(min_h, max_h).wrapping_sub(1),
            );
        }
        if self.width() > width || self.height() > height {
            self.resize(
                self.width().min(width).wrapping_sub(1),
                self.height().min(height).wrapping_sub(1),
            );
        }
        true
    }

    fn set_size_in_range(
        &mut self,
        min_width: i32,
        max_width: i32,
        min_height: i32,
        max_height: i32,
        rng: &mut RandomStack,
    ) -> bool {
        if min_width < self.min_width()
            || max_width > self.max_width()
            || min_height < self.min_height()
            || max_height > self.max_height()
            || min_width > max_width
            || min_height > max_height
        {
            return false;
        }
        self.resize(
            rng.normal_int_range(min_width, max_width).wrapping_sub(1),
            rng.normal_int_range(min_height, max_height).wrapping_sub(1),
        );
        true
    }

    #[inline]
    #[must_use]
    pub fn min_connections(&self, direction: Direction) -> i32 {
        match self.kind {
            RoomKind::Connection(_) if direction == Direction::All => 2,
            _ if direction == Direction::All => 1,
            _ => 0,
        }
    }

    #[inline]
    #[must_use]
    pub fn max_connections(&self, direction: Direction) -> i32 {
        match self.kind {
            RoomKind::Special(_)
            | RoomKind::Secret(_)
            | RoomKind::Quest(
                QuestRoomKind::MassGrave | QuestRoomKind::RotGarden | QuestRoomKind::AmbitiousImp,
            ) => 1,
            RoomKind::Connection(ConnectionRoomKind::Maze) => 2,
            // BETA-4 fixes the coordinate/constant mix-up: only TOP is capped.
            RoomKind::Quest(QuestRoomKind::Blacksmith) if direction == Direction::Top => 1,
            _ if direction == Direction::All => 16,
            _ => 4,
        }
    }

    /// Returns true when `can_connect_point` consumes RNG (`MassGrave` or `Sentry`).
    #[inline]
    pub(crate) const fn connect_point_uses_rng(&self) -> bool {
        matches!(
            self.kind,
            RoomKind::Quest(QuestRoomKind::MassGrave) | RoomKind::Special(SpecialRoomKind::Sentry)
        )
    }

    /// Returns true when `can_connect_point` enforces only the base non-corner
    /// wall-edge rule and consumes no RNG.
    #[inline]
    pub(crate) const fn has_ordinary_connect_points(&self) -> bool {
        !matches!(
            self.kind,
            RoomKind::Quest(
                QuestRoomKind::RitualSite | QuestRoomKind::MassGrave | QuestRoomKind::Blacksmith
            ) | RoomKind::Standard(StandardRoomKind::SewerPipe)
                | RoomKind::Secret(SecretRoomKind::Well)
                | RoomKind::Special(SpecialRoomKind::Sentry | SpecialRoomKind::CrystalPath)
        )
    }

    /// Point-specific connection rules. RNG is intentionally explicit:
    /// `SentryRoom.canConnect` calls `center()` in a way that can consume a
    /// draw for the unused coordinate.
    #[inline]
    pub fn can_connect_point(&self, point: Point, rng: &mut RandomStack) -> bool {
        can_connect_point_for_kind(self.kind, self.bounds, point, rng)
    }

    #[inline]
    #[must_use]
    pub fn connection_to(&self, room: RoomId) -> Option<&RoomConnection> {
        if !self.connected.contains_room(room) {
            return None;
        }
        self.connected.iter().find(|entry| entry.room == room)
    }

    #[inline]
    pub fn connection_to_mut(&mut self, room: RoomId) -> Option<&mut RoomConnection> {
        if !self.connected.contains_room(room) {
            return None;
        }
        self.connected.iter_mut().find(|entry| entry.room == room)
    }
}

#[inline]
fn rect_room_center(bounds: Rect, rng: &mut RandomStack) -> Point {
    let x_jitter = if rem_i32(bounds.right.wrapping_sub(bounds.left), 2) == 1 {
        rng.int_bound(2)
    } else {
        0
    };
    let y_jitter = if rem_i32(bounds.bottom.wrapping_sub(bounds.top), 2) == 1 {
        rng.int_bound(2)
    } else {
        0
    };
    Point::new(
        div_i32(bounds.left.wrapping_add(bounds.right), 2).wrapping_add(x_jitter),
        div_i32(bounds.top.wrapping_add(bounds.bottom), 2).wrapping_add(y_jitter),
    )
}

/// Shared point-specific connection rule used by both [`Room::can_connect_point`]
/// and the flat builder engine.
pub(crate) fn can_connect_point_for_kind(
    kind: RoomKind,
    bounds: Rect,
    point: Point,
    rng: &mut RandomStack,
) -> bool {
    if matches!(kind, RoomKind::Quest(QuestRoomKind::RitualSite))
        && point.y == bounds.top
        && (point.x == bounds.left + 3 || point.x == bounds.left + 6)
    {
        return false;
    }
    // MassGraveRoom (v4.0.0) replaces the edge test entirely and draws the
    // unused `center()` y jitter on every call.
    if matches!(kind, RoomKind::Quest(QuestRoomKind::MassGrave)) {
        let center = rect_room_center(bounds, rng);
        return point.x.wrapping_sub(center.x).abs() <= 2;
    }
    // BlacksmithRoom (v4.0.0) only admits its two top corners on the top
    // wall and nothing on the row below it.
    if matches!(kind, RoomKind::Quest(QuestRoomKind::Blacksmith)) {
        if point.y == bounds.top
            && point.x != bounds.left.wrapping_add(1)
            && point.x != bounds.right.wrapping_sub(1)
        {
            return false;
        }
        if point.y == bounds.top.wrapping_add(1) {
            return false;
        }
    }

    let on_vertical = point.x == bounds.left || point.x == bounds.right;
    let on_horizontal = point.y == bounds.top || point.y == bounds.bottom;
    if on_vertical == on_horizontal {
        return false;
    }

    match kind {
        RoomKind::Standard(StandardRoomKind::SewerPipe)
        | RoomKind::Secret(SecretRoomKind::Well) => {
            (point.x > bounds.left.wrapping_add(1) && point.x < bounds.right.wrapping_sub(1))
                || (point.y > bounds.top.wrapping_add(1) && point.y < bounds.bottom.wrapping_sub(1))
        }
        RoomKind::Special(SpecialRoomKind::Sentry) => {
            let width = bounds.width().wrapping_add(1);
            let height = bounds.height().wrapping_add(1);
            if rem_i32(width, 2) == 1 && point.x == rect_room_center(bounds, rng).x {
                return false;
            }
            if rem_i32(height, 2) == 1 && point.y == rect_room_center(bounds, rng).y {
                return false;
            }
            true
        }
        RoomKind::Special(SpecialRoomKind::CrystalPath) => {
            let width = bounds.width().wrapping_add(1);
            let height = bounds.height().wrapping_add(1);
            #[allow(clippy::cast_precision_loss)]
            let center_x = bounds.right as f32 - (width.wrapping_sub(1) as f32) / 2.0;
            #[allow(clippy::cast_precision_loss)]
            let center_y = bounds.bottom as f32 - (height.wrapping_sub(1) as f32) / 2.0;
            #[allow(clippy::cast_precision_loss)]
            let x_distance = (point.x as f32 - center_x).abs();
            #[allow(clippy::cast_precision_loss)]
            let y_distance = (point.y as f32 - center_y).abs();
            x_distance < 1.0 || y_distance < 1.0
        }
        _ => true,
    }
}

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

/// Selects a standard room class without constructing a full [`Room`].
pub(crate) fn draw_standard_kind(depth: u32, rng: &mut RandomStack) -> StandardRoomKind {
    let probabilities = standard_room_probabilities(depth);
    let index = rng
        .chances(&probabilities)
        .expect("standard-room table has positive weight");
    STANDARD_ROOM_CLASSES[index]
}

/// Selects a `SizeCategory` for `kind` in `min_ordinal..=max_ordinal`.
pub(crate) fn draw_size_category(
    kind: RoomKind,
    min_ordinal: usize,
    max_ordinal: usize,
    rng: &mut RandomStack,
) -> Option<SizeCategory> {
    if min_ordinal > max_ordinal || min_ordinal >= 3 {
        return None;
    }
    let max_ordinal = max_ordinal.min(2);
    let mut probabilities = size_category_probabilities_for(kind);
    for probability in &mut probabilities[..min_ordinal] {
        *probability = 0.0;
    }
    for probability in &mut probabilities[max_ordinal + 1..] {
        *probability = 0.0;
    }
    rng.chances(&probabilities).map(SizeCategory::from_ordinal)
}

#[must_use]
pub(crate) fn size_category_probabilities_for(kind: RoomKind) -> [f32; 3] {
    let standard_kind = match kind {
        RoomKind::Entrance(k) | RoomKind::Exit(k) | RoomKind::Standard(k) => k,
        RoomKind::Quest(QuestRoomKind::RitualSite | QuestRoomKind::Blacksmith) => {
            return [1.0, 0.0, 0.0];
        }
        _ => return [0.0; 3],
    };
    if matches!(kind, RoomKind::Entrance(_) | RoomKind::Exit(_)) {
        match standard_kind {
            StandardRoomKind::Ring
            | StandardRoomKind::CircleBasin
            | StandardRoomKind::CellBlock
            | StandardRoomKind::CircleWall
            | StandardRoomKind::LibraryRing
            | StandardRoomKind::Ritual => return [0.0, 1.0, 0.0],
            StandardRoomKind::Cave | StandardRoomKind::Chasm | StandardRoomKind::Ruins => {
                return [2.0, 1.0, 0.0];
            }
            StandardRoomKind::CavesFissure
            | StandardRoomKind::Pillars
            | StandardRoomKind::Statues => return [3.0, 1.0, 0.0],
            _ => {}
        }
    }
    match standard_kind {
        StandardRoomKind::DiamondGoo
        | StandardRoomKind::WalledGoo
        | StandardRoomKind::ThinPillarsGoo
        | StandardRoomKind::ThickPillarsGoo
        | StandardRoomKind::MineLarge => [0.0, 1.0, 0.0],
        StandardRoomKind::MineGiant => [0.0, 0.0, 1.0],
        StandardRoomKind::SewerPipe => [3.0, 2.0, 1.0],
        StandardRoomKind::Ring
        | StandardRoomKind::Segmented
        | StandardRoomKind::Pillars
        | StandardRoomKind::CavesFissure
        | StandardRoomKind::Statues => [9.0, 3.0, 1.0],
        StandardRoomKind::CircleBasin
        | StandardRoomKind::CellBlock
        | StandardRoomKind::CircleWall
        | StandardRoomKind::SegmentedLibrary
        | StandardRoomKind::Skulls => [0.0, 3.0, 1.0],
        StandardRoomKind::Cave
        | StandardRoomKind::CirclePit
        | StandardRoomKind::LibraryRing
        | StandardRoomKind::Ruins
        | StandardRoomKind::Chasm => [4.0, 2.0, 1.0],
        StandardRoomKind::RegionDecoBridge
        | StandardRoomKind::LibraryHall
        | StandardRoomKind::Striped
        | StandardRoomKind::Study => [2.0, 1.0, 0.0],
        StandardRoomKind::Plants | StandardRoomKind::Aquarium => [3.0, 1.0, 0.0],
        StandardRoomKind::Ritual | StandardRoomKind::Platform | StandardRoomKind::Fissure => {
            [6.0, 3.0, 1.0]
        }
        StandardRoomKind::Burned | StandardRoomKind::Minefield => [4.0, 1.0, 0.0],
        StandardRoomKind::SewerBossEntrance
        | StandardRoomKind::SewerBossExit
        | StandardRoomKind::WaterBridge
        | StandardRoomKind::RegionDecoPatch
        | StandardRoomKind::RegionDecoLine
        | StandardRoomKind::ChasmBridge
        | StandardRoomKind::Hallway
        | StandardRoomKind::GrassyGrave
        | StandardRoomKind::SuspiciousChest
        | StandardRoomKind::MineEntrance
        | StandardRoomKind::MineSmall => [1.0, 0.0, 0.0],
    }
}

/// Selects and constructs a standard room using the exact v3.3.8 class table
/// for Sewers, Prison, Caves, City, and Halls.
pub fn create_standard_room(depth: u32, rng: &mut RandomStack) -> Room {
    Room::standard(draw_standard_kind(depth, rng), rng)
}

fn transition_room_classes(depth: u32) -> [StandardRoomKind; 4] {
    match depth {
        1..=5 => [
            StandardRoomKind::WaterBridge,
            StandardRoomKind::RegionDecoPatch,
            StandardRoomKind::Ring,
            StandardRoomKind::CircleBasin,
        ],
        6..=10 => [
            StandardRoomKind::RegionDecoLine,
            StandardRoomKind::ChasmBridge,
            StandardRoomKind::Pillars,
            StandardRoomKind::CellBlock,
        ],
        11..=15 => [
            StandardRoomKind::Cave,
            StandardRoomKind::RegionDecoBridge,
            StandardRoomKind::CavesFissure,
            StandardRoomKind::CircleWall,
        ],
        16..=20 => [
            StandardRoomKind::Hallway,
            StandardRoomKind::Statues,
            StandardRoomKind::LibraryHall,
            StandardRoomKind::LibraryRing,
        ],
        21..=26 => [
            StandardRoomKind::RegionDecoPatch,
            StandardRoomKind::Ruins,
            StandardRoomKind::Chasm,
            StandardRoomKind::Ritual,
        ],
        _ => panic!("regular transition-room table is only defined for depths 1..=26"),
    }
}

/// `EntranceRoom.createEntrance()` across all five regular regions.
pub(crate) fn draw_entrance_kind(depth: u32, rng: &mut RandomStack) -> StandardRoomKind {
    let probabilities: &[f32] = match depth {
        1..=2 => &[4.0, 3.0, 0.0, 0.0],
        3..=26 => &[4.0, 3.0, 2.0, 1.0],
        _ => panic!("regular entrance table is only defined for depths 1..=26"),
    };
    let index = rng
        .chances(probabilities)
        .expect("entrance-room table has positive weight");
    transition_room_classes(depth)[index]
}

pub fn create_entrance_room(depth: u32, rng: &mut RandomStack) -> Room {
    Room::entrance(draw_entrance_kind(depth, rng), rng)
}

pub(crate) fn draw_exit_kind(depth: u32, rng: &mut RandomStack) -> StandardRoomKind {
    let probabilities: &[f32] = match depth {
        1 => &[4.0, 3.0, 0.0, 0.0],
        2..=26 => &[4.0, 3.0, 2.0, 1.0],
        _ => panic!("regular exit table is only defined for depths 1..=26"),
    };
    let index = rng
        .chances(probabilities)
        .expect("exit-room table has positive weight");
    transition_room_classes(depth)[index]
}

/// `ExitRoom.createExit()` across all five regular regions.
pub fn create_exit_room(depth: u32, rng: &mut RandomStack) -> Room {
    Room::exit(draw_exit_kind(depth, rng), rng)
}

/// `ConnectionRoom.createRoom()` across all five regular regions.
pub fn create_connection_room(depth: u32, rng: &mut RandomStack) -> Room {
    let probabilities: &[f32] = match depth {
        1..=4 => &[20.0, 1.0, 0.0, 2.0, 2.0, 1.0],
        5 | 21 => &[20.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        6..=10 => &[0.0, 0.0, 22.0, 3.0, 0.0, 0.0],
        11..=15 => &[12.0, 0.0, 0.0, 5.0, 5.0, 3.0],
        16..=20 => &[0.0, 0.0, 18.0, 3.0, 3.0, 1.0],
        22..=26 => &[15.0, 4.0, 0.0, 2.0, 3.0, 2.0],
        _ => panic!("regular connection-room table is only defined for depths 1..=26"),
    };
    let index = rng
        .chances(probabilities)
        .expect("connection-room table has positive weight");
    let kind = [
        ConnectionRoomKind::Tunnel,
        ConnectionRoomKind::Bridge,
        ConnectionRoomKind::Perimeter,
        ConnectionRoomKind::Walkway,
        ConnectionRoomKind::RingTunnel,
        ConnectionRoomKind::RingBridge,
    ][index];
    Room::connection(kind)
}

/// Constructs graph metadata for a quest room selected by its quest state.
pub fn create_quest_room(kind: QuestRoomKind, rng: &mut RandomStack) -> Room {
    Room::quest(kind, rng)
}

#[must_use]
fn two_rooms_mut(rooms: &mut [Room], first: RoomId, second: RoomId) -> (&mut Room, &mut Room) {
    assert_ne!(first, second, "a room cannot connect to itself");
    if first < second {
        let (left, right) = rooms.split_at_mut(second);
        (&mut left[first], &mut right[0])
    } else {
        let (left, right) = rooms.split_at_mut(first);
        (&mut right[0], &mut left[second])
    }
}

/// `Room.addNeigbour`, retaining the upstream misspelling only in this note.
pub fn add_neighbour(rooms: &mut [Room], first: RoomId, second: RoomId) -> bool {
    if rooms[first].neighbours.contains(&second) {
        return true;
    }
    let intersection = rooms[first].bounds.intersect(rooms[second].bounds);
    if (intersection.width() == 0 && intersection.height() >= 2)
        || (intersection.height() == 0 && intersection.width() >= 2)
    {
        let (first_room, second_room) = two_rooms_mut(rooms, first, second);
        first_room.neighbours.push(second);
        second_room.neighbours.push(first);
        true
    } else {
        false
    }
}

/// Counts connected rooms on one side using `LinkedHashMap` iteration order.
#[must_use]
pub fn current_connections(rooms: &[Room], room: RoomId, direction: Direction) -> i32 {
    if direction == Direction::All {
        return i32::try_from(rooms[room].connected.len()).unwrap_or(i32::MAX);
    }
    let mut total = 0_i32;
    for connection in &rooms[room].connected {
        let intersection = rooms[room].bounds.intersect(rooms[connection.room].bounds);
        let matches = match direction {
            Direction::Left => {
                intersection.width() == 0 && intersection.left == rooms[room].bounds.left
            }
            Direction::Top => {
                intersection.height() == 0 && intersection.top == rooms[room].bounds.top
            }
            Direction::Right => {
                intersection.width() == 0 && intersection.right == rooms[room].bounds.right
            }
            Direction::Bottom => {
                intersection.height() == 0 && intersection.bottom == rooms[room].bounds.bottom
            }
            Direction::All => unreachable!(),
        };
        if matches {
            total = total.wrapping_add(1);
        }
    }
    total
}

#[must_use]
pub fn remaining_connections(rooms: &[Room], room: RoomId, direction: Direction) -> i32 {
    if current_connections(rooms, room, Direction::All)
        >= rooms[room].max_connections(Direction::All)
    {
        0
    } else {
        rooms[room]
            .max_connections(direction)
            .wrapping_sub(current_connections(rooms, room, direction))
    }
}

/// `Room.canConnect(int direction)`, including the v4.0.0 `MassGraveRoom`
/// override that only admits connections through its bottom wall.
#[must_use]
pub fn can_connect_direction(rooms: &[Room], room: RoomId, direction: Direction) -> bool {
    if matches!(rooms[room].kind, RoomKind::Quest(QuestRoomKind::MassGrave))
        && direction != Direction::Bottom
    {
        return false;
    }
    let total = i32::try_from(rooms[room].connected.len()).unwrap_or(i32::MAX);
    let max_all = rooms[room].max_connections(Direction::All);
    if total >= max_all {
        return false;
    }
    if direction == Direction::All {
        return true;
    }
    let max_dir = rooms[room].max_connections(direction);
    if total < max_dir {
        return true;
    }
    current_connections(rooms, room, direction) < max_dir
}

fn pair_disallowed_directed(rooms: &[Room], first: RoomId, second: RoomId) -> bool {
    if rooms[first].kind == RoomKind::Secret(SecretRoomKind::RatKing) && rooms[second].is_entrance()
    {
        return true;
    }
    if matches!(
        rooms[first].kind,
        RoomKind::Quest(QuestRoomKind::Blacksmith)
    ) && rooms[second].is_exit()
    {
        return true;
    }
    if matches!(
        rooms[first].kind,
        RoomKind::Special(SpecialRoomKind::DemonSpawner)
    ) && rooms[second].is_exit()
    {
        return true;
    }
    if matches!(rooms[first].kind, RoomKind::Quest(QuestRoomKind::MassGrave)) {
        if rooms[second].is_entrance() {
            return true;
        }
        // MassGraveRoom requires at least three intervening rooms. Keep the
        // exact nested LinkedHashMap traversal rather than replacing it with
        // a general graph-distance calculation.
        for first_hop in &rooms[second].connected {
            if rooms[first_hop.room].is_entrance() {
                return true;
            }
            for second_hop in &rooms[first_hop.room].connected {
                if rooms[second_hop.room].is_entrance() {
                    return true;
                }
                for third_hop in &rooms[second_hop.room].connected {
                    if rooms[third_hop.room].is_entrance() {
                        return true;
                    }
                }
            }
        }
    }
    (rooms[first].is_exit() && rooms[second].is_entrance())
        || (rooms[first].is_entrance() && rooms[second].is_exit())
}

#[inline]
fn direction_allows_connection(
    rooms: &[Room],
    first: RoomId,
    second: RoomId,
    intersection: Rect,
) -> bool {
    if intersection.width() == 0 && intersection.left == rooms[first].bounds.left {
        can_connect_direction(rooms, first, Direction::Left)
            && can_connect_direction(rooms, second, Direction::Right)
    } else if intersection.height() == 0 && intersection.top == rooms[first].bounds.top {
        can_connect_direction(rooms, first, Direction::Top)
            && can_connect_direction(rooms, second, Direction::Bottom)
    } else if intersection.width() == 0 && intersection.right == rooms[first].bounds.right {
        can_connect_direction(rooms, first, Direction::Right)
            && can_connect_direction(rooms, second, Direction::Left)
    } else if intersection.height() == 0 && intersection.bottom == rooms[first].bounds.bottom {
        can_connect_direction(rooms, first, Direction::Bottom)
            && can_connect_direction(rooms, second, Direction::Top)
    } else {
        false
    }
}

/// `Room.canConnect(Room)`, including candidate point iteration and any draws
/// made by point-specific overrides.
pub fn can_connect_rooms(
    rooms: &[Room],
    first: RoomId,
    second: RoomId,
    rng: &mut RandomStack,
) -> bool {
    if pair_disallowed_directed(rooms, first, second) {
        return false;
    }

    let intersection = rooms[first].bounds.intersect(rooms[second].bounds);
    if rooms[first].has_ordinary_connect_points()
        && rooms[second].has_ordinary_connect_points()
        && !rooms[first].bounds.is_empty()
        && !rooms[second].bounds.is_empty()
    {
        if !((intersection.width() == 0 && intersection.height() >= 2)
            || (intersection.height() == 0 && intersection.width() >= 2))
        {
            return false;
        }
        return direction_allows_connection(rooms, first, second, intersection);
    }

    let mut found_point = false;
    for point in intersection.points() {
        if rooms[first].can_connect_point(point, rng) && rooms[second].can_connect_point(point, rng)
        {
            found_point = true;
            break;
        }
    }
    if !found_point {
        return false;
    }

    direction_allows_connection(rooms, first, second, intersection)
}

/// `Room.connect`, preserving connection insertion order in both rooms.
pub fn connect_rooms(
    rooms: &mut [Room],
    first: RoomId,
    second: RoomId,
    rng: &mut RandomStack,
) -> bool {
    let neighbours =
        rooms[first].neighbours.contains(&second) || add_neighbour(rooms, first, second);
    if !neighbours || rooms[first].connection_to(second).is_some() {
        return false;
    }
    if !rooms[first].connect_point_uses_rng() && !rooms[second].connect_point_uses_rng() {
        if pair_disallowed_directed(rooms, first, second)
            || pair_disallowed_directed(rooms, second, first)
        {
            return false;
        }
        let intersection = rooms[first].bounds.intersect(rooms[second].bounds);
        if !direction_allows_connection(rooms, first, second, intersection) {
            return false;
        }
        let ordinary_ok = rooms[first].has_ordinary_connect_points()
            && rooms[second].has_ordinary_connect_points()
            && !rooms[first].bounds.is_empty()
            && !rooms[second].bounds.is_empty()
            && ((intersection.width() == 0 && intersection.height() >= 2)
                || (intersection.height() == 0 && intersection.width() >= 2));
        if !ordinary_ok {
            let mut found_point = false;
            for point in intersection.points() {
                if rooms[first].can_connect_point(point, rng)
                    && rooms[second].can_connect_point(point, rng)
                {
                    found_point = true;
                    break;
                }
            }
            if !found_point {
                return false;
            }
        }
    } else if !can_connect_rooms(rooms, first, second, rng)
        || !can_connect_rooms(rooms, second, first, rng)
    {
        return false;
    }
    let (first_room, second_room) = two_rooms_mut(rooms, first, second);
    first_room.connected.push(RoomConnection {
        room: second,
        door: None,
    });
    second_room.connected.push(RoomConnection {
        room: first,
        door: None,
    });
    true
}

/// `Room.clearConnections`, removing reverse entries without disturbing the
/// relative order of any surviving entries.
pub fn clear_connections(rooms: &mut [Room], room: RoomId) {
    while let Some(neighbour) = rooms[room].neighbours.pop() {
        rooms[neighbour]
            .neighbours
            .retain(|&candidate| candidate != room);
    }

    while let Some(entry) = rooms[room].connected.pop() {
        rooms[entry.room]
            .connected
            .retain(|other| other.room != room);
    }
}

/// Clears graph links on an initial room list between builder retries.
pub fn clear_all_connections(rooms: &mut [Room]) {
    for room in rooms {
        room.neighbours.clear();
        room.connected.clear();
    }
}

/// Reproduces `RegularPainter.placeDoors` for an explicit room traversal
/// order. The same door value is written to both sides of each edge.
///
/// # Errors
///
/// Returns the room pair when their intersection contains no mutually valid
/// door point, matching the upstream painter's reported generation failure.
pub fn place_doors_in_order(
    rooms: &mut [Room],
    order: &[RoomId],
    rng: &mut RandomStack,
) -> Result<(), (RoomId, RoomId)> {
    for &room in order {
        let count = rooms[room].connected.len();
        for ci in 0..count {
            let entry = rooms[room].connected[ci];
            if entry.door.is_some() {
                continue;
            }
            let neighbour = entry.room;
            let intersection = rooms[room].bounds.intersect(rooms[neighbour].bounds);
            let door_point = if rooms[room].has_ordinary_connect_points()
                && rooms[neighbour].has_ordinary_connect_points()
                && !rooms[room].bounds.is_empty()
                && !rooms[neighbour].bounds.is_empty()
                && intersection.width() == 0
                && intersection.height() >= 2
            {
                let pick = rng.int_bound(intersection.height().wrapping_sub(1));
                Point::new(
                    intersection.left,
                    intersection.top.wrapping_add(1).wrapping_add(pick),
                )
            } else if rooms[room].has_ordinary_connect_points()
                && rooms[neighbour].has_ordinary_connect_points()
                && !rooms[room].bounds.is_empty()
                && !rooms[neighbour].bounds.is_empty()
                && intersection.height() == 0
                && intersection.width() >= 2
            {
                let pick = rng.int_bound(intersection.width().wrapping_sub(1));
                Point::new(
                    intersection.left.wrapping_add(1).wrapping_add(pick),
                    intersection.top,
                )
            } else {
                let mut stack_candidates = [Point::default(); 32];
                let mut stack_len = 0_usize;
                let mut overflow: Vec<Point> = Vec::new();
                for point in intersection.points() {
                    if rooms[room].can_connect_point(point, rng)
                        && rooms[neighbour].can_connect_point(point, rng)
                    {
                        if overflow.is_empty() && stack_len < stack_candidates.len() {
                            stack_candidates[stack_len] = point;
                            stack_len += 1;
                        } else {
                            if overflow.is_empty() {
                                overflow.extend_from_slice(&stack_candidates[..stack_len]);
                            }
                            overflow.push(point);
                        }
                    }
                }
                let candidates = if overflow.is_empty() {
                    &stack_candidates[..stack_len]
                } else {
                    overflow.as_slice()
                };
                if candidates.is_empty() {
                    return Err((room, neighbour));
                }
                let candidate = usize::try_from(rng.int_bound(
                    i32::try_from(candidates.len()).expect("door candidate count exceeds Java int"),
                ))
                .expect("Random.Int is non-negative");
                candidates[candidate]
            };
            let door = Door::new(door_point);
            rooms[room].connected[ci].door = Some(door);
            rooms[neighbour]
                .connection_to_mut(room)
                .expect("reverse connection disappeared")
                .door = Some(door);
        }
    }
    Ok(())
}

/// Convenience form for an unshuffled room list.
///
/// # Errors
///
/// Returns the room pair when a connected edge has no valid door point.
pub fn place_doors(rooms: &mut [Room], rng: &mut RandomStack) -> Result<(), (RoomId, RoomId)> {
    let order: Vec<RoomId> = (0..rooms.len()).collect();
    place_doors_in_order(rooms, &order, rng)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_dimensions_are_inclusive_and_connections_are_ordered() {
        let mut rng = RandomStack::with_base_seed(0);
        let mut rooms = vec![
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
        ];
        for room in &mut rooms {
            assert!(room.force_size(5, 5, &mut rng));
        }
        rooms[0].set_position(0, 0);
        rooms[1].set_position(4, 0);
        rooms[2].set_position(0, 4);
        assert_eq!((rooms[0].width(), rooms[0].height()), (5, 5));

        assert!(connect_rooms(&mut rooms, 0, 2, &mut rng));
        assert!(connect_rooms(&mut rooms, 0, 1, &mut rng));
        assert_eq!(
            rooms[0]
                .connected
                .iter()
                .map(|entry| entry.room)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(current_connections(&rooms, 0, Direction::Right), 1);
        assert_eq!(current_connections(&rooms, 0, Direction::Bottom), 1);
    }

    #[test]
    fn entrance_and_exit_never_connect_directly() {
        let mut rng = RandomStack::with_base_seed(123);
        let mut rooms = vec![
            create_entrance_room(1, &mut rng),
            create_exit_room(1, &mut rng),
        ];
        assert!(rooms[0].force_size(7, 7, &mut rng));
        assert!(rooms[1].force_size(7, 7, &mut rng));
        rooms[1].set_position(6, 0);
        assert!(!connect_rooms(&mut rooms, 0, 1, &mut rng));
    }

    #[test]
    fn standard_constructor_and_category_redraw_match_java_reference() {
        // Captured from v3.3.8 `Random.pushGenerator(0x123456789abcdefL)`:
        // createRoom type, constructor category, then setSizeCat(3).
        let mut rng = RandomStack::with_base_seed(0);
        rng.push(0x0123_4567_89ab_cdef);
        let mut room = create_standard_room(2, &mut rng);
        assert_eq!(room.kind, RoomKind::Standard(StandardRoomKind::Ring));
        assert_eq!(room.size_category, Some(SizeCategory::Normal));
        assert!(room.set_size_category_for_value(3, &mut rng));
        assert_eq!(room.size_category, Some(SizeCategory::Normal));
    }

    #[test]
    fn door_candidates_follow_rect_x_then_y_order() {
        let mut rng = RandomStack::with_base_seed(99);
        let mut rooms = vec![
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
        ];
        assert!(rooms[0].force_size(5, 5, &mut rng));
        assert!(rooms[1].force_size(5, 5, &mut rng));
        rooms[1].set_position(4, 0);
        assert!(connect_rooms(&mut rooms, 0, 1, &mut rng));
        place_doors(&mut rooms, &mut rng).unwrap();
        let first = rooms[0].connected[0].door.unwrap();
        let reverse = rooms[1].connected[0].door.unwrap();
        assert_eq!(first, reverse);
        assert_eq!(first.point.x, 4);
        assert!((1..=3).contains(&first.point.y));
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One table-driven fixture pins every regional Java factory.
    fn regional_factories_match_pinned_java_vectors() {
        let expected = [
            (
                6,
                (StandardRoomKind::Segmented, SizeCategory::Normal, 8, 9),
                (StandardRoomKind::CellBlock, SizeCategory::Large, 10, 13),
                (StandardRoomKind::RegionDecoLine, SizeCategory::Normal, 8, 8),
                (ConnectionRoomKind::Perimeter, 6, 6),
            ),
            (
                11,
                (
                    StandardRoomKind::RegionDecoBridge,
                    SizeCategory::Normal,
                    6,
                    8,
                ),
                (StandardRoomKind::CircleWall, SizeCategory::Large, 11, 13),
                (StandardRoomKind::Cave, SizeCategory::Large, 11, 12),
                (ConnectionRoomKind::Tunnel, 6, 6),
            ),
            (
                16,
                (StandardRoomKind::LibraryHall, SizeCategory::Normal, 8, 9),
                (StandardRoomKind::LibraryRing, SizeCategory::Large, 13, 14),
                (StandardRoomKind::Hallway, SizeCategory::Normal, 7, 7),
                (ConnectionRoomKind::Perimeter, 6, 6),
            ),
            (
                21,
                (
                    StandardRoomKind::RegionDecoPatch,
                    SizeCategory::Normal,
                    6,
                    8,
                ),
                (StandardRoomKind::Ritual, SizeCategory::Large, 10, 13),
                (
                    StandardRoomKind::RegionDecoPatch,
                    SizeCategory::Normal,
                    8,
                    8,
                ),
                (ConnectionRoomKind::Tunnel, 6, 6),
            ),
        ];

        for (depth, standard, entrance, exit, connection) in expected {
            let mut rng = RandomStack::with_base_seed(0);
            rng.push(0x0123_4567_89ab_cdef);
            let mut standard_room = create_standard_room(depth, &mut rng);
            assert!(standard_room.set_size(&mut rng));
            assert_eq!(
                (
                    standard_room.kind,
                    standard_room.size_category,
                    standard_room.width(),
                    standard_room.height()
                ),
                (
                    RoomKind::Standard(standard.0),
                    Some(standard.1),
                    standard.2,
                    standard.3
                )
            );
            let mut entrance_room = create_entrance_room(depth, &mut rng);
            assert!(entrance_room.set_size(&mut rng));
            assert_eq!(
                (
                    entrance_room.kind,
                    entrance_room.size_category,
                    entrance_room.width(),
                    entrance_room.height()
                ),
                (
                    RoomKind::Entrance(entrance.0),
                    Some(entrance.1),
                    entrance.2,
                    entrance.3
                )
            );
            let mut exit_room = create_exit_room(depth, &mut rng);
            assert!(exit_room.set_size(&mut rng));
            assert_eq!(
                (
                    exit_room.kind,
                    exit_room.size_category,
                    exit_room.width(),
                    exit_room.height()
                ),
                (RoomKind::Exit(exit.0), Some(exit.1), exit.2, exit.3)
            );
            let mut connection_room = create_connection_room(depth, &mut rng);
            assert!(connection_room.set_size(&mut rng));
            assert_eq!(
                (
                    connection_room.kind,
                    connection_room.width(),
                    connection_room.height()
                ),
                (
                    RoomKind::Connection(connection.0),
                    connection.1,
                    connection.2
                )
            );
            assert_eq!(rng.int(), 18_341_899);
        }
    }

    #[test]
    fn quest_room_graph_metadata_matches_pinned_java_vector() {
        let mut rng = RandomStack::with_base_seed(0);
        rng.push(0x0123_4567_89ab_cdef);
        let mut rooms = [
            create_quest_room(QuestRoomKind::MassGrave, &mut rng),
            create_quest_room(QuestRoomKind::RitualSite, &mut rng),
            create_quest_room(QuestRoomKind::RotGarden, &mut rng),
            create_quest_room(QuestRoomKind::Blacksmith, &mut rng),
            create_quest_room(QuestRoomKind::AmbitiousImp, &mut rng),
        ];
        for room in &mut rooms {
            assert!(room.set_size(&mut rng));
        }
        assert_eq!(
            rooms.map(|room| (
                room.kind,
                room.size_category,
                room.width(),
                room.height(),
                room.max_connections(Direction::All)
            )),
            [
                (RoomKind::Quest(QuestRoomKind::MassGrave), None, 11, 10, 1),
                (
                    RoomKind::Quest(QuestRoomKind::RitualSite),
                    Some(SizeCategory::Normal),
                    10,
                    10,
                    16
                ),
                (RoomKind::Quest(QuestRoomKind::RotGarden), None, 10, 10, 1),
                (
                    RoomKind::Quest(QuestRoomKind::Blacksmith),
                    Some(SizeCategory::Normal),
                    9,
                    9,
                    16
                ),
                (RoomKind::Quest(QuestRoomKind::AmbitiousImp), None, 9, 9, 1),
            ]
        );
        assert_eq!(rng.int(), -504_935_820);
    }

    #[test]
    fn beta4_quest_door_rules_are_independent_of_room_position() {
        let mut rng = RandomStack::with_base_seed(0);
        for top in [0, 2, 4, 20] {
            let mut smith = create_quest_room(QuestRoomKind::Blacksmith, &mut rng);
            smith.bounds = Rect::new(3, top, 12, top + 9);
            assert_eq!(smith.max_connections(Direction::Top), 1);
            assert_eq!(smith.max_connections(Direction::Bottom), 4);
            assert_eq!(smith.max_connections(Direction::All), 16);

            let mut ritual = create_quest_room(QuestRoomKind::RitualSite, &mut rng);
            ritual.bounds = smith.bounds;
            assert_eq!((ritual.min_width(), ritual.min_height()), (10, 10));
            for offset in 1..9 {
                assert_eq!(
                    ritual.can_connect_point(Point::new(3 + offset, top), &mut rng),
                    offset != 3 && offset != 6,
                );
                assert!(ritual.can_connect_point(Point::new(3 + offset, top + 9), &mut rng));
            }
        }
    }

    #[test]
    fn quest_room_connection_overrides_match_java_graph_rules() {
        let mut rng = RandomStack::with_base_seed(7);
        let mut rooms = vec![
            create_entrance_room(6, &mut rng),
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
            create_quest_room(QuestRoomKind::MassGrave, &mut rng),
            create_exit_room(11, &mut rng),
            create_quest_room(QuestRoomKind::Blacksmith, &mut rng),
        ];
        rooms[3].connected.push(RoomConnection {
            room: 2,
            door: None,
        });
        rooms[2].connected.push(RoomConnection {
            room: 1,
            door: None,
        });
        rooms[1].connected.push(RoomConnection {
            room: 0,
            door: None,
        });
        assert!(!can_connect_rooms(&rooms, 4, 3, &mut rng));
        assert!(!can_connect_rooms(&rooms, 6, 5, &mut rng));

        rooms[1].connected.clear();
        rooms[4].bounds = Rect::new(4, 0, 10, 6);
        // v4.0.0 MassGraveRoom only connects through its bottom wall.
        rooms[3].bounds = Rect::new(0, 0, 4, 4);
        assert!(!can_connect_rooms(&rooms, 4, 3, &mut rng));
        rooms[3].bounds = Rect::new(4, 6, 8, 10);
        assert!(can_connect_rooms(&rooms, 4, 3, &mut rng));
    }

    #[test]
    fn ordinary_room_fast_connect_and_doors_match_point_scan() {
        let mut rng = RandomStack::with_base_seed(0xD004_5CA7);
        for case in 0..256 {
            let mut a = Room::connection(ConnectionRoomKind::Tunnel);
            let mut b = Room::connection(ConnectionRoomKind::Tunnel);
            let ax = rng.int_range(-10, 10);
            let ay = rng.int_range(-10, 10);
            let aw = rng.int_range(3, 12);
            let ah = rng.int_range(3, 12);
            a.bounds = Rect::new(ax, ay, ax + aw, ay + ah);
            let bw = rng.int_range(3, 12);
            let bh = rng.int_range(3, 12);
            let (bx, by) = match case % 5 {
                0 => (ax + aw, ay + rng.int_range(-bh + 1, ah - 1)),
                1 => (ax - bw, ay + rng.int_range(-bh + 1, ah - 1)),
                2 => (ax + rng.int_range(-bw + 1, aw - 1), ay + ah),
                3 => (ax + rng.int_range(-bw + 1, aw - 1), ay - bh),
                _ => (rng.int_range(-10, 10), rng.int_range(-10, 10)),
            };
            b.bounds = Rect::new(bx, by, bx + bw, by + bh);
            let mut rooms = vec![a, b];
            let intersection = rooms[0].bounds.intersect(rooms[1].bounds);
            let mut scan_rng = RandomStack::with_base_seed(i64::from(case));
            let candidates: Vec<Point> = intersection
                .points()
                .filter(|&point| {
                    rooms[0].can_connect_point(point, &mut scan_rng)
                        && rooms[1].can_connect_point(point, &mut scan_rng)
                })
                .collect();
            let expected_connect =
                !candidates.is_empty() && direction_allows_connection(&rooms, 0, 1, intersection);
            let mut fast_rng = RandomStack::with_base_seed(i64::from(case));
            assert_eq!(
                can_connect_rooms(&rooms, 0, 1, &mut fast_rng),
                expected_connect,
                "case {case}"
            );
            assert_eq!(
                connect_rooms(&mut rooms, 0, 1, &mut fast_rng),
                expected_connect,
                "connect case {case}"
            );
            if expected_connect {
                let seed = rng.long();
                let mut door_rng = RandomStack::with_base_seed(seed);
                let mut ref_rng = RandomStack::with_base_seed(seed);
                place_doors_in_order(&mut rooms, &[0], &mut door_rng).unwrap();
                let count = i32::try_from(candidates.len()).unwrap();
                let picked = usize::try_from(ref_rng.int_bound(count)).unwrap();
                let expected_point = candidates[picked];
                assert_eq!(rooms[0].connected[0].door.unwrap().point, expected_point);
                assert_eq!(rooms[1].connected[0].door.unwrap().point, expected_point);
                assert_eq!(door_rng.current_generator(), ref_rng.current_generator());
            }
        }
    }

    #[test]
    fn dimension_lookup_tables_match_reference_rules() {
        for &kind in &ALL_STANDARD_KINDS {
            for cat in [
                SizeCategory::Normal,
                SizeCategory::Large,
                SizeCategory::Giant,
            ] {
                let base = cat.min_dimension();
                let mut std_min = match kind {
                    StandardRoomKind::MineLarge => 11,
                    StandardRoomKind::SewerBossEntrance
                    | StandardRoomKind::SewerPipe
                    | StandardRoomKind::Ring
                    | StandardRoomKind::Segmented
                    | StandardRoomKind::Pillars
                    | StandardRoomKind::CavesFissure
                    | StandardRoomKind::Statues
                    | StandardRoomKind::Skulls
                    | StandardRoomKind::LibraryHall
                    | StandardRoomKind::Aquarium
                    | StandardRoomKind::Study
                    | StandardRoomKind::MineEntrance => base.max(7),
                    StandardRoomKind::RegionDecoPatch
                    | StandardRoomKind::WaterBridge
                    | StandardRoomKind::RegionDecoLine
                    | StandardRoomKind::Cave
                    | StandardRoomKind::RegionDecoBridge
                    | StandardRoomKind::ChasmBridge
                    | StandardRoomKind::Hallway
                    | StandardRoomKind::Chasm
                    | StandardRoomKind::Plants
                    | StandardRoomKind::Fissure
                    | StandardRoomKind::SuspiciousChest
                    | StandardRoomKind::MineGiant => base.max(5),
                    StandardRoomKind::SewerBossExit | StandardRoomKind::CirclePit => base.max(8),
                    StandardRoomKind::LibraryRing | StandardRoomKind::Ritual => base.max(9),
                    StandardRoomKind::Platform | StandardRoomKind::MineSmall => base.max(6),
                    StandardRoomKind::CircleBasin => base + 1,
                    _ => base,
                };
                let std_room = Room::with_category(RoomKind::Standard(kind), Some(cat));
                assert_eq!(std_room.min_width(), std_min, "{kind:?} {cat:?} std");
                assert_eq!(std_room.max_width(), cat.max_dimension());

                std_min = match kind {
                    StandardRoomKind::WaterBridge
                    | StandardRoomKind::RegionDecoPatch
                    | StandardRoomKind::RegionDecoLine
                    | StandardRoomKind::ChasmBridge
                    | StandardRoomKind::Cave
                    | StandardRoomKind::Chasm
                    | StandardRoomKind::Ruins => std_min.max(7),
                    StandardRoomKind::RegionDecoBridge => std_min.max(8),
                    StandardRoomKind::CircleWall => std_min.max(11),
                    StandardRoomKind::LibraryRing => std_min.max(13),
                    _ => std_min,
                };
                for endpoint in [RoomKind::Entrance(kind), RoomKind::Exit(kind)] {
                    let room = Room::with_category(endpoint, Some(cat));
                    assert_eq!(room.min_width(), std_min, "{endpoint:?} {cat:?}");
                    assert_eq!(room.max_width(), cat.max_dimension());
                }
            }
        }
        let mut shop = Room::special(SpecialRoomKind::Shop);
        assert_eq!(shop.min_width(), 7);
        shop.set_shop_minimum_dimension(9);
        assert_eq!(shop.min_width(), 9);
    }
}
