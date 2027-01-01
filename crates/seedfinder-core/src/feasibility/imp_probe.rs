//! Probe selected floors for artifact-dependent Imp rewards and lazy depth-0
//! prize-room checks. Keep ordinary drops, quest rewards and vault alternatives
//! eligible.

use crate::feasibility::{
    Quest,
    artifact_probe::{self, is_probe_safe_trinket},
    deck_reachability::imp_reward_viable,
};
use crate::flat_engine::Tier1Pool;
use crate::level_prelude::LimitedDrops;
use crate::quests::{QuestState, QuestSummary};
use crate::run::RunState;

use super::{SeedPreflight, SeedPreview, slot_checks};

impl SeedPreflight<'_> {
    pub(crate) fn refine_rooms(&mut self, run: &RunState, pool: &mut Tier1Pool) -> bool {
        if !is_probe_safe_trinket(self.selected_trinket) {
            return true;
        }
        let mut imp_refined = false;
        let mut probed_imp_floors = 0_u32;
        if self.preview.imp.is_some() {
            for (index, slot) in self.plan.slots.iter().enumerate() {
                if self.plan.waivable(index)
                    || !slot.iter().all(|p| {
                        p.imp_reward
                            && p.open_deadline.is_none()
                            && !p.vault
                            && p.quests == Quest::Imp.bit()
                            && p.requirement.level_sum.is_none()
                            && p.requirement.artifact_transmutations == 0
                            && p.requirement.trinket_transmutations == 0
                    })
                {
                    continue;
                }
                let possible = |preview: &SeedPreview| {
                    slot.iter()
                        .any(|p| imp_reward_viable(preview, p, 0, &run.generator))
                };
                // Even ruling out every room direct artifact request cannot
                // eliminate post-room draws or ordinary Imp rolls.
                let saved = self.preview.budgets;
                for budget in &mut self.preview.budgets {
                    budget.direct_artifact_max = budget.post_room_direct_artifact_max;
                }
                let probe = !possible(&self.preview);
                self.preview.budgets = saved;
                if probe {
                    imp_refined = true;
                    if !artifact_probe::refine(
                        &mut self.preview,
                        run,
                        self.selected_trinket,
                        &mut probed_imp_floors,
                        pool,
                        possible,
                    ) {
                        return false;
                    }
                }
            }
        }
        if self.plan.preflight_config.check_prize_rooms || imp_refined {
            let empty_quests = QuestState::new();
            if !slot_checks::check_all_slots(
                self,
                0,
                run,
                LimitedDrops::default(),
                &empty_quests,
                &[],
                QuestSummary::default(),
                None,
                Some(pool),
                true,
            ) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenges::Challenges;
    use crate::feasibility::QueryPlan;
    use crate::feasibility::prize_rooms::{floor_can_supply, probed_item_could_match};
    use crate::flat_engine::floor::{FloorGoal, generate_regular_floor_gated};
    use crate::model::ItemSource;
    use crate::query::{Requirement, UpgradeRequirement};
    use crate::rng::{DepthSeedStream, RandomStack};
    use crate::run::GeneratorCategory;
    use crate::shop::ShopRunState;

    #[test]
    #[allow(clippy::too_many_lines)]
    fn isolated_rooms_bound_real_draws_and_bonus_prizes() {
        let bonus_weapon = Requirement {
            upgrade: UpgradeRequirement::AtLeast(3),
            ..Requirement::any(crate::catalog::ItemKind::Weapon)
        };
        let bonus_armor = Requirement {
            upgrade: UpgradeRequirement::AtLeast(3),
            ..Requirement::any(crate::catalog::ItemKind::Armor)
        };
        let query = crate::json_query::decode(
            r#"{"max_depth":19,"requirements":[{"item":"runic_blade","upgrade":5}]}"#,
        )
        .unwrap();
        let plan = QueryPlan::analyze(&query);
        let mut pool = Tier1Pool::new();
        let mut cuts = 0;
        let mut smaller = 0;
        let mut chasms = 0;
        let mut excluded = 0;
        for index in 0..256_i64 {
            let seed = (index * 3_355_211_884_971 + 812_345_678_901) % 26_i64.pow(9);
            let challenges = if index % 2 == 0 {
                Challenges::NONE
            } else {
                Challenges::LEVEL_GENERATION
            };
            let mut run = RunState::with_challenges_for_search(seed, challenges);
            if let Ok(Some(mut pf)) =
                SeedPreflight::init_with_pool(&plan, &run, Some(None), false, &mut pool)
                && !pf.refine_rooms(&run, &mut pool)
            {
                cuts += 1;
            }
            let mut preview = SeedPreview::compute(
                plan.preflight_config,
                &plan.floor_requirements,
                None,
                &run,
                Some(None),
            )
            .unwrap();
            let original = preview.budgets;
            assert!(artifact_probe::refine(
                &mut preview,
                &run,
                Some(None),
                &mut 0,
                &mut pool,
                |_| true
            ));

            let imp_depth = preview.imp.unwrap().depth;
            let mut prize_mask = 0_u32;
            for d in (1..imp_depth).filter(|d| d % 5 != 0) {
                if artifact_probe::floor_is_probeable_for_loot(&preview, d, Some(None))
                    && (floor_can_supply(&preview, &bonus_weapon, d)
                        || floor_can_supply(&preview, &bonus_armor, d))
                {
                    prize_mask |= 1_u32 << d;
                }
            }
            let probes = artifact_probe::candidates_from(
                &preview,
                1,
                imp_depth.saturating_sub(1),
                &run,
                LimitedDrops::default(),
                &QuestState::new(),
                prize_mask,
                false,
            );
            let mut no_bonus = [false; 25];
            for probe in probes.iter().flatten() {
                let active = preview.budgets[usize::from(probe.depth)].trinket_active;
                if artifact_probe::probe_floor_loot(probe, &run, None, active, &mut pool)
                    == Some(true)
                    && !pool.floor_items.iter().any(|item| {
                        probed_item_could_match(&bonus_weapon, item)
                            || probed_item_could_match(&bonus_armor, item)
                    })
                {
                    no_bonus[usize::from(probe.depth)] = true;
                }
            }

            let mut limited = LimitedDrops::default();
            let mut quests = QuestState::new();
            let mut shop = ShopRunState::default();
            let mut seeds = DepthSeedStream::new(seed);
            let mut rng = RandomStack::with_base_seed(0);
            rng.skip_cosmetics = true;
            let category = GeneratorCategory::Artifact;
            for depth in (1..imp_depth).filter(|d| d % 5 != 0) {
                let i = usize::from(depth);
                let old_max = original[i].direct_artifact_max;
                let max = preview.budgets[i].direct_artifact_max;
                smaller += usize::from(max < old_max);
                chasms += usize::from(old_max - max >= 4);

                let before = run.generator.category(category).dropped;
                let first = run.generator.using_first_deck;
                let available = run.generator.category_probabilities[category as usize];
                rng.push(seeds.next_for_depth(u32::from(depth)));
                generate_regular_floor_gated(
                    &mut run,
                    &mut limited,
                    &mut quests,
                    &mut shop,
                    u32::from(depth),
                    None,
                    None,
                    None,
                    FloorGoal::Complete,
                    &mut pool,
                    &mut rng,
                )
                .unwrap()
                .unwrap();
                rng.pop();
                if no_bonus[i] {
                    excluded += 1;
                    assert!(
                        !pool.floor_items.iter().any(|item| {
                            item.upgrade >= 3
                                && matches!(
                                    item.source,
                                    ItemSource::Chest
                                        | ItemSource::SacrificialFire
                                        | ItemSource::Tomb
                                )
                        }),
                        "unexpected +3 at seed {seed}, floor {depth}"
                    );
                }
                let refill = first && !run.generator.using_first_deck;
                let remaining = run.generator.category_probabilities[category as usize];
                let used_overall = available + f32::from(u8::from(refill)) > remaining;
                let actual = run.generator.category(category).dropped - before;
                assert!(
                    actual <= i32::from(max) + i32::from(used_overall),
                    "seed {seed}, floor {depth}: {actual} draws, {max} direct, overall {used_overall}"
                );
            }
        }
        assert!(excluded > 0);
        assert!(
            cuts > 0 && smaller > 0 && chasms > 0,
            "{cuts}, {smaller}, {chasms}"
        );
    }
}
