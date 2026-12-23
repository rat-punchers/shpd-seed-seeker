//! Vault-24 superset slot compilation for [`super::compile_query_plan`].

#![forbid(unsafe_code)]

use crate::catalog::{ITEMS, ItemId, ItemKind};
use crate::feasibility::{QueryPlan, Quest, RequirementPlan};
use crate::flat_abi::FlatPreflightQuery;
use crate::query::{EffectRequirement, Requirement, UpgradeRequirement};
use crate::quests::WandmakerQuestType;
use crate::vault_loot::tier_refill_could_match_any;

type Q = FlatPreflightQuery;

pub(super) fn compile_quests(plan: &QueryPlan, out: &mut FlatPreflightQuery) {
    let mut wm_wanted = 0_u32;
    let mut wm_dl: Option<u8> = None;
    if let Some((variant, deadline)) = plan.wandmaker_deadline
        && (7..=9).contains(&deadline)
    {
        wm_wanted = match variant {
            WandmakerQuestType::CorpseDust => 1,
            WandmakerQuestType::ElementalEmbers => 2,
            WandmakerQuestType::Rotberry => 3,
        };
        wm_dl = Some(deadline);
    }
    let mut bs_dl = plan.blacksmith_deadline.filter(|&d| (12..=13).contains(&d));

    for (idx, slot) in plan.slots.iter().enumerate() {
        if plan.waivable(idx)
            || slot.is_empty()
            || slot
                .iter()
                .any(|p| p.open_deadline.is_some() || p.vault || p.requirement.level_sum.is_some())
        {
            continue;
        }
        let slot_max = slot.iter().map(|p| p.max_depth).max().unwrap_or(24);
        if slot.iter().all(|p| p.quests == Quest::Wandmaker.bit()) && (7..=8).contains(&slot_max) {
            wm_dl = Some(wm_dl.map_or(slot_max, |cur| cur.min(slot_max)));
        }
        if slot.iter().all(|p| p.quests == Quest::Blacksmith.bit()) && (12..=13).contains(&slot_max)
        {
            bs_dl = Some(bs_dl.map_or(slot_max, |cur| cur.min(slot_max)));
        }
    }

    if let Some(dl) = wm_dl {
        out.flags |= Q::FLAG_CHECK_WANDMAKER;
        out.quest_req_packed |= wm_wanted | (u32::from(dl) << 2);
    }
    if let Some(dl) = bs_dl {
        out.flags |= Q::FLAG_CHECK_BLACKSMITH;
        out.quest_req_packed |= u32::from(dl) << 8;
    }
}

fn static_vault_parchment(plan: &QueryPlan, out: &FlatPreflightQuery) -> Option<bool> {
    if let Some(policy) = &plan.auto_trinket {
        return (!policy.preferred().contains(&ItemId::ParchmentScrap)).then_some(false);
    }
    let parchment_selectable = plan
        .selected_slots
        .iter()
        .flatten()
        .any(|r| r.trinket_transmutations == 0 && r.item == Some(ItemId::ParchmentScrap));
    if !parchment_selectable {
        return Some(false);
    }
    let only_parchment = plan
        .selected_slots
        .iter()
        .flatten()
        .filter(|r| r.trinket_transmutations == 0)
        .all(|r| r.item == Some(ItemId::ParchmentScrap));
    let guaranteed_offered = (out.flags & Q::FLAG_CHECK_TRINKETS) != 0
        && (out.flags & Q::FLAG_TRINKET_MODE_ANY) == 0
        && (out.trinket_offer_mask & (1_u32 << 1)) != 0;
    (only_parchment && guaranteed_offered).then_some(true)
}

struct CompiledVaultSlot {
    masks: [u32; 4],
    item_count: u32,
    packed: u32,
    wpn_eff: u32,
    arm_eff: u32,
    min_upg: u8,
    exact: bool,
    req_eff: bool,
    max_depth: u8,
}

