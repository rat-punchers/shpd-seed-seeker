//! Zero-`dyn` unified regional room dispatcher and Tier-1 paint trait.

use crate::caves_rooms::CavesRoomDispatcher;
use crate::city_rooms::CityRoomDispatcher;
use crate::flat_engine::dispatch_scratch::FlatDispatcherScratch;
use crate::geometry::{Point, Rect, painter as draw};
use crate::halls_rooms::HallsRoomDispatcher;
use crate::level::Level;
use crate::model::WorldItem;
use crate::painter::RoomPaintDispatch;
use crate::prison_rooms::PrisonRoomDispatcher;
use crate::quest_rooms::{
    QuestLevelPaintContext, QuestPaintEvent, QuestPaintOutcome, QuestPaintState,
    can_merge as quest_can_merge, can_place_grass as quest_can_place_grass,
    can_place_trap as quest_can_place_trap, can_place_water as quest_can_place_water,
    paint_quest_room,
};
use crate::rng::RandomStack;
use crate::room::{Room, RoomId, RoomKind, SpecialRoomKind};
use crate::secret_rooms::{
    SecretLevelPaintContext, SecretPaintEvent, SecretPaintOutcome,
    can_place_grass as secret_can_place_grass, can_place_trap as secret_can_place_trap,
    can_place_water as secret_can_place_water, paint_secret_room,
};
use crate::sewer_floor::{SharedGenerator, SharedPrizes, SharedSewerContent};
use crate::sewer_rooms::SewerRoomDispatcher;
use crate::shop::ShopRunState;
use crate::special_consumable::{
    ConsumableLevelPaintContext, ConsumablePaintEvent, ConsumablePaintOutcome,
    paint_consumable_special,
};
use crate::special_equipment::{
    LevelPaintContext, SpecialPaintEvent, SpecialPaintOutcome, paint_equipment_special,
};
use crate::special_forced::{
    ForcedLevelPaintContext, ForcedPaintEvent, ForcedPaintOutcome, ForcedShopRoomState,
    paint_forced_special,
};

pub use crate::flat_engine::{FlatFloorSummary, Tier1Pool};

/// Static-dispatch Tier-1 painting callbacks (zero `dyn` vtable overhead).
pub(crate) trait FlatPaintDispatch {
    fn paint_room(&mut self, lv: &mut Level, rooms: &mut [Room], r: RoomId, rng: &mut RandomStack);
    fn can_merge(&self, lv: &Level, rooms: &[Room], r: RoomId, o: RoomId, p: Point, t: u8) -> bool;
    fn merge(&mut self, lv: &mut Level, _: &[Room], _: RoomId, _: RoomId, open: Rect, t: u8) {
        draw::fill_rect(&mut lv.map, open, t);
    }
    fn can_place_water(&self, _: &Level, _: &[Room], _: RoomId, _: Point) -> bool {
        true
    }
    fn can_place_grass(&self, _: &Level, _: &[Room], _: RoomId, _: Point) -> bool {
        true
    }
    fn can_place_trap(&self, _: &Level, _: &[Room], _: RoomId, _: Point) -> bool {
        true
    }
}

macro_rules! fwd_reg {
    ($reg:expr, $method:ident($($arg:expr),* $(,)?)) => {
        match $reg {
            FlatRegionRegular::Sewer(d) => d.$method($($arg),*),
            FlatRegionRegular::Prison(d) => d.$method($($arg),*),
            FlatRegionRegular::Caves(d) => d.$method($($arg),*),
            FlatRegionRegular::City(d) => d.$method($($arg),*),
            FlatRegionRegular::Halls(d) => d.$method($($arg),*),
        }
    };
}

/// Static enum over the 5 regional room dispatchers (zero `dyn` vtable).
pub(crate) enum FlatRegionRegular<'a, 'g> {
    Sewer(SewerRoomDispatcher<SharedSewerContent<'a, 'g>>),
    Prison(PrisonRoomDispatcher<SharedSewerContent<'a, 'g>>),
    Caves(CavesRoomDispatcher<SharedSewerContent<'a, 'g>>),
    City(CityRoomDispatcher<SharedSewerContent<'a, 'g>>),
    Halls(HallsRoomDispatcher<SharedSewerContent<'a, 'g>>),
}

