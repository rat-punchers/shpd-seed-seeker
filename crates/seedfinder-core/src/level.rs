//! Minimal, data-only level state needed while painting regular levels.
//!
//! This mirrors the generation-visible portion of v3.3.8 `Level`: map sizing,
//! terrain flag scratch space, heap/mob occupancy consulted by grass painting,
//! placed traps, and the shuffled room-list order retained by
//! `RegularPainter`.  Rendering, actors, blobs, and persistence intentionally
//! remain outside this layer.

use std::fmt;
use std::ops::{Deref, DerefMut};

use crate::generator::{GeneratedItem, SeedKind};
use crate::geometry::{GridMap, Point, terrain};
pub use crate::level_prelude::Feeling;
use crate::room::RoomId;

#[path = "level_bitboards.rs"]
pub(crate) mod bitboards;

/// Trap classes selected by the regular Sewer painter.
///
/// The enum carries identity only. Constructor-time properties which affect
/// painting are stored in [`TrapSpec`], so later regions can add their own
/// exact tables without reflection.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "json-query", derive(serde::Serialize))]
#[cfg_attr(feature = "json-query", serde(rename_all = "snake_case"))]
#[repr(u8)]
pub enum TrapKind {
    Burning,
    Explosive,
    WornDart,
    PoisonDart,
    Gripping,
    Geyser,
    Chilling,
    Shocking,
    Toxic,
    Alarm,
    Ooze,
    Confusion,
    Flock,
    Summoning,
    Teleportation,
    Gateway,
    Frost,
    Storm,
    Corrosion,
    Blazing,
    Disintegration,
    Rockfall,
    Flashing,
    Guardian,
    Weakening,
    Disarming,
    Warping,
    Cursing,
    Pitfall,
    Distortion,
    Grim,
    GnollRockfall,
    VaultFlame,
}

impl TrapKind {
    /// Whether this trap class destroys dropped items on the same cell in
    /// v3.3.8 `RegularLevel.randomDropCell`.
    #[must_use]
    pub const fn destroys_items(self) -> bool {
        matches!(
            self,
            Self::Burning
                | Self::Blazing
                | Self::Chilling
                | Self::Frost
                | Self::Explosive
                | Self::Disintegration
                | Self::Pitfall
        )
    }
}

/// Generation-visible state produced by constructing a Java `Trap` subclass.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TrapSpec {
    pub kind: TrapKind,
    pub avoids_closed_spaces: bool,
    pub can_be_hidden: bool,
}

impl TrapSpec {
    #[must_use]
    pub const fn new(kind: TrapKind) -> Self {
        Self {
            kind,
            avoids_closed_spaces: false,
            can_be_hidden: true,
        }
    }

    #[must_use]
    pub const fn avoids_closed_spaces(mut self) -> Self {
        self.avoids_closed_spaces = true;
        self
    }

    #[must_use]
    pub const fn cannot_be_hidden(mut self) -> Self {
        self.can_be_hidden = false;
        self
    }
}

/// A trap after `Level.setTrap`, including the visibility chosen by the
/// regular painter.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PlacedTrap {
    pub spec: TrapSpec,
    pub cell: usize,
    pub visible: bool,
    pub active: bool,
}

/// Direct queue identities which can be selected and painted by a later room
/// but have no `Generator` constructor record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectPaintItem {
    IronKey { depth: i32 },
    CrystalKey { depth: i32 },
    GoldenKey { depth: i32 },
    PotionOfInvisibility,
    PotionOfHaste,
    CeremonialCandle,
    Torch,
    Other(&'static str),
}

/// Items which can be placed during room painting. Most are represented by
/// the ordinary generator model; the remaining variants preserve exact
/// `Level.itemsToSpawn` identity across interleaved room painters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaintItem {
    Generated(GeneratedItem),
    ArcaneStylus,
    TrinketCatalyst,
    Direct(DirectPaintItem),
}