pub(super) fn compile_vault(plan: &QueryPlan, out: &mut FlatPreflightQuery) {
    if !plan.needs_vault_treasure {
        return;
    }
    let Some(has_parchment) = static_vault_parchment(plan, out) else {
        return;
    };

    let mut compiled: Vec<CompiledVaultSlot> = plan
        .slots
        .iter()
        .enumerate()
        .filter(|(idx, _)| !plan.waivable(*idx))
        .filter_map(|(_, slot)| compile_single_vault_slot(slot))
        .collect();
    if compiled.is_empty() {
        return;
    }
    compiled.sort_by_key(|s| {
        (
            s.item_count,
            std::cmp::Reverse(s.min_upg),
            std::cmp::Reverse(s.exact),
            std::cmp::Reverse(s.req_eff),
            s.max_depth,
        )
    });
    compiled.truncate(4);

    out.flags |= Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN;
    out.trinket_selected_id = if has_parchment { 1 } else { 0xFF };
    #[allow(clippy::cast_possible_truncation)]
    {
        out.vault_slot_count = compiled.len() as u32;
    }
    for (idx, slot) in compiled.into_iter().enumerate() {
        out.vault_slot_masks[idx] = slot.masks;
        out.vault_tier_min_upg[idx] = slot.packed;
        if slot.req_eff {
            out.vault_effect_mask[0] |= slot.wpn_eff;
            out.vault_effect_mask[1] |= slot.arm_eff;
        }
    }
}

fn compile_single_vault_slot(slot: &[RequirementPlan]) -> Option<CompiledVaultSlot> {
    let pure_vault = !slot.is_empty()
        && slot.iter().all(|p| {
            p.vault
                && !p.imp_reward
                && p.open_deadline.is_none()
                && (p.quests & !Quest::Imp.bit()) == 0
                && p.requirement.level_sum.is_none()
                && p.requirement.trinket_transmutations == 0
                && p.requirement.artifact_transmutations == 0
        });
    if !pure_vault {
        return None;
    }

    let mut masks = [0_u32; 4];
    for rp in slot {
        add_matching_items(&rp.requirement, &mut masks);
    }
    let item_count: u32 = masks.iter().map(|w| w.count_ones()).sum();
    if item_count == 0 {
        return None;
    }

    let exact_val = match slot[0].requirement.upgrade {
        UpgradeRequirement::Exact(u)
            if u <= 15
                && slot
                    .iter()
                    .all(|p| p.requirement.upgrade == UpgradeRequirement::Exact(u)) =>
        {
            Some(u)
        }
        _ => None,
    };
    let (min_upg, exact) = if let Some(u) = exact_val {
        (u, true)
    } else {
        let min_u = slot
            .iter()
            .map(|p| match p.requirement.upgrade {
                UpgradeRequirement::Any => 0,
                UpgradeRequirement::Exact(u) | UpgradeRequirement::AtLeast(u) => u,
            })
            .min()
            .unwrap_or(0)
            .min(15);
        (min_u, false)
    };

    let req_eff = slot
        .iter()
        .all(|p| matches!(p.requirement.effect, EffectRequirement::OneOf(_)));
    let (mut wpn_eff, mut arm_eff) = (0_u32, 0_u32);
    if req_eff {
        for rp in slot {
            if let EffectRequirement::OneOf(set) = rp.requirement.effect {
                match set.family() {
                    ItemKind::Weapon => wpn_eff |= set.raw_mask(),
                    ItemKind::Armor => arm_eff |= set.raw_mask(),
                    _ => {}
                }
            }
        }
    }

    let mut refill_mask = 0_u8;
    for tier in 0..4_u8 {
        if slot
            .iter()
            .any(|p| tier_refill_could_match_any(tier, &p.requirement))
        {
            refill_mask |= 1_u8 << tier;
        }
    }
    let max_depth = slot.iter().map(|p| p.max_depth).max().unwrap_or(19).min(19);
    let b0 = (min_upg & 0x0F) | ((refill_mask & 0x0F) << 4);
    let sf = u8::from(req_eff) | (u8::from(exact) << 2);
    let packed = u32::from_le_bytes([b0, max_depth, sf, 0]);

    Some(CompiledVaultSlot {
        masks,
        item_count,
        packed,
        wpn_eff,
        arm_eff,
        min_upg,
        exact,
        req_eff,
        max_depth,
    })
}

fn add_matching_items(req: &Requirement, masks: &mut [u32; 4]) {
    for entry in ITEMS {
        if entry.kind != req.kind {
            continue;
        }
        if req.item.is_some_and(|wanted| wanted != entry.id) {
            continue;
        }
        if req
            .weapon_category
            .is_some_and(|wanted| entry.id.weapon_category() != Some(wanted))
        {
            continue;
        }
        if !req.tier.matches(entry.tier) {
            continue;
        }
        let id = entry.id as usize;
        masks[id / 32] |= 1_u32 << (id % 32);
    }
}
