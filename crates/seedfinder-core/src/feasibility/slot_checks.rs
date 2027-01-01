//! Reordered slot viability checks: cheap non-open sources first, lazy room
//! probing via `lazy_probe`, and Hall's condition over the four quests.

use crate::catalog::ItemKind;
use crate::flat_engine::Tier1Pool;
use crate::level_prelude::LimitedDrops;
use crate::model::{ItemSource, WorldItem};
use crate::quests::{QuestState, QuestSummary};
use crate::run::{GeneratorState, RunState};

use super::SeedPreflight;
use super::lazy_probe::{
    can_probe, is_transmuted, lazy_open_viable, open_floor_count_hint, slot_open_cheap,
};
use crate::feasibility::deck_reachability::{
    imp_reward_viable, transmuted_artifact_viable, wandmaker_viable,
};
use crate::feasibility::{Quest, RequirementPlan, quest_for_source};

#[derive(Clone, Copy)]
struct Ctx<'a> {
    depth: u8,
    generator: &'a GeneratorState,
    items: &'a [WorldItem],
    quests: QuestSummary,
    vault_depth: Option<u8>,
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn check_all_slots(
    pf: &mut SeedPreflight<'_>,
    completed_depth: u8,
    run: &RunState,
    limited: LimitedDrops,
    quests_state: &QuestState,
    items: &[WorldItem],
    quests: QuestSummary,
    pending_vault_depth: Option<u8>,
    mut pool: Option<&mut Tier1Pool>,
    allow_probing: bool,
) -> bool {
    let ctx = Ctx {
        depth: completed_depth,
        generator: &run.generator,
        items,
        quests,
        vault_depth: pending_vault_depth,
    };
    let probe_enabled = can_probe(pf, allow_probing, pool.is_some());
    let mut quest_only = [0_u16; 16];
    let mut quest_count = 0_u32;
    let mut pending_open = [(0_usize, 0_u8); 64];
    let mut pending_open_len = 0_usize;
    let mut pending_vault_only = [(0_usize, false); 64];
    let mut pending_vault_only_len = 0_usize;
    let mut pending_hall_vault = [(0_usize, 0_u8); 64];
    let mut pending_hall_vault_len = 0_usize;

    // Pass 1: evaluate all O(1) checks first before any Vault build or room probe.
    for (slot_idx, slot) in pf.plan.slots.iter().enumerate() {
        if pf.plan.waivable(slot_idx) || slot.iter().any(|p| p.requirement.level_sum.is_some()) {
            continue;
        }
        let mut has_transmute = false;
        let mut non_quest_alive = false;
        for p in slot {
            if p.requirement.trinket_transmutations > 0 {
                has_transmute = true;
                non_quest_alive = true;
                break;
            }
            if p.requirement.kind == ItemKind::Artifact && p.requirement.artifact_transmutations > 0
            {
                has_transmute = true;
                if transmuted_artifact_viable(&pf.preview, p, ctx.depth, ctx.generator, ctx.items) {
                    non_quest_alive = true;
                    break;
                }
                continue;
            }
            if ctx.items.iter().any(|item| {
                item.depth <= p.max_depth
                    && quest_for_source(item.source).is_none()
                    && p.requirement.matches(item)
            }) {
                non_quest_alive = true;
                break;
            }
        }
        if non_quest_alive {
            continue;
        }

        if slot_open_cheap(pf, slot, ctx.depth, ctx.generator) {
            if probe_enabled
                && pending_open_len < pending_open.len()
                && !slot.iter().any(|p| member_quest_mask(pf, p, ctx) != 0)
            {
                let hint = open_floor_count_hint(pf, slot, ctx.depth);
                pending_open[pending_open_len] = (slot_idx, hint);
                pending_open_len += 1;
            }
            continue;
        }

        let live = slot
            .iter()
            .fold(0_u8, |acc, p| acc | member_quest_mask(pf, p, ctx));
        let vault_possible = slot_vault_possible(slot, ctx);
        let hall_eligible = !has_transmute
            && slot.iter().all(|p| p.distinct_reward)
            && !slot.iter().any(|p| p.requirement.allow_extra_copies);
        if live == 0 {
            if !vault_possible {
                return false;
            }
            if pending_vault_only_len < pending_vault_only.len() {
                pending_vault_only[pending_vault_only_len] = (slot_idx, hall_eligible);
                pending_vault_only_len += 1;
            }
            continue;
        }
        if hall_eligible {
            if (live & Quest::Imp.bit()) == 0
                && vault_possible
                && pending_hall_vault_len < pending_hall_vault.len()
            {
                pending_hall_vault[pending_hall_vault_len] = (slot_idx, live);
                pending_hall_vault_len += 1;
            } else {
                quest_only[usize::from(live)] += 1;
                quest_count += 1;
            }
        }
    }

    // Pass 2a: resolve slots where Vault is the sole remaining source.
    for &(slot_idx, hall_eligible) in &pending_vault_only[..pending_vault_only_len] {
        let slot = &pf.plan.slots[slot_idx];
        if !any_vault_alive(pf, slot, ctx, pool.as_deref_mut()) {
            return false;
        }
        if hall_eligible {
            quest_only[usize::from(Quest::Imp.bit())] += 1;
            quest_count += 1;
        }
    }

    // Pass 2b: Hall's condition (only consult Vault if non-Vault masks conflict).
    let total_hall = quest_count + u32::try_from(pending_hall_vault_len).unwrap_or(0);
    if total_hall >= 2 && !halls_holds(&quest_only) {
        return false;
    }
    if total_hall >= 2 && pending_hall_vault_len > 0 {
        let mut without_vault = quest_only;
        for &(_, live) in &pending_hall_vault[..pending_hall_vault_len] {
            without_vault[usize::from(live)] += 1;
        }
        if !halls_holds(&without_vault) {
            for &(slot_idx, mut live) in &pending_hall_vault[..pending_hall_vault_len] {
                let slot = &pf.plan.slots[slot_idx];
                if any_vault_alive(pf, slot, ctx, pool.as_deref_mut()) {
                    live |= Quest::Imp.bit();
                }
                quest_only[usize::from(live)] += 1;
            }
            if !halls_holds(&quest_only) {
                return false;
            }
        }
    }

    // Pass 2c: multi-copy deck bounds before room probing.
    if !super::multi_deck::multi_copy_decks_viable(
        pf,
        ctx.depth,
        ctx.generator,
        ctx.items,
        ctx.quests,
        ctx.vault_depth,
        pool.as_deref_mut(),
    ) {
        return false;
    }

    // Pass 3: lazy room probing (fewest viable floors first to reject cheapest).
    pending_open[..pending_open_len].sort_unstable_by_key(|&(_, hint)| hint);
    for &(slot_idx, _) in &pending_open[..pending_open_len] {
        let slot = &pf.plan.slots[slot_idx];
        if any_vault_alive(pf, slot, ctx, pool.as_deref_mut()) {
            continue;
        }
        if !lazy_open_viable(
            pf,
            slot,
            ctx.depth,
            run,
            limited,
            quests_state,
            pool.as_deref_mut(),
            allow_probing,
        ) {
            return false;
        }
    }
    true
}

