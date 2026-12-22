//! Unified Tier-1 flat floor engine, Phase 4C fused painter, `K=32` region
//! batching, and pooled Imp Vault painting.

#[path = "flat_batch.rs"]
pub mod batch;
#[path = "flat_engine_deco.rs"]
pub(crate) mod deco;
#[path = "flat_engine_deco_halls.rs"]
pub(crate) mod deco_halls;
#[path = "flat_dispatch.rs"]
pub mod dispatch;
#[path = "flat_dispatch_scratch.rs"]
pub(crate) mod dispatch_scratch;
#[path = "flat_floor.rs"]
pub mod floor;
#[path = "flat_floor_helpers.rs"]
pub(crate) mod floor_helpers;
#[path = "flat_floor_support.rs"]
pub(crate) mod floor_support;
#[path = "flat_floor_tier2.rs"]
pub(crate) mod floor_tier2;
#[cfg(test)]
#[path = "flat_gated_tests.rs"]
mod gated_tests;
#[path = "flat_init_rooms.rs"]
pub(crate) mod init_rooms;
#[path = "flat_mobs.rs"]
pub(crate) mod mobs;
#[path = "flat_painter.rs"]
pub mod painter;
#[path = "flat_painter_doors.rs"]
pub(crate) mod painter_doors;
#[path = "flat_painter_traps.rs"]
pub(crate) mod painter_traps;
#[path = "flat_placement.rs"]
pub(crate) mod placement;
#[cfg(test)]
#[path = "flat_floor_tests.rs"]
mod tests;

pub use batch::{
    BATCH_K, generate_batch_flat, generate_batch_flat_out, generate_world_flat,
    generate_world_flat_out,
};
pub use floor::generate_regular_floor_flat;

pub(crate) type ImpCheck<'a> = &'a dyn Fn(&[crate::quests::ImpRewardOption]) -> bool;

use std::fmt;

use bytemuck::Zeroable;

use crate::builder_simd::CollisionSoa;
use crate::flat_abi::{FlatFloorScratch, FlatWorldOut};
use crate::flat_engine::dispatch_scratch::FlatDispatcherScratch;
use crate::flat_engine::placement::FlatPlacementHeap;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, FlatRunParts};
use crate::floor_filters::{FloorRooms, RoomSet};
use crate::generator::GeneratorError;
use crate::geometry::Rect;
use crate::level::Level;
use crate::level_prelude::Feeling;
use crate::model::{FloorFeeling, WorldItem};
use crate::painter::PaintError;
use crate::prison_mobs::PrisonMobsError;
use crate::quest_rooms::QuestPaintEvent;
use crate::quests::QuestError;
use crate::regular_items::{RegularItem, RegularItemsError};
use crate::room::{Room, RoomId, RoomKind};
use crate::secret_rooms::SecretPaintEvent;
use crate::sewer_mob_placement::SewerMobsError;
use crate::shop::ShopError;
use crate::special_consumable::ConsumablePaintEvent;
use crate::special_equipment::{SpecialItem, SpecialPaintEvent};
use crate::special_forced::ForcedPaintEvent;
use crate::trap_pool::TrapScratch;
use crate::vault_floor::{VaultError, VaultHeap};
use crate::vault_loot::VaultItem;
use crate::vault_mobs::VaultMob;
use crate::vault_rooms::VaultRoom;

/// Error returned by the Tier-1 flat painter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FlatPaintError {
    Fallback(FlatFallback),
    Paint(PaintError),
}

