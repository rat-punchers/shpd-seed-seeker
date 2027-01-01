//! Reordered slot viability checks: cheap non-open sources first, lazy room
//! probing via `lazy_probe`, and Hall's condition over the four quests.

use crate::catalog::ItemKind;
use crate::flat_engine::Tier1Pool;
use crate::level_prelude::LimitedDrops;
use crate::model::{ItemSource, WorldItem};
use crate::quests::{QuestState, QuestSummary};
use crate::run::{GeneratorState, RunState};

use super::SeedPreflight;
use super::lazy_probe::{cached_floor_alive, is_transmuted, lazy_open_viable};
use crate::feasibility::deck_reachability::{
    imp_reward_viable, open_deck_reachable, transmuted_artifact_viable, wandmaker_viable,
};
use crate::feasibility::prize_rooms::{floor_can_supply, required_rooms};
use crate::feasibility::{Quest, RequirementPlan, quest_for_source};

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
    let generator = &run.generator;
    let mut quest_only = [0_u16; 16];
    let mut quest_count = 0_u32;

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
                if transmuted_artifact_viable(&pf.preview, p, completed_depth, generator, items) {
                    non_quest_alive = true;
                    break;
                }
                continue;
            }
            if items.iter().any(|item| {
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

        if slot_open_cheap(pf, slot, completed_depth, generator) {
            // Cheap non-open quest checks first: if any survives, zero probing.
            let any_quest = slot.iter().any(|p| {
                member_quest_mask_cheap(pf, p, completed_depth, generator, items, quests) != 0
            });
            if any_quest
                || any_vault_alive(
                    pf,
                    slot,
                    completed_depth,
                    items,
                    quests,
                    pending_vault_depth,
                    pool.as_deref_mut(),
                )
            {
                continue;
            }
            if !lazy_open_viable(
                pf,
                slot,
                completed_depth,
                run,
                limited,
                quests_state,
                pool.as_deref_mut(),
                allow_probing,
            ) {
                return false;
            }
            continue;
        }

        let mut live = 0_u8;
        for p in slot {
            live |= member_quest_mask_cheap(pf, p, completed_depth, generator, items, quests);
        }
        if (live & Quest::Imp.bit()) == 0
            && any_vault_alive(
                pf,
                slot,
                completed_depth,
                items,
                quests,
                pending_vault_depth,
                pool.as_deref_mut(),
            )
        {
            live |= Quest::Imp.bit();
        }
        if live == 0 {
            return false;
        }
        if !has_transmute
            && slot[0].distinct_reward
            && !slot.iter().any(|p| p.requirement.allow_extra_copies)
        {
            quest_only[usize::from(live)] += 1;
            quest_count += 1;
        }
    }

    if quest_count >= 2 {
        for subset in 1_u8..16 {
            let mut needed = 0_u32;
            for mask in 1_u8..16 {
                if mask & !subset == 0 {
                    needed += u32::from(quest_only[usize::from(mask)]);
                }
            }
            if needed > subset.count_ones() {
                return false;
            }
        }
    }

    super::multi_deck::multi_copy_decks_viable(
        pf,
        completed_depth,
        generator,
        items,
        quests,
        pending_vault_depth,
        pool,
    )
}

fn slot_open_cheap(
    pf: &SeedPreflight<'_>,
    slot: &[RequirementPlan],
    completed_depth: u8,
    generator: &GeneratorState,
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

fn quest_item_in_items(p: &RequirementPlan, items: &[WorldItem], source: ItemSource) -> bool {
    items
        .iter()
        .any(|it| it.depth <= p.max_depth && it.source == source && p.requirement.matches(it))
}

fn member_quest_mask_cheap(
    pf: &SeedPreflight<'_>,
    p: &RequirementPlan,
    completed_depth: u8,
    generator: &GeneratorState,
    items: &[WorldItem],
    quests: QuestSummary,
) -> u8 {
    if is_transmuted(p) {
        return 0;
    }
    let mut live = 0_u8;
    if (p.quests & Quest::Ghost.bit()) != 0
        && (if quests.ghost.is_none() {
            completed_depth < 4.min(p.max_depth)
        } else {
            quest_item_in_items(p, items, ItemSource::GhostReward)
        })
    {
        live |= Quest::Ghost.bit();
    }
    if (p.quests & Quest::Wandmaker.bit()) != 0
        && (if quests.wandmaker.is_none() {
            wandmaker_viable(&pf.preview, p, completed_depth, generator)
        } else {
            quest_item_in_items(p, items, ItemSource::WandmakerReward)
        })
    {
        live |= Quest::Wandmaker.bit();
    }
    if (p.quests & Quest::Blacksmith.bit()) != 0
        && (if quests.blacksmith.is_none() {
            pf.blacksmith_viable(p, completed_depth)
        } else {
            quest_item_in_items(p, items, ItemSource::BlacksmithReward)
        })
    {
        live |= Quest::Blacksmith.bit();
    }
    if p.imp_reward
        && (if quests.imp.is_none() {
            imp_reward_viable(&pf.preview, p, completed_depth, generator)
        } else {
            quest_item_in_items(p, items, ItemSource::ImpReward)
        })
    {
        live |= Quest::Imp.bit();
    }
    live
}

fn any_vault_alive(
    pf: &mut SeedPreflight<'_>,
    slot: &[RequirementPlan],
    completed_depth: u8,
    items: &[WorldItem],
    quests: QuestSummary,
    pending_vault_depth: Option<u8>,
    mut pool: Option<&mut Tier1Pool>,
) -> bool {
    slot.iter().any(|p| {
        if !p.vault || is_transmuted(p) {
            return false;
        }
        if quests.imp.is_none() || pending_vault_depth.is_some() {
            pf.vault_viable(p, completed_depth, pending_vault_depth, pool.as_deref_mut())
        } else {
            quest_item_in_items(p, items, ItemSource::VaultTreasure)
        }
    })
}
