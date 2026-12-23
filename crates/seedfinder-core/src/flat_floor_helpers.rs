//! Pooled Imp Vault painting and zero-allocation regular-floor item helpers.

use crate::challenges::Challenges;
use crate::flat_engine::Tier1Pool;
use crate::generator::GeneratedItem;
use crate::level::Level;
use crate::level_prelude::{Feeling, MandatoryDrops};
use crate::model::{Accessibility, ItemSource, WorldItem};
use crate::quests::QuestState;
use crate::regular_items::{QueuedItemKind, RegularItem};
use crate::rng::{RandomStack, seed_for_depth};
use crate::sewer_floor::regular_to_special;
use crate::special_equipment::SpecialItem;
use crate::trinkets::TrinketEffects;
use crate::vault_floor::{self, VaultError, VaultLevelState};
use crate::vault_rooms::VaultRoomKind;

/// Populates `out` with the exact `Level.create()` initial prize queue with zero allocations.
pub(crate) fn push_initial_prizes(
    out: &mut Vec<SpecialItem>,
    torches: usize,
    food0: GeneratedItem,
    mandatory: MandatoryDrops,
    food1: Option<GeneratedItem>,
) {
    out.clear();
    let torch = regular_to_special(RegularItem::Queued(QueuedItemKind::Torch));
    out.extend(std::iter::repeat_n(torch, torches));
    out.push(regular_to_special(RegularItem::Generated(food0)));
    if mandatory.strength_potion {
        out.push(regular_to_special(RegularItem::Queued(
            QueuedItemKind::PotionOfStrength,
        )));
    }
    if mandatory.upgrade_scroll {
        out.push(regular_to_special(RegularItem::Queued(
            QueuedItemKind::ScrollOfUpgrade,
        )));
    }
    if mandatory.arcane_stylus {
        out.push(regular_to_special(RegularItem::Queued(
            QueuedItemKind::Stylus,
        )));
    }
    if mandatory.enchantment_stone {
        out.push(regular_to_special(RegularItem::Queued(
            QueuedItemKind::StoneOfEnchantment,
        )));
    }
    if mandatory.intuition_stone {
        out.push(regular_to_special(RegularItem::Queued(
            QueuedItemKind::StoneOfIntuition,
        )));
    }
    if mandatory.trinket_catalyst {
        out.push(regular_to_special(RegularItem::Queued(
            QueuedItemKind::TrinketCatalyst,
        )));
    }
    if let Some(extra) = food1 {
        out.push(regular_to_special(RegularItem::Generated(extra)));
    }
}

/// Appends region quest rewards into `floor_items` and reports the optional Imp
/// Vault splice point `(insertion_index, choice_group)`.
pub(crate) fn append_quest_rewards(
    reg: usize,
    depth_u8: u8,
    next_grp: u16,
    generate_vault: bool,
    quests: &QuestState,
    wandmaker_spawned: bool,
    floor_items: &mut Vec<WorldItem>,
) -> Option<(usize, u16)> {
    match reg {
        0 => {
            let _ = quests
                .ghost
                .append_world_items(depth_u8, next_grp, floor_items);
        }
        1 if wandmaker_spawned => {
            let _ = quests.wandmaker.append_world_items(next_grp, floor_items);
        }
        2 if quests.blacksmith.depth == Some(depth_u8) => {
            let _ = quests.blacksmith.append_world_items(next_grp, floor_items);
        }
        3 if quests.imp.depth == Some(depth_u8) => {
            let _ = quests.imp.append_world_items(next_grp, floor_items);
            if generate_vault && quests.imp.room_accessible {
                return Some((floor_items.len(), next_grp));
            }
        }
        _ => {}
    }
    None
}

/// Paints the Imp Vault reusing `pool` buffers (`0` `Level`/`GridMap`/heap-vec
/// allocs) and writes sorted `VaultTreasure` items into `pool.vault_items`.
pub(crate) fn generate_vault_pooled_items(
    dungeon_seed: i64,
    depth: u8,
    challenges: Challenges,
    trinket: &TrinketEffects,
    group: u16,
    first_option: u8,
    pool: &mut Tier1Pool,
) -> Result<(), VaultError> {
    if !(17..=19).contains(&depth) {
        return Err(VaultError::InvalidDepth(depth));
    }
    let mut rng = RandomStack::with_base_seed(0);
    rng.trinket = trinket.clone();
    rng.skip_cosmetics = true;
    rng.push(seed_for_depth(dungeon_seed, u32::from(depth), 1));
    let mut state = VaultLevelState::with_pooled_buffers(
        u32::from(depth),
        challenges,
        std::mem::replace(&mut pool.level, Level::new(1, Feeling::None)),
        std::mem::take(&mut pool.vault_heaps),
        std::mem::take(&mut pool.vault_mobs),
        std::mem::take(&mut pool.vault_flame_traps),
        std::mem::take(&mut pool.vault_queue),
    );
    let mut rooms = std::mem::take(&mut pool.vault_rooms);
    let mut order = std::mem::take(&mut pool.vault_order);
    let run_res = vault_floor::build_into(&mut state, &mut rooms, &mut order, &mut rng)
        .and_then(|_| vault_floor::create_items(&mut state, &rooms, &mut rng));
    pool.level = state.level;
    pool.vault_heaps = state.heaps;
    pool.vault_mobs = state.mobs;
    pool.vault_flame_traps = state.flame_traps;
    pool.vault_queue = state.queue.items;
    pool.vault_rooms = rooms;
    pool.vault_order = order;
    rng.pop();
    run_res?;
    pool.vault_items.clear();
    pool.vault_heaps.sort_unstable_by_key(|h| h.cell);
    let mut option = first_option;
    for heap in &pool.vault_heaps {
        let pt = pool.level.map.cell_to_point(heap.cell);
        if pool
            .vault_rooms
            .iter()
            .position(|r| r.inside(pt))
            .is_some_and(|r| pool.vault_rooms[r].kind == VaultRoomKind::Final)
        {
            continue;
        }
        for item in &heap.items {
            if let Some(eq) = item.equipment() {
                pool.vault_items.push(WorldItem {
                    item: eq.item,
                    upgrade: eq.upgrade,
                    effect: eq.effect,
                    cursed: false,
                    depth,
                    source: ItemSource::VaultTreasure,
                    accessibility: Accessibility::Choice { group, option },
                    secret: false,
                });
                option = option.wrapping_add(1);
            }
        }
    }
    Ok(())
}