impl fmt::Display for FlatPaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fallback(e) => e.fmt(f),
            Self::Paint(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for FlatPaintError {}
impl From<FlatFallback> for FlatPaintError {
    fn from(e: FlatFallback) -> Self {
        Self::Fallback(e)
    }
}
impl From<PaintError> for FlatPaintError {
    fn from(e: PaintError) -> Self {
        Self::Paint(e)
    }
}

/// Error returned by the unified Tier-1 floor and batch drivers.
#[derive(Clone, Debug, PartialEq)]
pub enum FlatFloorError {
    InvalidDepth(u8),
    Fallback(FlatFallback),
    UnsupportedRoom(RoomKind),
    Generator(GeneratorError),
    Quest(QuestError),
    Paint(PaintError),
    SewerMobs(SewerMobsError),
    PrisonMobs(PrisonMobsError),
    RegularItems(RegularItemsError),
    Shop(ShopError),
    Vault(VaultError),
}

impl fmt::Display for FlatFloorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDepth(d) => write!(f, "invalid main-world depth {d}"),
            Self::UnsupportedRoom(k) => write!(f, "unsupported room kind {k:?}"),
            Self::Fallback(e) => e.fmt(f),
            Self::Generator(e) => e.fmt(f),
            Self::Quest(e) => e.fmt(f),
            Self::Paint(e) => e.fmt(f),
            Self::SewerMobs(e) => e.fmt(f),
            Self::PrisonMobs(e) => e.fmt(f),
            Self::RegularItems(e) => e.fmt(f),
            Self::Shop(e) => e.fmt(f),
            Self::Vault(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for FlatFloorError {}

macro_rules! impl_from_err {
    ($($ty:ty => $var:ident),+ $(,)?) => {$(
        impl From<$ty> for FlatFloorError {
            fn from(e: $ty) -> Self { Self::$var(e) }
        }
    )+};
}
impl_from_err!(
    FlatFallback => Fallback, GeneratorError => Generator, QuestError => Quest,
    PaintError => Paint, SewerMobsError => SewerMobs, PrisonMobsError => PrisonMobs,
    RegularItemsError => RegularItems, ShopError => Shop, VaultError => Vault,
);
impl From<FlatPaintError> for FlatFloorError {
    fn from(e: FlatPaintError) -> Self {
        match e {
            FlatPaintError::Fallback(f) => Self::Fallback(f),
            FlatPaintError::Paint(p) => Self::Paint(p),
        }
    }
}

/// Reusable per-worker L1d scratch pool shared across all 20 regular floors,
/// Imp Vaults, and seeds in a batch with zero per-floor `Level` allocations.
pub struct Tier1Pool {
    pub level: Level,
    pub rooms: Vec<Room>,
    pub init_rooms: Vec<Room>,
    pub builder_scratch: BuilderGraphScratch,
    pub floor_scratch: FlatFloorScratch,
    pub(crate) builder_active_soa: CollisionSoa,
    pub(crate) builder_loop_soa: CollisionSoa,
    pub(crate) builder_colliding: Vec<u64>,
    pub(crate) trap_scratch: TrapScratch,
    pub(crate) dispatcher_scratch: FlatDispatcherScratch,
    pub(crate) bridge_spaces: Vec<(RoomId, Rect)>,
    pub(crate) floor_items: Vec<WorldItem>,
    pub(crate) vault_items: Vec<WorldItem>,
    pub(crate) vault_heaps: Vec<VaultHeap>,
    pub(crate) vault_mobs: Vec<VaultMob>,
    pub(crate) vault_flame_traps: Vec<usize>,
    pub(crate) vault_rooms: Vec<VaultRoom>,
    pub(crate) vault_order: Vec<usize>,
    pub(crate) vault_queue: Vec<VaultItem>,
    pub(crate) regular_queue: Vec<RegularItem>,
    pub(crate) special_prizes: Vec<SpecialItem>,
    pub(crate) placement_heaps: Vec<FlatPlacementHeap>,
    pub(crate) equipment_events: Vec<SpecialPaintEvent>,
    pub(crate) consumable_events: Vec<ConsumablePaintEvent>,
    pub(crate) forced_events: Vec<ForcedPaintEvent>,
    pub(crate) secret_events: Vec<SecretPaintEvent>,
    pub(crate) quest_events: Vec<QuestPaintEvent>,
    pub(crate) batch_outs: Vec<Result<FlatWorldOut, FlatFloorError>>,
    pub(crate) batch_parts: Vec<FlatRunParts>,
    pub(crate) gated_items: Vec<WorldItem>,
    pub(crate) gated_feelings: Vec<FloorFeeling>,
    pub(crate) gated_floor_rooms: Vec<FloorRooms>,
}

impl Default for Tier1Pool {
    fn default() -> Self {
        Self::new()
    }
}

impl Tier1Pool {
    #[must_use]
    pub fn new() -> Self {
        let mut level = Level::new(1, Feeling::None);
        level.reset_for_floor(1, Feeling::None, true);
        Self {
            level,
            rooms: Vec::with_capacity(48),
            init_rooms: Vec::with_capacity(32),
            builder_scratch: BuilderGraphScratch::new(),
            floor_scratch: FlatFloorScratch::zeroed(),
            builder_active_soa: CollisionSoa::new(),
            builder_loop_soa: CollisionSoa::new(),
            builder_colliding: Vec::new(),
            trap_scratch: TrapScratch::default(),
            dispatcher_scratch: FlatDispatcherScratch::new(),
            bridge_spaces: Vec::with_capacity(8),
            floor_items: Vec::with_capacity(64),
            vault_items: Vec::with_capacity(32),
            vault_heaps: Vec::new(),
            vault_mobs: Vec::new(),
            vault_flame_traps: Vec::new(),
            vault_rooms: Vec::with_capacity(21),
            vault_order: Vec::with_capacity(21),
            vault_queue: Vec::with_capacity(16),
            regular_queue: Vec::with_capacity(24),
            special_prizes: Vec::with_capacity(24),
            placement_heaps: Vec::with_capacity(64),
            equipment_events: Vec::new(),
            consumable_events: Vec::new(),
            forced_events: Vec::new(),
            secret_events: Vec::new(),
            quest_events: Vec::new(),
            batch_outs: Vec::new(),
            batch_parts: Vec::with_capacity(batch::BATCH_K),
            gated_items: Vec::with_capacity(128),
            gated_feelings: Vec::with_capacity(20),
            gated_floor_rooms: Vec::with_capacity(20),
        }
    }

    pub(crate) fn clear_events(&mut self) {
        self.equipment_events.clear();
        self.consumable_events.clear();
        self.forced_events.clear();
        self.secret_events.clear();
        self.quest_events.clear();
        self.bridge_spaces.clear();
        self.floor_items.clear();
        self.regular_queue.clear();
        self.special_prizes.clear();
    }
}

/// Compact metadata produced by [`generate_regular_floor_flat`].
/// Floor world items are left in `pool.floor_items`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlatFloorSummary {
    pub depth: u8,
    pub feeling: Feeling,
    pub rooms: RoomSet,
    pub alchemy_available: bool,
    pub regular_item_count: usize,
    pub paint_next_choice_group: u16,
}