impl<'a, 'g> FlatRegionRegular<'a, 'g> {
    pub(crate) fn new_pooled(
        region: usize,
        content: SharedSewerContent<'a, 'g>,
        reveal: f32,
        scratch: &mut FlatDispatcherScratch,
    ) -> Self {
        let mut reg = match region {
            0 => Self::Sewer(SewerRoomDispatcher::new(content).set_revealed_trap_chance(reveal)),
            1 => Self::Prison(PrisonRoomDispatcher::new(content).set_revealed_trap_chance(reveal)),
            2 => Self::Caves(CavesRoomDispatcher::new(content).set_revealed_trap_chance(reveal)),
            3 => Self::City(CityRoomDispatcher::new(content).set_revealed_trap_chance(reveal)),
            _ => Self::Halls(HallsRoomDispatcher::new(content).set_revealed_trap_chance(reveal)),
        };
        reg.swap_scratch(scratch);
        reg
    }

    pub(crate) fn collect_bridge_spaces(&self, count: usize, out: &mut Vec<(RoomId, Rect)>) {
        out.clear();
        match self {
            Self::Sewer(d) => {
                out.extend((0..count).filter_map(|r| d.bridge_space(r).map(|b| (r, b))));
            }
            Self::Prison(d) => {
                out.extend((0..count).filter_map(|r| d.bridge_space(r).map(|b| (r, b))));
            }
            Self::Caves(d) => out.extend((0..count).filter_map(|r| {
                d.bridge_space(r)
                    .or_else(|| d.common.bridge_space(r))
                    .map(|b| (r, b))
            })),
            Self::City(_) | Self::Halls(_) => {}
        }
    }
}

/// Static-dispatch composite painter reusing event and item buffers from [`Tier1Pool`].
pub(crate) struct FlatCompositeDispatcher<'a, 'g, 's, 'p> {
    pub(crate) regular: FlatRegionRegular<'a, 'g>,
    pub(crate) generator: SharedGenerator<'a, 'g>,
    pub(crate) prizes: SharedPrizes<'a>,
    pub(crate) equipment_events: &'p mut Vec<SpecialPaintEvent>,
    pub(crate) consumable_events: &'p mut Vec<ConsumablePaintEvent>,
    pub(crate) forced_events: &'p mut Vec<ForcedPaintEvent>,
    pub(crate) secret_events: &'p mut Vec<SecretPaintEvent>,
    pub(crate) quest_events: &'p mut Vec<QuestPaintEvent>,
    pub(crate) quest_state: QuestPaintState,
    pub(crate) shop_room: ForcedShopRoomState,
    pub(crate) shop_run: &'s mut ShopRunState,
    pub(crate) world_items: &'p mut Vec<WorldItem>,
}

impl FlatPaintDispatch for FlatCompositeDispatcher<'_, '_, '_, '_> {
    fn paint_room(
        &mut self,
        lv: &mut Level,
        rooms: &mut [Room],
        room: RoomId,
        rng: &mut RandomStack,
    ) {
        match rooms[room].kind {
            RoomKind::Entrance(_)
            | RoomKind::Exit(_)
            | RoomKind::Standard(_)
            | RoomKind::Connection(_) => {
                fwd_reg!(&mut self.regular, paint_room(lv, rooms, room, rng));
            }
            RoomKind::Secret(_) => {
                let mut ctx = SecretLevelPaintContext::new(lv, self.secret_events)
                    .with_searchable_out(self.world_items);
                let SecretPaintOutcome::Painted(_) = paint_secret_room(
                    &mut ctx,
                    rooms,
                    room,
                    &mut self.generator,
                    &mut self.prizes,
                    rng,
                )
                .expect("valid secret room") else {
                    unreachable!()
                };
            }
            RoomKind::Quest(_) | RoomKind::Special(SpecialRoomKind::DemonSpawner) => {
                let mut ctx = QuestLevelPaintContext::new(lv, self.quest_events)
                    .with_searchable_out(self.world_items);
                let QuestPaintOutcome::Painted(_) = paint_quest_room(
                    &mut ctx,
                    rooms,
                    room,
                    &mut self.generator,
                    &mut self.prizes,
                    &mut self.quest_state,
                    rng,
                )
                .expect("valid quest room") else {
                    unreachable!()
                };
            }
            RoomKind::Special(_) => {
                let mut ctx = LevelPaintContext::new(lv, self.equipment_events)
                    .with_searchable_out(self.world_items);
                if let SpecialPaintOutcome::Painted(_) = paint_equipment_special(
                    &mut ctx,
                    rooms,
                    room,
                    &mut self.generator,
                    &mut self.prizes,
                    rng,
                )
                .expect("valid equipment room")
                {
                    return;
                }
                let mut ctx = ConsumableLevelPaintContext::new(lv, self.consumable_events)
                    .with_searchable_out(self.world_items);
                if let ConsumablePaintOutcome::Painted(_) = paint_consumable_special(
                    &mut ctx,
                    rooms,
                    room,
                    &mut self.generator,
                    &mut self.prizes,
                    rng,
                )
                .expect("valid consumable room")
                {
                    return;
                }
                let mut item_gen = self.generator.0.borrow_mut();
                let mut ctx = ForcedLevelPaintContext::new(lv, self.forced_events)
                    .with_searchable_out(self.world_items);
                let ForcedPaintOutcome::Painted(_) = paint_forced_special(
                    &mut ctx,
                    rooms,
                    room,
                    &mut item_gen,
                    &mut self.prizes,
                    &mut self.shop_room,
                    self.shop_run,
                    rng,
                )
                .expect("valid forced room") else {
                    unreachable!()
                };
            }
        }
    }

