//! Lazy reverse-depth single-floor room-loot probing, per-seed probe cache,
//! and early-artifact extraction for `SeedPreview`.

use crate::catalog::{ItemId, ItemKind};
use crate::flat_engine::Tier1Pool;
use crate::level_prelude::LimitedDrops;
use crate::quests::{QuestState, WandmakerQuestType};
use crate::run::RunState;

use super::SeedPreflight;
use crate::feasibility::artifact_probe::{
    candidates_from, floor_is_probeable_for_loot, is_probe_safe_trinket, probe_floor_loot,
};
use crate::feasibility::deck_reachability::open_deck_reachable;
use crate::feasibility::prize_rooms::{floor_can_supply, probed_item_could_match, required_rooms};
use crate::feasibility::{QueryPlan, RequirementPlan};

#[derive(Clone, Copy, Default)]
pub(super) enum RoomLootProbe {
    #[default]
    Unprobed,
    Inconclusive,
    Probed {
        start: u16,
        len: u16,
    },
}

/// Collects up to 4 early-deadline open-only singleton Artifact slots whose
/// last regular floor precedes `plan.preflight_config.preview_depth`.
pub(super) fn extract_early_artifacts(plan: &QueryPlan) -> ([(ItemId, u8); 4], usize) {
    let mut out = [(ItemId::AlchemistsToolkit, 0_u8); 4];
    let mut len = 0_usize;
    let last_depth = plan.preflight_config.preview_depth;
    if !plan.preflight_config.need_artifact_deck || last_depth == 0 {
        return (out, 0);
    }
    for (slot_idx, slot) in plan.slots.iter().enumerate() {
        if plan.waivable(slot_idx) || slot.len() != 1 || len >= out.len() {
            continue;
        }
        let p = &slot[0];
        if p.requirement.kind != ItemKind::Artifact
            || p.requirement.level_sum.is_some()
            || p.requirement.artifact_transmutations > 0
            || p.requirement.trinket_transmutations > 0
            || p.quests != 0
            || p.imp_reward
            || p.vault
        {
            continue;
        }
        let (Some(target), Some(deadline)) = (p.requirement.item, p.open_deadline) else {
            continue;
        };
        if deadline >= 20 {
            continue;
        }
        let trigger = if deadline % 5 == 0 {
            deadline.saturating_sub(1)
        } else {
            deadline
        };
        if trigger > 0 && trigger < last_depth {
            out[len] = (target, trigger);
            len += 1;
        }
    }
    (out, len)
}

pub(super) fn is_transmuted(p: &RequirementPlan) -> bool {
    p.requirement.trinket_transmutations > 0
        || (p.requirement.kind == ItemKind::Artifact && p.requirement.artifact_transmutations > 0)
}

pub(super) fn cached_floor_alive(pf: &SeedPreflight<'_>, p: &RequirementPlan, depth: u8) -> bool {
    match pf.room_loot_cache[usize::from(depth)] {
        RoomLootProbe::Unprobed | RoomLootProbe::Inconclusive => true,
        RoomLootProbe::Probed { start, len } => {
            let s = usize::from(start);
            let e = s + usize::from(len);
            pf.probed_items[s..e]
                .iter()
                .any(|item| probed_item_could_match(&p.requirement, item))
        }
    }
}

pub(super) fn slot_open_cheap(
    pf: &SeedPreflight<'_>,
    slot: &[RequirementPlan],
    completed_depth: u8,
    generator: &crate::run::GeneratorState,
) -> bool {
    let check_prizes = pf.plan.preflight_config.check_prize_rooms;
    slot.iter().any(|p| {
        if is_transmuted(p) {
            return false;
        }
        let Some(deadline) = p.open_deadline.filter(|&d| completed_depth < d) else {
            return false;
        };
        if !open_deck_reachable(&pf.preview, p, completed_depth, deadline, generator) {
            return false;
        }
        if !check_prizes
            || required_rooms(&p.requirement).is_none()
            || deadline > pf.preview.preview_depth
        {
            return true;
        }
        (completed_depth + 1..=deadline).any(|d| {
            floor_can_supply(&pf.preview, &p.requirement, d) && cached_floor_alive(pf, p, d)
        })
    })
}

