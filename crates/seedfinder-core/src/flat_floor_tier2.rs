//! Unified spatial/item rules and `#[cold]` single-floor Tier-2 fallback for
//! rare oversized (`> 64×64` or `> 64` rooms) floors (~2% of individual floors).

use crate::caves_mobs::create_caves_mobs;
use crate::caves_rooms::CavesPainter;
use crate::challenges::Challenges;
use crate::city_mobs::create_city_mobs;
use crate::city_rooms::CityPainter;
use crate::flat_engine::FlatFloorError;
use crate::flat_engine::dispatch::FlatPaintDispatch;
use crate::geometry::{Point, Rect, terrain};
use crate::halls_mobs::create_halls_mobs;
use crate::halls_rooms::HallsPainter;
use crate::level::{Feeling, Level, PlacedTrap};
use crate::level_flags::LevelFlags;
use crate::model::WorldItem;
use crate::painter::{PaintError, RoomPaintDispatch, SewerPainter};
use crate::prison_mobs::create_prison_mobs;
use crate::prison_rooms::PrisonPainter;
use crate::quest_rooms::{QuestPaintState, can_place_character as quest_can_place_character};
use crate::quests::QuestState;
use crate::regular_items::{RegularItem, RegularItemsResult, create_regular_items};
use crate::regular_placement::{PaintedRegularPlacement, RoomPlacementRules};
use crate::rng::RandomStack;
use crate::room::{QuestRoomKind, Room, RoomId, RoomKind, SpecialRoomKind, StandardRoomKind};
use crate::run::GeneratorState;
use crate::sewer_mob_placement::{RoomCharacterRules, create_sewer_mobs};

/// Unified zero-alloc spatial/item rules covering all 5 regions.
pub(crate) struct FlatSpatialRules<'a> {
    pub(crate) bridge_spaces: &'a [(RoomId, Rect)],
    pub(crate) quest_state: &'a QuestPaintState,
    pub(crate) ritual_room: Option<(RoomId, usize)>,
}

impl FlatSpatialRules<'_> {
    #[inline]
    fn in_bridge(&self, room: RoomId, pt: Point) -> bool {
        self.bridge_spaces
            .iter()
            .any(|(id, rect)| *id == room && rect.inside(pt))
    }

    #[inline]
    fn std_ok(
        &self,
        room: RoomId,
        k: StandardRoomKind,
        pt: Point,
        cell: usize,
        lv: &Level,
    ) -> bool {
        match k {
            StandardRoomKind::WaterBridge
            | StandardRoomKind::ChasmBridge
            | StandardRoomKind::RegionDecoBridge => !self.in_bridge(room, pt),
            StandardRoomKind::Plants => !lv.has_plant(cell),
            StandardRoomKind::Aquarium => lv.map.cells[cell] != terrain::WATER,
            StandardRoomKind::CavesFissure => lv.map.cells[cell] != terrain::EMPTY_SP,
            _ => true,
        }
    }
}

impl RoomCharacterRules for FlatSpatialRules<'_> {
    fn can_place_character(&self, lv: &Level, rooms: &[Room], room: RoomId, pt: Point) -> bool {
        let sel = &rooms[room];
        if matches!(sel.kind, RoomKind::Special(SpecialRoomKind::Shop)) {
            return false;
        }
        if matches!(
            sel.kind,
            RoomKind::Quest(_) | RoomKind::Special(SpecialRoomKind::DemonSpawner)
        ) {
            return quest_can_place_character(lv, rooms, room, pt, self.quest_state);
        }
        if !sel.inside(pt) {
            return false;
        }
        let cell = lv.point_to_cell(pt);
        if let RoomKind::Entrance(k) | RoomKind::Exit(k) | RoomKind::Standard(k) = sel.kind {
            if !self.std_ok(room, k, pt, cell, lv) {
                return false;
            }
        }
        !sel.is_exit() || lv.exit() != Some(cell)
    }
}

impl RoomPlacementRules for FlatSpatialRules<'_> {
    fn can_place_item(
        &mut self,
        room_id: RoomId,
        room: &Room,
        pt: Point,
        cell: usize,
        lv: &Level,
    ) -> bool {
        match room.kind {
            RoomKind::Entrance(k) | RoomKind::Exit(k) | RoomKind::Standard(k) => {
                self.std_ok(room_id, k, pt, cell, lv)
            }
            RoomKind::Quest(QuestRoomKind::AmbitiousImp) => false,
            RoomKind::Quest(QuestRoomKind::Blacksmith) => lv.map.cells[cell] == terrain::EMPTY,
            RoomKind::Quest(QuestRoomKind::RitualSite) => self
                .ritual_room
                .filter(|(id, _)| *id == room_id)
                .is_none_or(|(_, r)| {
                    let (a, b) = (lv.map.cell_to_point(r), lv.map.cell_to_point(cell));
                    a.x.wrapping_sub(b.x).abs().max(a.y.wrapping_sub(b.y).abs()) >= 2
                }),
            _ => true,
        }
    }

    fn trap_destroys_items(&mut self, trap: &PlacedTrap, _: usize, _: &Level) -> bool {
        trap.spec.kind.destroys_items()
    }

    fn use_canonical_destructive_trap_bits(&self) -> bool {
        true
    }
}