    fn can_merge(&self, lv: &Level, rooms: &[Room], r: RoomId, o: RoomId, p: Point, t: u8) -> bool {
        match rooms[r].kind {
            RoomKind::Quest(_) | RoomKind::Special(SpecialRoomKind::DemonSpawner) => {
                quest_can_merge(lv, rooms, r, p)
            }
            RoomKind::Special(_) | RoomKind::Secret(_) => false,
            _ => fwd_reg!(&self.regular, can_merge(lv, rooms, r, o, p, t)),
        }
    }

    fn merge(&mut self, lv: &mut Level, rooms: &[Room], r: RoomId, o: RoomId, open: Rect, t: u8) {
        if matches!(rooms[r].kind, RoomKind::Quest(_) | RoomKind::Special(_)) {
            draw::fill_rect(&mut lv.map, open, t);
            return;
        }
        fwd_reg!(&mut self.regular, merge(lv, rooms, r, o, open, t));
    }

    fn can_place_water(&self, lv: &Level, rooms: &[Room], r: RoomId, p: Point) -> bool {
        match rooms[r].kind {
            k @ RoomKind::Secret(_) => secret_can_place_water(k),
            RoomKind::Quest(_) | RoomKind::Special(SpecialRoomKind::DemonSpawner) => {
                quest_can_place_water(rooms, r, p)
            }
            RoomKind::Special(SpecialRoomKind::CrystalPath) => false,
            RoomKind::Special(_) => true,
            _ => fwd_reg!(&self.regular, can_place_water(lv, rooms, r, p)),
        }
    }

    fn can_place_grass(&self, lv: &Level, rooms: &[Room], r: RoomId, p: Point) -> bool {
        match rooms[r].kind {
            k @ RoomKind::Secret(_) => secret_can_place_grass(k),
            RoomKind::Quest(_) | RoomKind::Special(SpecialRoomKind::DemonSpawner) => {
                quest_can_place_grass(rooms, r, p)
            }
            RoomKind::Special(
                SpecialRoomKind::MagicalFire | SpecialRoomKind::CrystalPath | SpecialRoomKind::Pit,
            ) => false,
            RoomKind::Special(_) => true,
            _ => fwd_reg!(&self.regular, can_place_grass(lv, rooms, r, p)),
        }
    }

    fn can_place_trap(&self, lv: &Level, rooms: &[Room], r: RoomId, p: Point) -> bool {
        match rooms[r].kind {
            k @ RoomKind::Secret(_) => secret_can_place_trap(k),
            k @ (RoomKind::Quest(_) | RoomKind::Special(SpecialRoomKind::DemonSpawner)) => {
                quest_can_place_trap(k)
            }
            RoomKind::Special(
                SpecialRoomKind::ToxicGas | SpecialRoomKind::CrystalPath | SpecialRoomKind::Pit,
            ) => false,
            RoomKind::Special(_) => true,
            _ => fwd_reg!(&self.regular, can_place_trap(lv, rooms, r, p)),
        }
    }
}
