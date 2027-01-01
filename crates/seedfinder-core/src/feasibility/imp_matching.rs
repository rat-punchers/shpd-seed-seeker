//! Imp reward-option matchers, mid-City Imp-roll early exit, and preflight
//! configuration derived from a [`QueryPlan`].

use crate::catalog::{
    Effect, ItemId, ItemKind, WeaponCategory, WeaponEffect, item as catalog_item,
};
use crate::equipment::EquipmentRoll;
use crate::generator::deck_sequence_from_category;
use crate::model::{Accessibility, ItemSource, WorldItem};
use crate::quests::{ImpRewardOption, QuestSummary, WandmakerQuestType};
use crate::run::{GeneratorCategory, GeneratorState};

use super::deck_bounds::{
    dropped_usize, item_in_deck_window, max_ring_draws_range, max_wand_draws_range,
};
use super::quest_preview::{ImpFloorRolls, ImpPreview};
use super::seed_preview::{PreflightConfig, SeedPreview};
use super::{QUESTS, QueryPlan, Quest, RequirementPlan};

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn imp_rolls_match(
    rolls: ImpFloorRolls,
    imp: ImpPreview,
    plan: &RequirementPlan,
    completed_depth: u8,
    generator: &GeneratorState,
    preview: &SeedPreview,
    art_dropped: usize,
    max_art_before: usize,
) -> bool {
    let req = &plan.requirement;
    if req.source.is_some_and(|s| s != ItemSource::ImpReward) {
        return false;
    }
    match req.kind {
        ItemKind::Artifact => {
            if rolls.opt0_ring_upgrade.is_some()
                || !req.upgrade.matches(5)
                || !req.effect.matches(None)
            {
                return false;
            }
            let Some(target) = req.item else {
                return true;
            };
            let end = art_dropped
                .saturating_add(max_art_before)
                .min(preview.artifact_order.len().saturating_sub(1));
            preview
                .artifact_order
                .get(art_dropped..=end)
                .is_some_and(|slice| slice.contains(&target))
        }
        ItemKind::Ring => {
            let upgrade_ok = req.upgrade.matches(rolls.ring_upgrade)
                || rolls
                    .opt0_ring_upgrade
                    .is_some_and(|u| req.upgrade.matches(u));
            if !upgrade_ok || !req.effect.matches(None) {
                return false;
            }
            let Some(target) = req.item.filter(|_| !preview.ring_order.is_empty()) else {
                return true;
            };
            let start = dropped_usize(generator, GeneratorCategory::Ring);
            let before = max_ring_draws_range(
                preview,
                generator,
                completed_depth + 1,
                imp.depth - 1,
                false,
            );
            let end = start
                .saturating_add(before)
                .saturating_add(1 + usize::from(rolls.extra_ring_draws));
            item_in_deck_window(&preview.ring_order, target, start, end)
        }
        ItemKind::Weapon => {
            let check = |tier: u8, cat: WeaponCategory, upgrade: u8, eff: WeaponEffect| {
                if !(req.tier.matches(Some(tier))
                    && req.weapon_category.is_none_or(|wanted| wanted == cat)
                    && req.item.is_none_or(|id| {
                        let info = catalog_item(id);
                        info.tier == Some(tier) && id.weapon_category() == Some(cat)
                    })
                    && req.upgrade.matches(upgrade)
                    && req.effect.matches(Some(Effect::Weapon(eff))))
                {
                    return false;
                }
                if completed_depth + 1 == imp.depth
                    && let Some(target) = req.item
                {
                    let deck_cat = match (tier, cat) {
                        (5, WeaponCategory::Melee) => GeneratorCategory::WeaponTier5,
                        (5, WeaponCategory::Thrown) => GeneratorCategory::MissileTier5,
                        (4, WeaponCategory::Melee) => GeneratorCategory::WeaponTier4,
                        _ => GeneratorCategory::MissileTier4,
                    };
                    let next = deck_sequence_from_category(generator.category(deck_cat), 1);
                    if next.first().copied().flatten() != Some(target) {
                        return false;
                    }
                }
                true
            };
            check(5, rolls.t5_category(), rolls.t5_upgrade, rolls.t5_effect)
                || check(4, rolls.t4_category(), rolls.t4_upgrade, rolls.t4_effect)
        }
        ItemKind::Armor => {
            let armor = WorldItem::from_equipment_roll(
                ItemId::PlateArmor,
                EquipmentRoll {
                    upgrade: rolls.armor_upgrade,
                    effect: Some(Effect::Armor(rolls.armor_glyph)),
                    cursed: false,
                },
                imp.depth,
                ItemSource::ImpReward,
                Accessibility::Choice {
                    group: 0,
                    option: 4,
                },
            );
            req.matches(&armor)
        }
        ItemKind::Wand => {
            if !req.upgrade.matches(rolls.wand_upgrade) || !req.effect.matches(None) {
                return false;
            }
            let Some(target) = req.item.filter(|_| !preview.wand_order.is_empty()) else {
                return true;
            };
            let start = dropped_usize(generator, GeneratorCategory::Wand);
            let before = max_wand_draws_range(
                preview,
                generator,
                completed_depth + 1,
                imp.depth - 1,
                true,
                false,
            );
            item_in_deck_window(
                &preview.wand_order,
                target,
                start,
                start.saturating_add(before).saturating_add(1),
            )
        }
        ItemKind::Trinket => false,
    }
}

