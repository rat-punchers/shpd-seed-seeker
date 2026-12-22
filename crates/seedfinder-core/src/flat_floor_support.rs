//! Floor setup, static 5-region Tier-1 mob dispatch, and zero-alloc `FlatWorldOut` packing.

use bytemuck::Zeroable;

use crate::builder::RegularLevelBuilder;
use crate::caves_mobs::create_caves_mobs_flat;
use crate::city_mobs::create_city_mobs_flat;
use crate::flat_abi::{FlatWorldItem, FlatWorldOut, U64LoHi};
use crate::flat_engine::floor_tier2::FlatSpatialRules;
use crate::flat_engine::{FlatFloorError, ImpCheck, Tier1Pool};
use crate::flat_scratch::FlatFallback;
use crate::floor_filters::RoomSet;
use crate::halls_mobs::create_halls_mobs_flat;
use crate::level::Level;
use crate::level_prelude::{Feeling, LimitedDrops};
use crate::model::WorldItem;
use crate::prison_mobs::create_prison_mobs_flat;
use crate::quests::QuestState;
use crate::regular_level::init_regular_rooms_into;
use crate::rng::RandomStack;
use crate::room::{Room, RoomId, RoomKind, SpecialRoomKind};
use crate::run::{GeneratorState, RunState};
use crate::seed::DungeonSeed;
use crate::sewer_floor::remap_floor_choice_groups;
use crate::sewer_mob_placement::create_sewer_mobs_flat;
use crate::shop::ShopRunState;
use crate::special_consumable::is_consumable_special;
use crate::special_equipment::is_equipment_special;
use crate::special_forced::{ForcedShopRoomState, is_forced_special};

#[inline]
pub(crate) fn finish_quest(region: usize, quests: &mut QuestState, ok: bool) {
    if region == 2 {
        quests.blacksmith.finish_build_attempt(ok);
    } else if region == 3 {
        quests.imp.finish_build_attempt(ok);
    }
}