struct Tier2PaintAdapter<'a, D>(&'a mut D);

impl<D: FlatPaintDispatch> RoomPaintDispatch for Tier2PaintAdapter<'_, D> {
    fn paint_room(&mut self, lv: &mut Level, rooms: &mut [Room], r: RoomId, rng: &mut RandomStack) {
        self.0.paint_room(lv, rooms, r, rng);
    }
    fn can_merge(&self, lv: &Level, rooms: &[Room], r: RoomId, o: RoomId, p: Point, t: u8) -> bool {
        self.0.can_merge(lv, rooms, r, o, p, t)
    }
    fn merge(&mut self, lv: &mut Level, rooms: &[Room], r: RoomId, o: RoomId, open: Rect, t: u8) {
        self.0.merge(lv, rooms, r, o, open, t);
    }
    fn can_place_water(&self, lv: &Level, rooms: &[Room], r: RoomId, p: Point) -> bool {
        self.0.can_place_water(lv, rooms, r, p)
    }
    fn can_place_grass(&self, lv: &Level, rooms: &[Room], r: RoomId, p: Point) -> bool {
        self.0.can_place_grass(lv, rooms, r, p)
    }
    fn can_place_trap(&self, lv: &Level, rooms: &[Room], r: RoomId, p: Point) -> bool {
        self.0.can_place_trap(lv, rooms, r, p)
    }
    fn can_skip_ineligible_terrain(&self) -> bool {
        true
    }
    fn has_room_constant_terrain_predicates(&self) -> bool {
        true
    }
}

/// Cold single-floor Tier-2 painter for oversized (`> 64×64` or `> 64` rooms) floors.
#[cold]
#[inline(never)]
pub(crate) fn paint_regular_floor_tier2<D: FlatPaintDispatch>(
    region: usize,
    depth: u32,
    lv: &mut Level,
    rooms: &mut [Room],
    traps: i32,
    dispatch: &mut D,
    rng: &mut RandomStack,
) -> Result<(), PaintError> {
    let mut ad = Tier2PaintAdapter(dispatch);
    match region {
        0 => SewerPainter::new(depth, lv.feeling, traps).paint(lv, rooms, &mut ad, rng),
        1 => PrisonPainter::new(lv.feeling, traps).paint(lv, rooms, &mut ad, rng),
        2 => CavesPainter::new(lv.feeling, traps).paint(lv, rooms, &mut ad, rng),
        3 => CityPainter::new(lv.feeling, traps).paint(lv, rooms, &mut ad, rng),
        _ => HallsPainter::new(lv.feeling, traps).paint(lv, rooms, &mut ad, rng),
    }
}

/// Cold single-floor Tier-2 mob placement returning built `LevelFlags` + Prison quest rewards.
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_mobs_tier2(
    region: usize,
    lv: &mut Level,
    rooms: &[Room],
    anchors: (RoomId, RoomId, usize, usize),
    rules: &FlatSpatialRules<'_>,
    quests: &mut QuestState,
    generator: &mut GeneratorState,
    next_grp: u16,
    rng: &mut RandomStack,
) -> Result<(LevelFlags, Vec<WorldItem>), FlatFloorError> {
    let (ent_room, exit_room, ent_c, exit_c) = anchors;
    let mut flags = LevelFlags::build_for_generation(&lv.map);
    let mut rewards = Vec::new();
    match region {
        0 => {
            create_sewer_mobs(
                lv,
                &mut flags,
                rooms,
                ent_room,
                exit_room,
                ent_c,
                exit_c,
                rules,
                &mut quests.ghost,
                generator,
                rng,
            )?;
        }
        1 => {
            let res = create_prison_mobs(
                lv,
                &mut flags,
                rooms,
                ent_room,
                exit_room,
                ent_c,
                exit_c,
                rules,
                &mut quests.wandmaker,
                generator,
                next_grp,
                rng,
            )?;
            rewards = res.quest_rewards;
        }
        2 => {
            let _ = create_caves_mobs(
                lv, &mut flags, rooms, ent_room, exit_room, ent_c, exit_c, rules, rng,
            );
        }
        3 => {
            let _ = create_city_mobs(
                lv, &mut flags, rooms, ent_room, exit_room, ent_c, exit_c, rules, rng,
            );
        }
        _ => {
            let _ = create_halls_mobs(
                lv, &mut flags, rooms, ent_room, exit_room, ent_c, exit_c, rules, rng,
            );
        }
    }
    Ok((flags, rewards))
}

/// Cold single-floor Tier-2 regular item placement using `LevelFlags`.
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_items_tier2(
    rng: &mut RandomStack,
    generator: &mut GeneratorState,
    depth: u8,
    feeling: Feeling,
    challenges: Challenges,
    queue: Vec<RegularItem>,
    lv: &mut Level,
    flags: &mut LevelFlags,
    rooms: &[Room],
    rules: &mut FlatSpatialRules<'_>,
) -> Result<RegularItemsResult, FlatFloorError> {
    let mut pl = PaintedRegularPlacement::new(lv, flags, rooms, rules);
    pl.set_record_attempts(false);
    Ok(create_regular_items(
        rng, generator, depth, feeling, challenges, queue, &mut pl,
    )?)
}
