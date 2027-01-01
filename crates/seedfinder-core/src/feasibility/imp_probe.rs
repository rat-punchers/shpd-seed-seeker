//! Probe selected floors for bonus prizes and artifact-dependent Imp rewards.
//! Keep ordinary drops, quest rewards and vault alternatives eligible.

use crate::feasibility::{artifact_probe, deck_reachability::imp_reward_viable};
use crate::flat_engine::Tier1Pool;
use crate::run::RunState;

use super::{Quest, SeedPreflight, SeedPreview};

impl SeedPreflight<'_> {
    pub(crate) fn refine_rooms(&mut self, run: &RunState, pool: &mut Tier1Pool) -> bool {
        if self.selected_trinket != Some(None) {
            return true;
        }
        if self.plan.preflight_config.check_prize_rooms {
            use crate::feasibility::prize_rooms::{needs_bonus, required_rooms};
            let mut rooms = 0;
            for (index, slot) in self.plan.slots.iter().enumerate() {
                if !self.plan.waivable(index) && slot.iter().all(|p| needs_bonus(&p.requirement)) {
                    for member in slot {
                        if member.open_deadline.is_some()
                            && let Some(mask) = required_rooms(&member.requirement)
                        {
                            rooms |= mask.0;
                        }
                    }
                }
            }
            if rooms != 0 {
                artifact_probe::refine_prizes(&mut self.preview, run, pool, rooms);
                if !self.check_all_slots(
                    0,
                    &run.generator,
                    &[],
                    crate::quests::QuestSummary::default(),
                    None,
                ) {
                    return false;
                }
            }
        }
        if self.preview.imp.is_none() {
            return true;
        }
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
            // Even ruling out every direct artifact request cannot eliminate
            // ordinary Imp rolls. Try this bound only to decide whether to probe.
            let saved = self.preview.budgets;
            for budget in &mut self.preview.budgets {
                budget.direct_artifact_max = 0;
            }
            let probe = !possible(&self.preview);
            self.preview.budgets = saved;
            if probe {
                return artifact_probe::refine(&mut self.preview, run, pool, possible);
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
    use crate::flat_engine::floor::generate_regular_floor_gated;
    use crate::floor_filters::{RoomSet, RoomType};
    use crate::level_prelude::LimitedDrops;
    use crate::model::ItemSource;
    use crate::quests::QuestState;
    use crate::rng::{DepthSeedStream, RandomStack};
    use crate::run::GeneratorCategory;
    use crate::shop::ShopRunState;

    #[test]
    #[allow(clippy::too_many_lines)]
    fn isolated_rooms_bound_real_draws_and_bonus_prizes() {
        let rooms = RoomSet::from_types([
            RoomType::SpecialPool,
            RoomType::SpecialSentry,
            RoomType::SpecialTraps,
            RoomType::SecretMaze,
            RoomType::SpecialSacrifice,
            RoomType::SpecialCrypt,
        ]);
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
            if let Ok(Some(mut pf)) = SeedPreflight::init(&plan, &run, Some(None), false)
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
                &mut pool,
                |_| true
            ));

            artifact_probe::refine_prizes(&mut preview, &run, &mut pool, rooms.0);

            let mut limited = LimitedDrops::default();
            let mut quests = QuestState::new();
            let mut shop = ShopRunState::default();
            let mut seeds = DepthSeedStream::new(seed);
            let mut rng = RandomStack::with_base_seed(0);
            rng.skip_cosmetics = true;
            let category = GeneratorCategory::Artifact;
            for depth in (1..preview.imp.unwrap().depth).filter(|d| d % 5 != 0) {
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
                    crate::flat_engine::floor::FloorGoal::Complete,
                    &mut pool,
                    &mut rng,
                )
                .unwrap()
                .unwrap();
                rng.pop();
                if preview.budgets[i].no_bonus_prize {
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
                // A single floor can cross at most one 35-card boundary.
                // Only the second overall deck adds an Artifact at refill.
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
