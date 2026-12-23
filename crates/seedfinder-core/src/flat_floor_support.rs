//! Tier-1 room-graph setup and quest build bookkeeping.

use crate::builder::RegularLevelBuilder;
use crate::flat_engine::init_rooms::init_regular_rooms_into_scratch;
use crate::flat_engine::{FlatFloorError, ImpCheck, Tier1Pool};
use crate::level_prelude::{Feeling, LimitedDrops};
use crate::quests::QuestState;
use crate::rng::RandomStack;
use crate::room::{Room, RoomKind, SpecialRoomKind};
use crate::run::RunState;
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
    init_regular_rooms_into_scratch(
        &mut pool.builder_scratch,
        region,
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
        builder.build_until_success_from_scratch_with_buffers(
            &mut pool.init_rooms,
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
        builder.build_until_success_from_scratch_with_buffers(
            &mut pool.init_rooms,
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
