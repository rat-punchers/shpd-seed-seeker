//! Deck-window reachability checks for open drops, transmuted artifacts,
//! Wandmaker rewards, and Imp floor-RNG + deck combinations.

use crate::catalog::{ItemId, ItemKind, item as catalog_item};
use crate::model::WorldItem;
use crate::run::{GeneratorCategory, GeneratorState};

use super::RequirementPlan;
use super::deck_bounds::{
    ARTIFACT_DECK_SIZE, artifact_draw_bounds, dropped_usize, has_ring_wand_bypass,
    item_in_deck_window, max_ring_draws_range, max_wand_draws_range,
};
use super::imp_matching::imp_rolls_match;
use super::quest_preview::{ImpFloorRolls, simulate_imp_ring_fallback};
use super::seed_preview::SeedPreview;

pub(crate) fn transmuted_artifact_viable(
    preview: &SeedPreview,
    plan: &RequirementPlan,
    completed_depth: u8,
    generator: &GeneratorState,
    items: &[WorldItem],
) -> bool {
    let Some(target) = plan.requirement.item else {
        return true;
    };
    if preview.artifact_order.is_empty() {
        return true;
    }
    let Some(pos) = preview.artifact_order.iter().position(|&id| id == target) else {
        return false;
    };
    let dropped = dropped_usize(generator, GeneratorCategory::Artifact);
    let (_, max_rem) = artifact_draw_bounds(
        preview,
        generator,
        completed_depth + 1,
        plan.max_depth,
        true,
    );
    let has_donor = items.iter().any(|item| {
        item.depth <= plan.max_depth && catalog_item(item.item).kind == ItemKind::Artifact
    });
    (has_donor || max_rem > 0)
        && dropped
            .saturating_add(max_rem)
            .saturating_add(usize::from(plan.requirement.artifact_transmutations))
            > pos
}

pub(crate) fn open_deck_reachable(
    preview: &SeedPreview,
    plan: &RequirementPlan,
    completed_depth: u8,
    deadline: u8,
    generator: &GeneratorState,
) -> bool {
    let Some(target) = plan.requirement.item else {
        return true;
    };
    let from = completed_depth + 1;
    match plan.requirement.kind {
        ItemKind::Artifact if !preview.artifact_order.is_empty() => {
            let Some(pos) = preview.artifact_order.iter().position(|&id| id == target) else {
                return false;
            };
            let dropped = dropped_usize(generator, GeneratorCategory::Artifact);
            if pos < dropped {
                return false;
            }
            let (_, max_rem) = artifact_draw_bounds(preview, generator, from, deadline, true);
            dropped.saturating_add(max_rem) > pos
        }
        ItemKind::Wand if !preview.wand_order.is_empty() => {
            if has_ring_wand_bypass(preview, from, deadline) {
                return true;
            }
            let start = dropped_usize(generator, GeneratorCategory::Wand);
            let rem = max_wand_draws_range(preview, generator, from, deadline, true, true);
            item_in_deck_window(
                &preview.wand_order,
                target,
                start,
                start.saturating_add(rem),
            )
        }
        ItemKind::Ring if !preview.ring_order.is_empty() => {
            if has_ring_wand_bypass(preview, from, deadline) {
                return true;
            }
            let art_dropped = dropped_usize(generator, GeneratorCategory::Artifact);
            let (_, max_art) = artifact_draw_bounds(preview, generator, from, deadline, true);
            if art_dropped.saturating_add(max_art) >= ARTIFACT_DECK_SIZE {
                return true;
            }
            let start = dropped_usize(generator, GeneratorCategory::Ring);
            let rem = max_ring_draws_range(preview, generator, from, deadline, true);
            item_in_deck_window(
                &preview.ring_order,
                target,
                start,
                start.saturating_add(rem),
            )
        }
        _ => true,
    }
}

