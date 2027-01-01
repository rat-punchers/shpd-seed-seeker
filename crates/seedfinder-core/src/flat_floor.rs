//! Unified `<32 KiB` L1i table-driven Tier-1 regular floor driver driven by `REGION_CONFIGS`.

use std::cell::RefCell;

use crate::catalog::ItemId;
use crate::challenges::Challenges;
use crate::city_floor::VAULT_FIRST_OPTION;
use crate::flat_engine::dispatch::{FlatCompositeDispatcher, FlatRegionRegular};
use crate::flat_engine::floor_helpers::{
    append_quest_rewards, generate_vault_pooled_items, push_initial_prizes,
};
use crate::flat_engine::floor_support::{build_graph_into_pool, finish_quest, validate_rooms};
use crate::flat_engine::floor_tier2::{
    FlatSpatialRules, create_items_tier2, paint_regular_floor_tier2, run_mobs_tier2,
};
use crate::flat_engine::mobs::run_mobs_flat_zero_alloc;
use crate::flat_engine::painter::{paint_interiors, paint_regular_floor_flat};
use crate::flat_engine::painter_doors::{MAX_DOOR_ROOMS, normalize_rooms_flat};
use crate::flat_engine::placement::FlatRegularPlacement;
use crate::flat_engine::{FlatFloorSummary, ImpCheck, Tier1Pool};
use crate::flat_tables::REGION_CONFIGS;
use crate::floor_filters::{CompiledFloorRequirement, RoomSet};
use crate::geometry::terrain;
use crate::level_prelude::LimitedDrops;
use crate::model::{Accessibility, WorldItem};
use crate::painter::draw_regular_trap_count;
use crate::quest_rooms::QuestPaintState;
use crate::quests::QuestState;
use crate::regular_items::create_regular_items_into;
use crate::regular_level::prepare_regular_floor_inline;
use crate::rng::RandomStack;
use crate::room::{QuestRoomKind, RoomKind};
use crate::run::RunState;
use crate::sewer_floor::{
    SharedGenerator, SharedPrizes, SharedSewerContent, append_painted_room_items,
    special_to_regular,
};
use crate::shop::ShopRunState;
use crate::special_equipment::PrizePool;

pub use crate::flat_engine::FlatFloorError;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum FloorGoal {
    Complete,
    /// Stop before mobs and ordinary items. Only direct room loot is valid.
    RoomLoot,
}