impl From<GeneratedItem> for PaintItem {
    fn from(item: GeneratedItem) -> Self {
        Self::Generated(item)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum HeapKind {
    Heap,
    Chest,
    Tomb,
}

/// Inline storage for the 1–4 items in almost every painted heap, spilling to
/// a heap `Vec` only when a single cell accumulates five or more items.
#[derive(Clone)]
pub enum SmallHeapItems {
    Inline { buf: [PaintItem; 4], len: u8 },
    Spilled(Vec<PaintItem>),
}

impl SmallHeapItems {
    #[must_use]
    pub const fn new() -> Self {
        Self::Inline {
            buf: [PaintItem::ArcaneStylus; 4],
            len: 0,
        }
    }

    #[must_use]
    pub const fn one(item: PaintItem) -> Self {
        Self::Inline {
            buf: [item; 4],
            len: 1,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[PaintItem] {
        match self {
            Self::Inline { buf, len } => &buf[..usize::from(*len)],
            Self::Spilled(items) => items.as_slice(),
        }
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [PaintItem] {
        match self {
            Self::Inline { buf, len } => &mut buf[..usize::from(*len)],
            Self::Spilled(items) => items.as_mut_slice(),
        }
    }

    #[inline]
    pub fn push(&mut self, item: PaintItem) {
        match self {
            Self::Inline { buf, len } => {
                let count = usize::from(*len);
                if count < buf.len() {
                    buf[count] = item;
                    *len += 1;
                } else {
                    let mut spilled = Vec::with_capacity(8);
                    spilled.extend_from_slice(buf);
                    spilled.push(item);
                    *self = Self::Spilled(spilled);
                }
            }
            Self::Spilled(items) => items.push(item),
        }
    }
}

impl Default for SmallHeapItems {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for SmallHeapItems {
    type Target = [PaintItem];

    #[inline]
    fn deref(&self) -> &[PaintItem] {
        self.as_slice()
    }
}

impl DerefMut for SmallHeapItems {
    #[inline]
    fn deref_mut(&mut self) -> &mut [PaintItem] {
        self.as_mut_slice()
    }
}

impl<'a> IntoIterator for &'a SmallHeapItems {
    type Item = &'a PaintItem;
    type IntoIter = std::slice::Iter<'a, PaintItem>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl fmt::Debug for SmallHeapItems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.as_slice()).finish()
    }
}

impl PartialEq for SmallHeapItems {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for SmallHeapItems {}

impl PartialEq<[PaintItem]> for SmallHeapItems {
    fn eq(&self, other: &[PaintItem]) -> bool {
        self.as_slice() == other
    }
}

impl PartialEq<&[PaintItem]> for SmallHeapItems {
    fn eq(&self, other: &&[PaintItem]) -> bool {
        self.as_slice() == *other
    }
}

impl<const N: usize> PartialEq<[PaintItem; N]> for SmallHeapItems {
    fn eq(&self, other: &[PaintItem; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialEq<Vec<PaintItem>> for SmallHeapItems {
    fn eq(&self, other: &Vec<PaintItem>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaintHeap {
    pub cell: usize,
    pub kind: HeapKind,
    pub items: SmallHeapItems,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TransitionKind {
    Surface,
    RegularEntrance,
    RegularExit,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PaintTransition {
    pub cell: usize,
    pub kind: TransitionKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaintMob {
    /// Initial actors retained only by the map-only boss and mine generators.
    Initial {
        cell: usize,
        kind: &'static str,
    },
    Piranha {
        cell: usize,
        phantom: bool,
    },
    Mimic {
        cell: usize,
        items: Vec<PaintItem>,
    },
}

impl PaintMob {
    #[must_use]
    pub const fn cell(&self) -> usize {
        match self {
            Self::Piranha { cell, .. } | Self::Mimic { cell, .. } | Self::Initial { cell, .. } => {
                *cell
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PaintPlant {
    pub cell: usize,
    pub seed: SeedKind,
}

/// Operation-order trace for generation-visible side effects of room paint.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaintEvent {
    /// Optional map-only room ordering; ordinary searches never emit it.
    RoomPaint(RoomId),
    Transition(PaintTransition),
    Drop {
        cell: usize,
        kind: HeapKind,
        item: PaintItem,
    },
    Mob(PaintMob),
    Plant(PaintPlant),
    Trap(PlacedTrap),
}

/// Canonical v3.3.8 Sewer trap class table and weights for a main-dungeon
/// floor. The first floor contains only the always-visible worn dart trap.
#[must_use]
pub fn sewer_trap_table(depth: u32) -> (Vec<TrapSpec>, Vec<f32>) {
    if depth == 1 {
        return (
            vec![
                TrapSpec::new(TrapKind::WornDart)
                    .avoids_closed_spaces()
                    .cannot_be_hidden(),
            ],
            vec![1.0],
        );
    }

    (
        vec![
            TrapSpec::new(TrapKind::Chilling),
            TrapSpec::new(TrapKind::Shocking),
            TrapSpec::new(TrapKind::Toxic),
            TrapSpec::new(TrapKind::WornDart)
                .avoids_closed_spaces()
                .cannot_be_hidden(),
            TrapSpec::new(TrapKind::Alarm),
            TrapSpec::new(TrapKind::Ooze),
            TrapSpec::new(TrapKind::Confusion),
            TrapSpec::new(TrapKind::Flock),
            TrapSpec::new(TrapKind::Summoning),
            TrapSpec::new(TrapKind::Teleportation),
            TrapSpec::new(TrapKind::Gateway).avoids_closed_spaces(),
        ],
        vec![4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    )
}

/// Data-only subset of v3.3.8 `Level` used during regular-level painting.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Level {
    pub depth: u32,
    pub feeling: Feeling,
    pub map: GridMap,
    /// Temporary `Level.passable` buffer populated before trap placement.
    pub passable: Vec<bool>,
    /// Occupancy queried by `RegularPainter.paintGrass`.
    pub heap_cells: Vec<bool>,
    /// Occupancy queried by `RegularPainter.paintGrass`.
    pub mob_cells: Vec<bool>,
    pub traps: Vec<PlacedTrap>,
    pub heaps: Vec<PaintHeap>,
    pub mobs: Vec<PaintMob>,
    pub plants: Vec<PaintPlant>,
    pub transitions: Vec<PaintTransition>,
    pub paint_events: Vec<PaintEvent>,
    /// Java shuffles `RegularLevel.rooms` in place before room painting. Room
    /// IDs cannot be physically shuffled in this port without invalidating
    /// graph edges, so this permutation is the authoritative later traversal
    /// order for mob and item generation.
    pub room_order: Vec<RoomId>,
    /// Canonical seed-finder profile sets `SPDSettings.intro()` to false.
    pub intro: bool,
    /// Canonical debug journal state has the searching guide page unlocked.
    pub guide_searching_found: bool,
    pub(crate) journal: crate::journal::JournalProfile,
    /// `Challenges.NO_HERBALISM`: terrain is still converted to grass, but no
    /// plant object is registered.
    pub plants_enabled: bool,
    /// Search mode skips recording `paint_events` when no map observer is attached.
    pub(crate) record_paint_events: bool,
    /// Inline 64×64 bitboards maintained in O(1) for Tier-1 flat execution.
    pub(crate) bits: bitboards::FloorBitboards,
    /// When true and `width <= 64 && height <= 64`, `set_size` skips sizing
    /// legacy `Vec<bool>` occupancy buffers and reads/writes `bits` directly.
    pub(crate) flat_mode: bool,
}

impl Level {
    #[must_use]
    pub fn new(depth: u32, feeling: Feeling) -> Self {
        Self {
            depth,
            feeling,
            map: GridMap::new(0, 0, terrain::WALL),
            passable: Vec::new(),
            heap_cells: Vec::new(),
            mob_cells: Vec::new(),
            traps: Vec::new(),
            heaps: Vec::new(),
            mobs: Vec::new(),
            plants: Vec::new(),
            transitions: Vec::new(),
            paint_events: Vec::new(),
            room_order: Vec::new(),
            intro: false,
            guide_searching_found: true,
            journal: crate::journal::JournalProfile::default(),
            plants_enabled: true,
            record_paint_events: true,
            bits: bitboards::FloorBitboards::new(),
            flat_mode: false,
        }
    }

    /// Resets a pooled `Level` for a new floor without dropping allocated
    /// buffer capacities.
    pub fn reset_for_floor(&mut self, depth: u32, feeling: Feeling, flat_mode: bool) {
        self.depth = depth;
        self.feeling = feeling;
        self.map.width = 0;
        self.map.height = 0;
        self.map.cells.clear();
        self.passable.clear();
        self.heap_cells.clear();
        self.mob_cells.clear();
        self.traps.clear();
        self.heaps.clear();
        self.mobs.clear();
        self.plants.clear();
        self.transitions.clear();
        self.paint_events.clear();
        self.room_order.clear();
        self.intro = false;
        self.guide_searching_found = true;
        self.journal = crate::journal::JournalProfile::default();
        self.plants_enabled = true;
        self.record_paint_events = !flat_mode;
        self.flat_mode = flat_mode;
        self.bits.deactivate();
    }

    #[inline]
    #[must_use]
    pub(crate) const fn use_flat_bits(&self) -> bool {
        self.flat_mode && self.bits.active
    }

    /// `Level.setSize`: allocate the map and painter-visible scratch arrays.
    ///
    /// Generation retries in the game recreate heap, mob, and trap
    /// collections immediately before calling `build`. Clearing those data
    /// here gives one Rust call the same retry boundary.
    ///
    /// # Panics
    ///
    /// Panics if `width` or `height` is negative or if `width * height`
    /// overflows `usize`.
    pub fn set_size(&mut self, width: i32, height: i32) {
        let initial = if self.feeling == Feeling::Chasm {
            terrain::CHASM
        } else {
            terrain::WALL
        };
        assert!(
            width >= 0 && height >= 0,
            "grid dimensions must be non-negative"
        );
        let width_usize = usize::try_from(width).expect("non-negative width");
        let height_usize = usize::try_from(height).expect("non-negative height");
        let length = width_usize
            .checked_mul(height_usize)
            .expect("grid dimensions overflow usize");
        self.map.width = width;
        self.map.height = height;
        self.map.cells.clear();
        self.map.cells.resize(length, initial);
        self.bits.reset(width_usize, height_usize);
        if self.use_flat_bits() {
            self.passable.clear();
            self.heap_cells.clear();
            self.mob_cells.clear();
        } else {
            self.passable.clear();
            self.passable.resize(length, false);
            self.heap_cells.clear();
            self.heap_cells.resize(length, false);
            self.mob_cells.clear();
            self.mob_cells.resize(length, false);
        }
        self.traps.clear();
        self.heaps.clear();
        self.mobs.clear();
        self.plants.clear();
        self.transitions.clear();
        self.paint_events.clear();
    }

    #[must_use]
    pub const fn width(&self) -> i32 {
        self.map.width
    }

    #[must_use]
    pub const fn height(&self) -> i32 {
        self.map.height
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    #[must_use]
    pub fn point_to_cell(&self, point: Point) -> usize {
        self.map.point_to_cell(point)
    }

    #[must_use]
    pub fn tunnel_tile(&self) -> u8 {
        if self.feeling == Feeling::Chasm {
            terrain::EMPTY_SP
        } else {
            terrain::EMPTY
        }
    }

    #[inline]
    pub fn mark_heap(&mut self, cell: usize) {
        if self.bits.active {
            self.bits.set_heap(cell);
        }
        if !self.use_flat_bits() {
            self.heap_cells[cell] = true;
        }
    }

    #[inline]
    #[must_use]
    pub fn has_heap(&self, cell: usize) -> bool {
        if self.use_flat_bits() {
            self.bits.has_heap(cell)
        } else {
            self.heap_cells[cell]
        }
    }

    pub(crate) fn record_actor(&mut self, cell: usize, kind: &'static str) {
        self.add_mob(PaintMob::Initial { cell, kind });
    }

    #[inline]
    pub fn mark_mob(&mut self, cell: usize) {
        if self.bits.active {
            self.bits.set_mob(cell);
        }
        if !self.use_flat_bits() {
            self.mob_cells[cell] = true;
        }
    }

    #[inline]
    #[must_use]
    pub fn has_mob(&self, cell: usize) -> bool {
        if self.use_flat_bits() {
            self.bits.has_mob(cell)
        } else {
            self.mob_cells[cell]
        }
    }

    #[inline]
    #[must_use]
    pub fn has_trap(&self, cell: usize) -> bool {
        if self.bits.active {
            self.bits.has_trap(cell)
        } else {
            self.traps.iter().any(|trap| trap.cell == cell)
        }
    }

    #[inline]
    #[must_use]
    pub fn has_destructive_trap(&self, cell: usize) -> bool {
        if self.bits.active {
            self.bits.has_destructive_trap(cell)
        } else {
            self.traps
                .iter()
                .any(|trap| trap.cell == cell && trap.spec.kind.destroys_items())
        }
    }

    #[inline]
    #[must_use]
    pub fn has_plant(&self, cell: usize) -> bool {
        if self.bits.active {
            self.bits.has_plant(cell)
        } else {
            self.plants.iter().any(|plant| plant.cell == cell)
        }
    }

    #[inline]
    #[must_use]
    pub fn is_occupied_for_grass(&self, cell: usize) -> bool {
        self.has_heap(cell) || self.has_mob(cell)
    }

    pub fn set_trap(&mut self, trap: PlacedTrap) {
        let had_trap = self.bits.active && self.bits.has_trap(trap.cell);
        if self.bits.active {
            self.bits
                .set_trap(trap.cell, trap.spec.kind.destroys_items());
        }
        if had_trap || !self.bits.active {
            if let Some(existing) = self
                .traps
                .iter_mut()
                .find(|existing| existing.cell == trap.cell)
            {
                *existing = trap;
            } else {
                self.traps.push(trap);
            }
        } else {
            self.traps.push(trap);
        }
        if self.record_paint_events {
            self.paint_events.push(PaintEvent::Trap(trap));
        }
    }

    pub fn remove_trap(&mut self, cell: usize) {
        if self.bits.active {
            self.bits.clear_trap(cell);
        }
        self.traps.retain(|trap| trap.cell != cell);
    }

    pub fn drop_item(&mut self, item: PaintItem, cell: usize, kind: HeapKind) {
        let had_heap = self.has_heap(cell);
        self.mark_heap(cell);
        let actual_kind = if had_heap {
            if let Some(heap) = self.heaps.iter_mut().find(|heap| heap.cell == cell) {
                heap.items.push(item);
                if kind != HeapKind::Heap {
                    heap.kind = kind;
                }
                heap.kind
            } else {
                self.heaps.push(PaintHeap {
                    cell,
                    kind,
                    items: SmallHeapItems::one(item),
                });
                kind
            }
        } else {
            self.heaps.push(PaintHeap {
                cell,
                kind,
                items: SmallHeapItems::one(item),
            });
            kind
        };
        if self.record_paint_events {
            self.paint_events.push(PaintEvent::Drop {
                cell,
                kind: actual_kind,
                item,
            });
        }
    }

    pub fn add_mob(&mut self, mob: PaintMob) {
        self.mark_mob(mob.cell());
        if self.record_paint_events {
            self.paint_events.push(PaintEvent::Mob(mob.clone()));
        }
        self.mobs.push(mob);
    }

    pub fn add_plant(&mut self, seed: SeedKind, cell: usize) {
        let had_plant = self.bits.active && self.bits.has_plant(cell);
        if self.bits.active {
            self.bits.set_plant(cell);
        }
        let plant = PaintPlant { cell, seed };
        if had_plant || !self.bits.active {
            if let Some(existing) = self.plants.iter_mut().find(|plant| plant.cell == cell) {
                *existing = plant;
            } else {
                self.plants.push(plant);
            }
        } else {
            self.plants.push(plant);
        }
        if self.record_paint_events {
            self.paint_events.push(PaintEvent::Plant(plant));
        }
    }

    pub fn plant(&mut self, seed: SeedKind, cell: usize) {
        if matches!(
            self.map.cells[cell],
            terrain::HIGH_GRASS
                | terrain::FURROWED_GRASS
                | terrain::EMPTY
                | terrain::EMBERS
                | terrain::EMPTY_DECO
        ) {
            self.map.cells[cell] = terrain::GRASS;
        }
        if !self.plants_enabled {
            return;
        }
        self.add_plant(seed, cell);
    }

    pub fn add_transition(&mut self, cell: usize, kind: TransitionKind) {
        let transition = PaintTransition { cell, kind };
        self.transitions.push(transition);
        if self.record_paint_events {
            self.paint_events.push(PaintEvent::Transition(transition));
        }
    }

    #[must_use]
    pub fn entrance(&self) -> Option<usize> {
        self.transitions.iter().find_map(|transition| {
            matches!(
                transition.kind,
                TransitionKind::Surface | TransitionKind::RegularEntrance
            )
            .then_some(transition.cell)
        })
    }

    #[must_use]
    pub fn exit(&self) -> Option<usize> {
        self.transitions
            .iter()
            .find(|transition| transition.kind == TransitionKind::RegularExit)
            .map(|transition| transition.cell)
    }

    /// Signed `Arrays.hashCode(int[])`, used by the official parity oracle.
    #[must_use]
    pub fn java_map_hash(&self) -> i32 {
        self.map.cells.iter().fold(1_i32, |hash, &cell| {
            hash.wrapping_mul(31).wrapping_add(i32::from(cell))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_size_uses_chasm_only_for_chasm_feeling() {
        let mut ordinary = Level::new(2, Feeling::None);
        ordinary.set_size(3, 2);
        assert_eq!(ordinary.map.cells, vec![terrain::WALL; 6]);

        let mut chasm = Level::new(2, Feeling::Chasm);
        chasm.set_size(3, 2);
        assert_eq!(chasm.map.cells, vec![terrain::CHASM; 6]);
        assert_eq!(chasm.tunnel_tile(), terrain::EMPTY_SP);
    }

    #[test]
    fn sewer_trap_constructor_properties_match_java_classes() {
        let (floor_one, weights) = sewer_trap_table(1);
        assert_eq!(weights, [1.0]);
        assert!(floor_one[0].avoids_closed_spaces);
        assert!(!floor_one[0].can_be_hidden);

        let (later, weights) = sewer_trap_table(2);
        assert_eq!(later.len(), 11);
        assert_eq!(
            weights,
            [4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0]
        );
        assert!(later[3].avoids_closed_spaces);
        assert!(later[10].avoids_closed_spaces);
    }

    #[test]
    fn map_hash_matches_java_arrays_hash_code() {
        let mut level = Level::new(1, Feeling::None);
        level.set_size(2, 2);
        level.map.cells.copy_from_slice(&[1, 4, 29, 16]);
        assert_eq!(level.java_map_hash(), 958_071);
    }

    #[test]
    fn barren_land_keeps_grass_conversion_without_registering_a_plant() {
        let mut level = Level::new(1, Feeling::None);
        level.set_size(3, 3);
        let cell = 4;
        level.map.cells[cell] = terrain::EMPTY;
        level.plants_enabled = false;
        level.plant(SeedKind::Sungrass, cell);
        assert_eq!(level.map.cells[cell], terrain::GRASS);
        assert!(level.plants.is_empty());
        assert!(level.paint_events.is_empty());
    }

    #[test]
    fn planting_converts_java_plantable_terrain_to_grass() {
        let mut level = Level::new(1, Feeling::None);
        level.set_size(6, 1);
        level.map.cells.copy_from_slice(&[
            terrain::HIGH_GRASS,
            terrain::FURROWED_GRASS,
            terrain::EMPTY,
            terrain::EMBERS,
            terrain::EMPTY_DECO,
            terrain::WATER,
        ]);
        for cell in 0..6 {
            level.plant(SeedKind::Sungrass, cell);
        }
        assert_eq!(
            level.map.cells,
            [
                terrain::GRASS,
                terrain::GRASS,
                terrain::GRASS,
                terrain::GRASS,
                terrain::GRASS,
                terrain::WATER,
            ]
        );
    }

    #[test]
    fn small_heap_items_inline_and_spill_semantics() {
        let mut items = SmallHeapItems::one(PaintItem::ArcaneStylus);
        assert!(matches!(items, SmallHeapItems::Inline { len: 1, .. }));
        assert_eq!(items.len(), 1);
        assert_eq!(items, [PaintItem::ArcaneStylus]);

        items.push(PaintItem::TrinketCatalyst);
        items.push(PaintItem::Direct(DirectPaintItem::Torch));
        items.push(PaintItem::Direct(DirectPaintItem::CeremonialCandle));
        assert!(matches!(items, SmallHeapItems::Inline { len: 4, .. }));
        assert_eq!(items.len(), 4);

        // Fifth item spills to heap Vec while keeping exact equality.
        items.push(PaintItem::Direct(DirectPaintItem::PotionOfHaste));
        assert!(matches!(items, SmallHeapItems::Spilled(_)));
        assert_eq!(items.len(), 5);
        assert_eq!(
            items,
            vec![
                PaintItem::ArcaneStylus,
                PaintItem::TrinketCatalyst,
                PaintItem::Direct(DirectPaintItem::Torch),
                PaintItem::Direct(DirectPaintItem::CeremonialCandle),
                PaintItem::Direct(DirectPaintItem::PotionOfHaste),
            ]
        );
    }

    #[test]
    fn floor_bitboards_cell_xy_exact_for_all_widths_up_to_64() {
        let mut bits = bitboards::FloorBitboards::new();
        for w in 1..=bitboards::MAX_DIM {
            bits.reset(w, bitboards::MAX_DIM);
            for y in 0..bitboards::MAX_DIM {
                for x in 0..w {
                    assert_eq!(bits.cell_xy(y * w + x), (x, y), "w={w} x={x} y={y}");
                }
            }
        }
    }

    #[test]
    fn floor_bitboards_build_terrain_flags_matches_level_flags() {
        let mut rng = crate::rng::JavaRandom::new(0x5EED_BEEF);
        let tile_kinds = [
            terrain::CHASM,
            terrain::EMPTY,
            terrain::GRASS,
            terrain::WALL,
            terrain::DOOR,
            terrain::OPEN_DOOR,
            terrain::LOCKED_DOOR,
            terrain::WATER,
            terrain::HIGH_GRASS,
            terrain::SECRET_DOOR,
            terrain::TRAP,
            terrain::STATUE,
            terrain::BOOKSHELF,
            terrain::CRYSTAL_DOOR,
            terrain::REGION_DECO,
        ];
        let mut bits = bitboards::FloorBitboards::new();
        for &(w, h) in &[
            (3, 3),
            (5, 5),
            (17, 19),
            (32, 32),
            (47, 53),
            (63, 64),
            (64, 64),
        ] {
            let mut map = GridMap::new(w, h, terrain::WALL);
            let tile_count = i32::try_from(tile_kinds.len()).unwrap();
            for cell in &mut map.cells {
                let idx = usize::try_from(rng.next_i32_bound(tile_count)).unwrap();
                *cell = tile_kinds[idx];
            }
            let legacy = crate::level_flags::LevelFlags::build_for_generation(&map);
            bits.build_terrain_flags(&map);
            for cell in 0..map.len() {
                assert_eq!(
                    bits.is_passable(cell),
                    legacy.passable[cell],
                    "passable {w}x{h} cell={cell}"
                );
                assert_eq!(
                    bits.is_solid(cell),
                    legacy.solid[cell],
                    "solid {w}x{h} cell={cell}"
                );
                assert_eq!(
                    bits.is_open_space(cell),
                    legacy.open_space[cell],
                    "open_space {w}x{h} cell={cell}"
                );
                let (x, y) = bits.cell_xy(cell);
                assert_eq!(
                    (bits.empty[y] >> x) & 1 != 0,
                    map.cells[cell] == terrain::EMPTY,
                    "empty {w}x{h} cell={cell}"
                );
            }
        }
    }

    #[test]
    fn pooled_level_reset_reuses_capacity_and_separates_heap_and_mob_bits() {
        let mut level = Level::new(1, Feeling::None);
        level.reset_for_floor(1, Feeling::None, true);
        level.set_size(40, 40);
        assert!(level.passable.is_empty());
        assert!(level.heap_cells.is_empty());
        assert!(level.mob_cells.is_empty());

        // Separate heap and mob bitboards.
        level.drop_item(PaintItem::ArcaneStylus, 42, HeapKind::Heap);
        assert!(level.has_heap(42));
        assert!(!level.has_mob(42));
        assert!(level.is_occupied_for_grass(42));
        level.mark_mob(43);
        assert!(level.has_mob(43));
        assert!(!level.has_heap(43));
        assert!(level.is_occupied_for_grass(43));

        // Destructive trap overwrite and removal keep both trap bitboards in sync.
        level.set_trap(PlacedTrap {
            spec: TrapSpec::new(TrapKind::Burning),
            cell: 55,
            visible: true,
            active: true,
        });
        assert!(level.has_trap(55));
        assert!(level.has_destructive_trap(55));
        level.set_trap(PlacedTrap {
            spec: TrapSpec::new(TrapKind::WornDart),
            cell: 55,
            visible: true,
            active: true,
        });
        assert!(level.has_trap(55));
        assert!(!level.has_destructive_trap(55));
        level.remove_trap(55);
        assert!(!level.has_trap(55));
        assert!(!level.has_destructive_trap(55));

        level.add_plant(SeedKind::Sungrass, 60);
        assert!(level.has_plant(60));

        let map_ptr = level.map.cells.as_ptr();
        let map_cap = level.map.cells.capacity();
        let heaps_ptr = level.heaps.as_ptr();
        let heaps_cap = level.heaps.capacity();

        level.reset_for_floor(2, Feeling::Chasm, true);
        level.set_size(32, 32);
        assert_eq!(level.map.cells.as_ptr(), map_ptr);
        assert_eq!(level.map.cells.capacity(), map_cap);
        assert_eq!(level.heaps.as_ptr(), heaps_ptr);
        assert_eq!(level.heaps.capacity(), heaps_cap);
        assert!(!level.has_heap(42));
        assert!(!level.has_mob(43));
        assert!(!level.has_plant(60));
        assert_eq!(level.map.cells[0], terrain::CHASM);
    }
}