fn halls_holds(quest_only: &[u16; 16]) -> bool {
    (1_u8..16).all(|subset| {
        let needed: u32 = (1_u8..16)
            .filter(|&m| m & !subset == 0)
            .map(|m| u32::from(quest_only[usize::from(m)]))
            .sum();
        needed <= subset.count_ones()
    })
}

fn slot_vault_possible(slot: &[RequirementPlan], ctx: Ctx<'_>) -> bool {
    slot.iter().any(|p| {
        p.vault
            && !is_transmuted(p)
            && (ctx.quests.imp.is_none()
                || ctx.vault_depth.is_some()
                || quest_item_in_items(p, ctx.items, ItemSource::VaultTreasure))
    })
}

fn quest_item_in_items(p: &RequirementPlan, items: &[WorldItem], source: ItemSource) -> bool {
    items
        .iter()
        .any(|it| it.depth <= p.max_depth && it.source == source && p.requirement.matches(it))
}

fn member_quest_mask(pf: &SeedPreflight<'_>, p: &RequirementPlan, ctx: Ctx<'_>) -> u8 {
    if is_transmuted(p) {
        return 0;
    }
    let mut live = 0_u8;
    if (p.quests & Quest::Ghost.bit()) != 0
        && if ctx.quests.ghost.is_some() {
            quest_item_in_items(p, ctx.items, ItemSource::GhostReward)
        } else {
            ctx.depth < 4.min(p.max_depth)
        }
    {
        live |= Quest::Ghost.bit();
    }
    if (p.quests & Quest::Wandmaker.bit()) != 0
        && if ctx.quests.wandmaker.is_some() {
            quest_item_in_items(p, ctx.items, ItemSource::WandmakerReward)
        } else {
            wandmaker_viable(&pf.preview, p, ctx.depth, ctx.generator)
        }
    {
        live |= Quest::Wandmaker.bit();
    }
    if (p.quests & Quest::Blacksmith.bit()) != 0
        && if ctx.quests.blacksmith.is_some() {
            quest_item_in_items(p, ctx.items, ItemSource::BlacksmithReward)
        } else {
            pf.blacksmith_viable(p, ctx.depth)
        }
    {
        live |= Quest::Blacksmith.bit();
    }
    if p.imp_reward
        && if ctx.quests.imp.is_some() {
            quest_item_in_items(p, ctx.items, ItemSource::ImpReward)
        } else {
            imp_reward_viable(&pf.preview, p, ctx.depth, ctx.generator)
        }
    {
        live |= Quest::Imp.bit();
    }
    live
}

fn any_vault_alive(
    pf: &mut SeedPreflight<'_>,
    slot: &[RequirementPlan],
    ctx: Ctx<'_>,
    mut pool: Option<&mut Tier1Pool>,
) -> bool {
    slot.iter().any(|p| {
        if !p.vault || is_transmuted(p) {
            return false;
        }
        if ctx.quests.imp.is_none() || ctx.vault_depth.is_some() {
            pf.vault_viable(p, ctx.depth, ctx.vault_depth, pool.as_deref_mut())
        } else {
            quest_item_in_items(p, ctx.items, ItemSource::VaultTreasure)
        }
    })
}