/// Generates one regular floor, leaving its searchable items in
/// `pool.floor_items`. Returns `Ok(None)` when `filter` or `imp_check` rejects
/// the floor. Floors over `64×64` or `64` rooms take the cold Tier-2 path.
///
/// # Errors
/// Returns [`FlatFloorError`] on an invalid depth or a structural or generator
/// error.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn generate_regular_floor_gated(
    run: &mut RunState,
    limited: &mut LimitedDrops,
    quests: &mut QuestState,
    shop_run: &mut ShopRunState,
    depth: u32,
    filter: Option<&CompiledFloorRequirement>,
    imp_check: Option<ImpCheck<'_>>,
    cached_vault: Option<Vec<WorldItem>>,
    goal: FloorGoal,
    pool: &mut Tier1Pool,
    rng: &mut RandomStack,
) -> Result<Option<FlatFloorSummary>, FlatFloorError> {
    let depth_u8 = u8::try_from(depth).map_err(|_| FlatFloorError::InvalidDepth(u8::MAX))?;
    if !(1..=24).contains(&depth_u8) || depth_u8 % 5 == 0 {
        return Err(FlatFloorError::InvalidDepth(depth_u8));
    }
    let reg = usize::from((depth_u8 - 1) / 5);
    let (feeling, mandatory, food0, food1) =
        prepare_regular_floor_inline(run, limited, depth, rng)?;
    if filter.is_some_and(|f| !f.matches_feeling(feeling)) {
        return Ok(None);
    }
    let Some((er, xr, shop_room)) = build_graph_into_pool(
        reg, run, limited, quests, shop_run, depth, feeling, imp_check, pool, rng,
    )?
    else {
        return Ok(None);
    };
    let room_set = RoomSet::from_rooms(&pool.rooms);
    if filter.is_some_and(|f| !f.matches_rooms(room_set)) {
        return Ok(None);
    }
    if let Err(err) = validate_rooms(&pool.rooms, reg) {
        finish_quest(reg, quests, false);
        return Err(err);
    }
    let flat_size = normalize_rooms_flat(&mut pool.rooms, feeling).ok();

    let traps = draw_regular_trap_count(depth, rng);
    pool.clear_events();
    let torches = usize::from(REGION_CONFIGS[reg].prequeued_torches);
    push_initial_prizes(&mut pool.special_prizes, torches, food0, mandatory, food1);
    let init_prizes = std::mem::take(&mut pool.special_prizes);

    pool.level
        .reset_for_floor(depth, feeling, flat_size.is_some());
    pool.level.journal = run.journal;
    if reg == 0 {
        pool.level.guide_searching_found = !run.journal.is_fresh();
    }
    pool.level.plants_enabled = !run.challenges.contains(Challenges::NO_HERBALISM);

    let (quest_state, next_grp) = {
        let gen_cell = RefCell::new(&mut run.generator);
        let prizes_cell = RefCell::new(PrizePool {
            items_to_spawn: init_prizes,
            rat_skull_level: rng.trinket.level(ItemId::RatSkull),
            mimic_tooth_level: rng.trinket.level(ItemId::MimicTooth),
            exotic_crystals_level: rng.trinket.level(ItemId::ExoticCrystals),
            trap_mechanism_level: rng.trinket.level(ItemId::TrapMechanism),
            next_choice_group: 0,
        });
        let (sgen, sprizes) = (
            SharedGenerator(&gen_cell),
            SharedPrizes(&prizes_cell, run.journal),
        );
        let content = SharedSewerContent {
            depth: i32::try_from(depth).unwrap(),
            generator: sgen,
            prizes: sprizes,
        };
        let mut dispatch = FlatCompositeDispatcher {
            regular: FlatRegionRegular::new_pooled(
                reg,
                content,
                rng.trinket.reveal_chance(),
                &mut pool.dispatcher_scratch,
            ),
            generator: sgen,
            prizes: sprizes,
            equipment_events: &mut pool.equipment_events,
            consumable_events: &mut pool.consumable_events,
            forced_events: &mut pool.forced_events,
            secret_events: &mut pool.secret_events,
            quest_events: &mut pool.quest_events,
            quest_state: QuestPaintState::default(),
            shop_room,
            shop_run,
            world_items: &mut pool.floor_items,
        };
        let (lv, rm, ts) = (&mut pool.level, &mut pool.rooms, &mut pool.trap_scratch);
        let paint_res: Result<(), FlatFloorError> = if let Some((width, height)) = flat_size {
            lv.set_size(width, height);
            if goal == FloorGoal::RoomLoot {
                paint_interiors(lv, rm, &mut dispatch, rng, &mut [0; MAX_DOOR_ROOMS])
                    .map_err(Into::into)
            } else {
                paint_regular_floor_flat(reg, lv, rm, traps, &mut dispatch, ts, rng)
                    .map_err(Into::into)
            }
        } else {
            paint_regular_floor_tier2(reg, depth, lv, rm, traps, &mut dispatch, rng)
                .map_err(Into::into)
        };
        if let Err(err) = paint_res {
            dispatch.regular.swap_scratch(&mut pool.dispatcher_scratch);
            finish_quest(reg, quests, false);
            return Err(err);
        }
        dispatch
            .regular
            .collect_bridge_spaces(pool.rooms.len(), &mut pool.bridge_spaces);
        dispatch.regular.swap_scratch(&mut pool.dispatcher_scratch);
        let qs = std::mem::take(&mut dispatch.quest_state);
        drop(dispatch);
        let rem = prizes_cell.into_inner();
        pool.special_prizes = rem.items_to_spawn;
        (qs, rem.next_choice_group)
    };
    finish_quest(reg, quests, true);

    let alchemy_available = reg == 0 && pool.level.map.cells.contains(&terrain::ALCHEMY);
    if goal == FloorGoal::RoomLoot {
        append_painted_room_items(&pool.level, depth, &mut pool.floor_items);
        return Ok(Some(FlatFloorSummary {
            depth: depth_u8,
            feeling,
            rooms: room_set,
            alchemy_available,
            regular_item_count: 0,
            paint_next_choice_group: next_grp,
        }));
    }
    let (ec, xc) = (
        pool.level.entrance().expect("ent"),
        pool.level.exit().expect("exit"),
    );
    let ritual_room = quest_state.ritual_position.and_then(|pos| {
        pool.rooms
            .iter()
            .position(|r| r.kind == RoomKind::Quest(QuestRoomKind::RitualSite))
            .map(|id| (id, pos))
    });
    let mut rules = FlatSpatialRules {
        bridge_spaces: &pool.bridge_spaces,
        quest_state: &quest_state,
        ritual_room,
    };

    let (lv, rm, g, anc) = (
        &mut pool.level,
        &pool.rooms,
        &mut run.generator,
        (er, xr, ec, xc),
    );
    let (mut tier2_flags, wandmaker_spawned) = if flat_size.is_some() {
        (
            None,
            run_mobs_flat_zero_alloc(reg, lv, rm, anc, &rules, quests, g, rng)?,
        )
    } else {
        let (f, wm) = run_mobs_tier2(reg, lv, rm, anc, &rules, quests, g, next_grp, rng)?;
        (Some(f), wm)
    };

    append_painted_room_items(&pool.level, depth, &mut pool.floor_items);
    let vault_splice = append_quest_rewards(
        reg,
        depth_u8,
        next_grp,
        run.generate_vault,
        quests,
        wandmaker_spawned,
        &mut pool.floor_items,
    );

    pool.regular_queue.clear();
    pool.regular_queue
        .extend(pool.special_prizes.iter().copied().map(special_to_regular));
    let before_reg = pool.floor_items.len();
    let (lv, rm, q, fi, ph, g, ch) = (
        &mut pool.level,
        &pool.rooms,
        &mut pool.regular_queue,
        &mut pool.floor_items,
        &mut pool.placement_heaps,
        &mut run.generator,
        run.challenges,
    );
    if let Some(ref mut fl) = tier2_flags {
        let res = create_items_tier2(
            rng,
            g,
            depth_u8,
            feeling,
            ch,
            std::mem::take(q),
            lv,
            fl,
            rm,
            &mut rules,
        )?;
        *q = res.final_queue;
        fi.extend(res.world_items);
    } else {
        let mut pl = FlatRegularPlacement::new(lv, rm, &mut rules, ph);
        create_regular_items_into(rng, g, depth_u8, feeling, ch, q, fi, &mut pl)?;
    }
    let regular_item_count = pool.floor_items.len() - before_reg;
    if reg == 0 {
        crate::trinkets::expand_catalyst_offers(&mut pool.floor_items, &run.generator);
    }
    if let Some((at, grp)) = vault_splice {
        if let Some(mut cached) = cached_vault {
            for item in &mut cached {
                if let Accessibility::Choice { group, .. } = &mut item.accessibility {
                    *group = grp;
                }
            }
            pool.floor_items.splice(at..at, cached);
        } else {
            let (ds, tr) = (run.dungeon_seed, &rng.trinket);
            generate_vault_pooled_items(ds, depth_u8, ch, tr, grp, VAULT_FIRST_OPTION, pool)?;
            pool.floor_items.splice(at..at, pool.vault_items.drain(..));
        }
    }

    Ok(Some(FlatFloorSummary {
        depth: depth_u8,
        feeling,
        rooms: room_set,
        alchemy_available,
        regular_item_count,
        paint_next_choice_group: next_grp,
    }))
}