pub(crate) fn wandmaker_viable(
    preview: &SeedPreview,
    plan: &RequirementPlan,
    completed_depth: u8,
    generator: &GeneratorState,
) -> bool {
    let Some((_, wm_depth)) = preview.wandmaker else {
        return completed_depth < 9.min(plan.max_depth);
    };
    if completed_depth >= wm_depth || wm_depth > plan.max_depth {
        return false;
    }
    let Some(target) = plan.requirement.item else {
        return true;
    };
    if preview.wand_order.is_empty() {
        return true;
    }
    let start = dropped_usize(generator, GeneratorCategory::Wand);
    let rem = max_wand_draws_range(
        preview,
        generator,
        completed_depth + 1,
        wm_depth,
        true,
        false,
    );
    item_in_deck_window(
        &preview.wand_order,
        target,
        start,
        start.saturating_add(rem),
    )
}

pub(crate) fn imp_reward_viable(
    preview: &SeedPreview,
    plan: &RequirementPlan,
    completed_depth: u8,
    generator: &GeneratorState,
) -> bool {
    let Some(imp) = preview.imp else {
        return completed_depth < 19.min(plan.max_depth);
    };
    if completed_depth >= imp.depth || imp.depth > plan.max_depth {
        return false;
    }
    let art_dropped = dropped_usize(generator, GeneratorCategory::Artifact);
    let (min_art_before, max_art_before) = artifact_draw_bounds(
        preview,
        generator,
        completed_depth + 1,
        imp.depth - 1,
        false,
    );
    let first = art_dropped.saturating_add(min_art_before);
    let last = art_dropped.saturating_add(max_art_before);
    let sb_pos = preview
        .artifact_order
        .iter()
        .position(|&id| id == ItemId::UnstableSpellbook);
    let sb_possible = sb_pos.is_some_and(|pos| (first..=last).contains(&pos));
    let non_sb_possible = first < ARTIFACT_DECK_SIZE
        && !(sb_pos == Some(first) && first == last.min(ARTIFACT_DECK_SIZE - 1));
    let check = |rolls: ImpFloorRolls| {
        imp_rolls_match(
            rolls,
            imp,
            plan,
            completed_depth,
            generator,
            preview,
            first,
            last - first,
        )
    };
    let count = usize::from(imp.variant_count);
    if (non_sb_possible && imp.normal[..count].iter().copied().any(check))
        || (sb_possible && imp.spellbook[..count].iter().copied().any(check))
    {
        return true;
    }
    if last >= ARTIFACT_DECK_SIZE {
        let matches = |retries| {
            (0..count).any(|variant| check(simulate_imp_ring_fallback(imp, variant, retries)))
        };
        if matches(0) {
            return true;
        }
        let before = max_ring_draws_range(
            preview,
            generator,
            completed_depth + 1,
            imp.depth - 1,
            false,
        );
        return (1..=super::quest_duplicates::ring_retries(generator, before)).any(matches);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feasibility::QueryPlan;
    use crate::run::RunState;

    #[test]
    fn imp_can_offer_first_spellbook_only_before_forced_overall_draw() {
        let query = crate::json_query::decode(
            r#"{"max_depth":19,"requirements":[{"item":"unstable_spellbook","source":"imp_reward"}]}"#,
        )
        .unwrap();
        let plan = QueryPlan::analyze(&query);
        let mut run = RunState::new(0);
        let mut preview = SeedPreview::compute(
            plan.preflight_config,
            &plan.floor_requirements,
            None,
            &run,
            Some(None),
        )
        .unwrap();
        let imp = preview.imp.unwrap();
        let book = preview
            .artifact_order
            .iter()
            .position(|&item| item == ItemId::UnstableSpellbook)
            .unwrap();
        preview.artifact_order.swap(0, book);

        // Leave the Artifact as the only card in the live overall deck.
        // The Imp draws directly from the identity deck before ordinary
        // items on its floor, but even one intervening floor consumes it.
        run.generator.using_first_deck = false;
        run.generator.category_probabilities.fill(0.0);
        run.generator.category_probabilities[GeneratorCategory::Artifact as usize] = 1.0;
        let can_offer =
            |completed| imp_reward_viable(&preview, &plan.slots[0][0], completed, &run.generator);
        assert!(can_offer(imp.depth - 1));
        assert!(!can_offer(imp.depth - 2));
    }
}