pub(super) fn open_floor_count_hint(
    pf: &SeedPreflight<'_>,
    slot: &[RequirementPlan],
    completed: u8,
) -> u8 {
    let mut mask = 0_u32;
    for p in slot {
        if is_transmuted(p) {
            continue;
        }
        let Some(deadline) = p.open_deadline.filter(|&d| completed < d) else {
            continue;
        };
        if required_rooms(&p.requirement).is_none() || deadline > pf.preview.preview_depth {
            return u8::MAX;
        }
        for d in completed + 1..=deadline {
            if floor_can_supply(&pf.preview, &p.requirement, d) && cached_floor_alive(pf, p, d) {
                mask |= 1_u32 << d;
            }
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    {
        mask.count_ones() as u8
    }
}

pub(super) fn can_probe(pf: &SeedPreflight<'_>, allow_probing: bool, has_pool: bool) -> bool {
    allow_probing
        && has_pool
        && pf.plan.preflight_config.check_prize_rooms
        && is_probe_safe_trinket(pf.selected_trinket)
}

/// Lazily probes candidate prize-room floors in reverse depth order when all
/// non-open sources for `slot` are dead. Stops on the first `Inconclusive` or
/// matching floor and never probes any floor twice per seed.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn lazy_open_viable(
    pf: &mut SeedPreflight<'_>,
    slot: &[RequirementPlan],
    completed_depth: u8,
    run: &RunState,
    limited: LimitedDrops,
    quests_state: &QuestState,
    pool: Option<&mut Tier1Pool>,
    allow_probing: bool,
) -> bool {
    if !can_probe(pf, allow_probing, pool.is_some()) {
        return true;
    }
    let (Some(pool), Some(selected)) = (pool, pf.selected_trinket) else {
        return true;
    };
    let dust_retry = !quests_state.wandmaker.spawned
        && quests_state.wandmaker.quest_type == Some(WandmakerQuestType::CorpseDust);
    let mut unprobed_mask = 0_u32;
    for p in slot {
        if is_transmuted(p) {
            continue;
        }
        let Some(deadline) = p.open_deadline.filter(|&d| completed_depth < d) else {
            continue;
        };
        if !open_deck_reachable(&pf.preview, p, completed_depth, deadline, &run.generator) {
            continue;
        }
        if required_rooms(&p.requirement).is_none() || deadline > pf.preview.preview_depth {
            return true;
        }
        for d in completed_depth + 1..=deadline {
            if !floor_can_supply(&pf.preview, &p.requirement, d) {
                continue;
            }
            match pf.room_loot_cache[usize::from(d)] {
                RoomLootProbe::Inconclusive => return true,
                RoomLootProbe::Probed { start, len } => {
                    let s = usize::from(start);
                    let e = s + usize::from(len);
                    if pf.probed_items[s..e]
                        .iter()
                        .any(|item| probed_item_could_match(&p.requirement, item))
                    {
                        return true;
                    }
                }
                RoomLootProbe::Unprobed => {
                    if !floor_is_probeable_for_loot(&pf.preview, d, pf.selected_trinket)
                        || (dust_retry && WandmakerQuestType::WINDOW.contains(&d))
                    {
                        return true;
                    }
                    unprobed_mask |= 1_u32 << d;
                }
            }
        }
    }
    if unprobed_mask == 0 {
        return false;
    }
    #[allow(clippy::cast_possible_truncation)]
    let max_depth = unprobed_mask.ilog2() as u8;
    let probes = candidates_from(
        &pf.preview,
        completed_depth + 1,
        max_depth,
        run,
        limited,
        quests_state,
        unprobed_mask,
        false,
    );
    for d in (completed_depth + 1..=max_depth).rev() {
        if (unprobed_mask & (1_u32 << d)) == 0 {
            continue;
        }
        let Some(probe) = probes[usize::from(d)].as_ref() else {
            return true;
        };
        let trinket_active = pf.preview.budgets[usize::from(d)].trinket_active;
        #[cfg(test)]
        pf.record_prize_probe(completed_depth, d);
        if probe_floor_loot(probe, run, selected, trinket_active, pool) != Some(true) {
            pf.room_loot_cache[usize::from(d)] = RoomLootProbe::Inconclusive;
            return true;
        }
        let (Ok(start), Ok(len)) = (
            u16::try_from(pf.probed_items.len()),
            u16::try_from(pool.floor_items.len()),
        ) else {
            pf.room_loot_cache[usize::from(d)] = RoomLootProbe::Inconclusive;
            return true;
        };
        pf.probed_items.extend_from_slice(&pool.floor_items);
        pf.room_loot_cache[usize::from(d)] = RoomLootProbe::Probed { start, len };
        let s = usize::from(start);
        let slice = &pf.probed_items[s..s + usize::from(len)];
        for p in slot {
            if !is_transmuted(p)
                && let Some(deadline) = p.open_deadline
                && d <= deadline
                && floor_can_supply(&pf.preview, &p.requirement, d)
                && open_deck_reachable(&pf.preview, p, completed_depth, deadline, &run.generator)
                && slice
                    .iter()
                    .any(|item| probed_item_could_match(&p.requirement, item))
            {
                return true;
            }
        }
    }
    false
}