/// Early abort inside `city_floor` right after `init_regular_rooms` rolls the
/// exact 6 Imp reward options, before layout, painting, mobs, or Vault.
pub(crate) fn continue_after_imp_roll(
    plan: &QueryPlan,
    imp_depth: u8,
    options: &[ImpRewardOption],
    items: &[WorldItem],
    quests: QuestSummary,
) -> bool {
    let imp_items: Vec<WorldItem> = (0_u8..)
        .zip(options)
        .filter_map(|(option, reward)| {
            let (item, roll) = reward.searchable()?;
            let acc = Accessibility::Choice { group: 0, option };
            Some(WorldItem::from_equipment_roll(
                item,
                roll,
                imp_depth,
                ItemSource::ImpReward,
                acc,
            ))
        })
        .collect();
    plan.slots.iter().enumerate().all(|(slot_idx, slot)| {
        plan.waivable(slot_idx)
            || slot.iter().any(|p| p.requirement.level_sum.is_some())
            || slot.iter().any(|p| {
                let other = p.quests & !Quest::Imp.bit();
                p.requirement.trinket_transmutations > 0
                    || p.requirement.artifact_transmutations > 0
                    || p.open_deadline.is_some_and(|d| d >= imp_depth)
                    || p.vault
                    || already_satisfied_non_transmuted(p, items)
                    || (other != 0
                        && QUESTS.into_iter().any(|q| {
                            other & q.bit() != 0
                                && quest_still_possible(q, p, imp_depth.saturating_sub(1), quests)
                        }))
                    || (p.imp_reward
                        && imp_depth <= p.max_depth
                        && imp_items.iter().any(|item| p.requirement.matches(item)))
            })
    })
}

pub(crate) fn compute_config(
    last_room_depth: u8,
    wandmaker_deadline: Option<(WandmakerQuestType, u8)>,
    blacksmith_deadline: Option<u8>,
    slots: &[Vec<RequirementPlan>],
    waivable: &[bool],
    generation_depth: u8,
) -> PreflightConfig {
    let mut cfg = PreflightConfig {
        preview_depth: last_room_depth.max(wandmaker_deadline.map_or(0, |(_, d)| d)),
        ..PreflightConfig::default()
    };
    if blacksmith_deadline.is_some_and(|d| d > 0 && d < 14) {
        cfg.predict_blacksmith = true;
        cfg.preview_depth = cfg.preview_depth.max(14.min(generation_depth));
    }
    let mut has_imp_or_vault = false;
    for (idx, slot) in slots.iter().enumerate() {
        if waivable.get(idx).copied().unwrap_or(false)
            || slot.iter().any(|p| p.requirement.level_sum.is_some())
        {
            continue;
        }
        let all_restricted = slot
            .iter()
            .all(|p| p.open_deadline.is_none() || super::prize_rooms::constrained(p));
        if all_restricted && slot.iter().any(super::prize_rooms::constrained) {
            cfg.check_prize_rooms = true;
            for deadline in slot.iter().filter_map(|p| p.open_deadline) {
                cfg.preview_depth = cfg.preview_depth.max(deadline);
            }
        }
        let imp_or_vault = slot.iter().any(|p| p.imp_reward || p.vault);
        has_imp_or_vault |= imp_or_vault;
        if all_restricted
            && slot
                .iter()
                .any(|p| (p.quests & Quest::Blacksmith.bit()) != 0)
        {
            cfg.predict_blacksmith = true;
            cfg.preview_depth = cfg.preview_depth.max(14.min(generation_depth));
        }
        if all_restricted && imp_or_vault {
            cfg.predict_imp = true;
            cfg.need_artifact_deck = true;
            cfg.preview_depth = cfg.preview_depth.max(19.min(generation_depth));
        }
        let slot_depth = slot.iter().map(|p| p.max_depth).max().unwrap_or(0);
        let all_named = |kind: ItemKind, no_art_transmute: bool| {
            slot.iter().all(|p| {
                p.requirement.kind == kind
                    && p.requirement.item.is_some()
                    && (!no_art_transmute || p.requirement.artifact_transmutations == 0)
            })
        };
        if all_named(ItemKind::Artifact, false) {
            cfg.need_artifact_deck = true;
            cfg.preview_depth = cfg.preview_depth.max(slot_depth);
        }
        if all_named(ItemKind::Wand, true) {
            cfg.need_wand_deck = true;
            cfg.preview_depth = cfg.preview_depth.max(slot_depth);
        }
        if all_named(ItemKind::Ring, true) {
            cfg.need_ring_deck = true;
            cfg.preview_depth = cfg.preview_depth.max(slot_depth);
        }
    }
    if cfg.preview_depth >= 17 && has_imp_or_vault {
        cfg.predict_imp = true;
        cfg.need_artifact_deck = true;
    }
    cfg
}

pub(crate) fn already_satisfied_non_transmuted(
    plan: &RequirementPlan,
    items: &[WorldItem],
) -> bool {
    plan.requirement.artifact_transmutations == 0
        && plan.requirement.trinket_transmutations == 0
        && items
            .iter()
            .any(|item| item.depth <= plan.max_depth && plan.requirement.matches(item))
}

fn quest_still_possible(
    quest: Quest,
    plan: &RequirementPlan,
    completed_depth: u8,
    quests: QuestSummary,
) -> bool {
    let resolved = match quest {
        Quest::Ghost => quests.ghost.is_some(),
        Quest::Wandmaker => quests.wandmaker.is_some(),
        Quest::Blacksmith => quests.blacksmith.is_some(),
        Quest::Imp => quests.imp.is_some(),
    };
    !resolved && completed_depth < quest.window().1.min(plan.max_depth)
}