pub(crate) fn validate_rooms(rooms: &[Room], region: usize) -> Result<(), FlatFloorError> {
    for room in rooms {
        match room.kind {
            RoomKind::Entrance(_)
            | RoomKind::Exit(_)
            | RoomKind::Standard(_)
            | RoomKind::Connection(_)
            | RoomKind::Secret(_) => {}
            RoomKind::Quest(_) if region > 0 => {}
            RoomKind::Special(SpecialRoomKind::DemonSpawner) if region == 4 => {}
            RoomKind::Special(k)
                if is_equipment_special(k) || is_consumable_special(k) || is_forced_special(k) => {}
            other => return Err(FlatFloorError::UnsupportedRoom(other)),
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_graph_into_pool(
    region: usize,
    run: &mut RunState,
    limited: &mut LimitedDrops,
    quests: &mut QuestState,
    shop_run: &mut ShopRunState,
    depth: u32,
    feeling: Feeling,
    imp_check: Option<ImpCheck<'_>>,
    pool: &mut Tier1Pool,
    rng: &mut RandomStack,
) -> Result<Option<(usize, usize, ForcedShopRoomState)>, FlatFloorError> {
    let mut builder = if region == 0 {
        RegularLevelBuilder::for_sewer_level(rng)
    } else {
        RegularLevelBuilder::for_regular_level(rng)
    };
    init_regular_rooms_into(
        &mut pool.init_rooms,
        run,
        limited,
        quests,
        depth,
        feeling,
        rng,
    )?;
    if region == 3
        && quests.imp.room_in_current_build()
        && imp_check.is_some_and(|check| !check(&quests.imp.reward_options))
    {
        return Ok(None);
    }
    let mut shop_room = ForcedShopRoomState::default();
    if region == 0 {
        let mut noop = |_: &mut Room, _: &mut RandomStack| {};
        builder.build_until_success_with_buffers(
            &pool.init_rooms,
            &mut pool.builder_scratch,
            &mut pool.builder_active_soa,
            &mut pool.builder_loop_soa,
            &mut pool.builder_colliding,
            &mut pool.rooms,
            depth,
            rng,
            &mut noop,
        );
    } else {
        let d = i32::try_from(depth).unwrap();
        let mut hook = |room: &mut Room, r: &mut RandomStack| {
            let dim = shop_room
                .minimum_dimension(r, &mut run.generator, d, shop_run)
                .expect("valid shop generation");
            room.set_shop_minimum_dimension(dim);
        };
        builder.build_until_success_with_buffers(
            &pool.init_rooms,
            &mut pool.builder_scratch,
            &mut pool.builder_active_soa,
            &mut pool.builder_loop_soa,
            &mut pool.builder_colliding,
            &mut pool.rooms,
            depth,
            rng,
            &mut hook,
        );
    }
    let ent = pool.rooms.iter().position(Room::is_entrance).expect("ent");
    let exit = pool.rooms.iter().position(Room::is_exit).expect("exit");
    Ok(Some((ent, exit, shop_room)))
}

/// Static 5-region Tier-1 bitboard mob placement (zero `LevelFlags` allocation).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_mobs_flat(
    region: usize,
    lv: &mut Level,
    rooms: &[Room],
    anchors: (RoomId, RoomId, usize, usize),
    rules: &FlatSpatialRules<'_>,
    quests: &mut QuestState,
    generator: &mut GeneratorState,
    next_grp: u16,
    rng: &mut RandomStack,
) -> Result<Vec<WorldItem>, FlatFloorError> {
    let (er, xr, ec, xc) = anchors;
    let mut prison_rewards = Vec::new();
    match region {
        0 => {
            create_sewer_mobs_flat(
                lv,
                rooms,
                er,
                xr,
                ec,
                xc,
                rules,
                &mut quests.ghost,
                generator,
                rng,
            )?;
        }
        1 => {
            prison_rewards = create_prison_mobs_flat(
                lv,
                rooms,
                er,
                xr,
                ec,
                xc,
                rules,
                &mut quests.wandmaker,
                generator,
                next_grp,
                rng,
            )?
            .quest_rewards;
        }
        2 => {
            let _ = create_caves_mobs_flat(lv, rooms, er, xr, ec, xc, rules, rng);
        }
        3 => {
            let _ = create_city_mobs_flat(lv, rooms, er, xr, ec, xc, rules, rng);
        }
        _ => {
            let _ = create_halls_mobs_flat(lv, rooms, er, xr, ec, xc, rules, rng);
        }
    }
    Ok(prison_rewards)
}

#[inline]
fn set_u8(words: &mut [u32], idx: usize, val: u8) {
    let shift = (idx & 3) * 8;
    let slot = &mut words[idx >> 2];
    *slot = (*slot & !(0xFF_u32 << shift)) | (u32::from(val) << shift);
}

#[inline]
pub(crate) fn init_world_out(
    seed: DungeonSeed,
    initial_artifact_seed: i64,
    out: &mut FlatWorldOut,
) {
    *out = FlatWorldOut::zeroed();
    out.seed = U64LoHi::from_u64(seed.value());
    out.initial_artifact_seed = U64LoHi::from_i64(initial_artifact_seed);
    out.artifact_dropped = [u32::MAX; 8];
    set_u8(&mut out.artifact_dropped, 0, 0);
    out.artifact_dropped_count = 1;
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn record_floor_out(
    depth: u8,
    meta: Option<(Feeling, RoomSet)>,
    floor_items: &mut [WorldItem],
    choice_group: &mut u16,
    art_dropped: i32,
    out: &mut FlatWorldOut,
) -> Result<(), FlatFallback> {
    if let Some((feeling, rooms)) = meta {
        set_u8(
            &mut out.feelings_packed,
            usize::from(depth),
            feeling as u8 + 1,
        );
        let slot = usize::from(depth - 1 - depth / 5);
        let m = rooms.0;
        out.floor_rooms[slot] = [
            m as u32,
            (m >> 32) as u32,
            (m >> 64) as u32,
            (m >> 96) as u32,
        ];
    }
    *choice_group = remap_floor_choice_groups(floor_items, *choice_group);
    let dropped_u8 = u8::try_from(art_dropped.clamp(0, 254)).unwrap_or(254);
    set_u8(&mut out.artifact_dropped, usize::from(depth), dropped_u8);
    out.artifact_dropped_count += 1;
    let start = out.item_count as usize;
    if start + floor_items.len() > 256 {
        return Err(FlatFallback::OutputItemCapExceeded(
            start + floor_items.len(),
        ));
    }
    for (idx, item) in floor_items.iter().enumerate() {
        out.items[start + idx] = FlatWorldItem::from_world_item(item)?;
    }
    out.item_count = (start + floor_items.len()) as u32;
    Ok(())
}

pub(crate) fn finalize_world_out(dungeon_seed: i64, quests: &QuestState, out: &mut FlatWorldOut) {
    let summary = quests.summary();
    let pack_q = |var: u8, depth: u8| u32::from(var) | (u32::from(depth) << 8);
    out.quests_summary = [
        summary
            .ghost
            .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
        summary
            .wandmaker
            .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
        summary
            .blacksmith
            .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
        summary.imp.map_or(0, |q| pack_q(q.variant as u8, q.depth)),
    ];
    let g = RunState::ring_gems_for_seed(dungeon_seed).ordinals();
    out.ring_gems = [
        u32::from_le_bytes([g[0], g[1], g[2], g[3]]),
        u32::from_le_bytes([g[4], g[5], g[6], g[7]]),
        u32::from_le_bytes([g[8], g[9], g[10], g[11]]),
        0,
    ];
    out.status_flags = 1;
}
