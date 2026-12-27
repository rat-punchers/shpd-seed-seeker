//! Differential parity tests for pooled `generate_batch_gated` (canonical and
//! challenge-configured, open gate and selective `QueryPlan` with eager and
//! deferred Imp Vault) against the Tier-2 reference generator.

use crate::catalog::{ItemId, ItemKind};
use crate::challenges::Challenges;
use crate::feasibility::QueryPlan;
use crate::main_world::{CanonicalMainWorldGenerator, generate_main_world_reference};
use crate::model::{ItemSource, WorldItem};
use crate::query::{
    ArcaneResinFilter, EffectRequirement, Requirement, SearchQuery, TierRequirement,
    UpgradeRequirement,
};
use crate::quests::QuestSummary;
use crate::search::{FloorGate, WorldGenerator};
use crate::seed::DungeonSeed;

struct OpenGate;

impl FloorGate for OpenGate {
    fn continue_after_floor(&self, _: u8, _: &[WorldItem], _: &QuestSummary) -> bool {
        true
    }
}

fn wildcard(
    kind: ItemKind,
    upgrade: UpgradeRequirement,
    source: Option<ItemSource>,
) -> Requirement {
    Requirement {
        kind,
        weapon_category: None,
        item: None,
        tier: TierRequirement::Any,
        upgrade,
        effect: EffectRequirement::Any,
        require_uncursed: false,
        select_trinket: false,
        trinket_transmutations: 0,
        artifact_transmutations: 0,
        blanket: false,
        allow_extra_copies: false,
        exclude_resin: false,
        source,
        identity_group: None,
        max_depth: None,
        alternative_group: None,
        level_sum: None,
    }
}

fn make_query(challenges: Challenges, requirements: Vec<Requirement>) -> SearchQuery {
    SearchQuery {
        floor_requirements: Vec::new(),
        auto_apply_trinket: false,
        arcane_resin_filter: ArcaneResinFilter::default(),
        arcane_resin_auto: false,
        arcane_resin: 0,
        requirements,
        max_depth: 24,
        challenges,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    }
}

#[test]
fn pooled_gated_batch_matches_reference_across_challenges_and_vault_modes() {
    let seeds: Vec<DungeonSeed> = (0_u64..64).map(|v| DungeonSeed::new(v).unwrap()).collect();

    for challenges in [Challenges::NONE, Challenges::LEVEL_GENERATION] {
        let refs: Vec<_> = seeds
            .iter()
            .map(|&s| generate_main_world_reference(s, 24, challenges, None).unwrap())
            .collect();

        // 1. Open gate: every seed must return bit-exact `Some(world)`.
        let open = if challenges == Challenges::NONE {
            CanonicalMainWorldGenerator.generate_batch_gated(&seeds, 24, &OpenGate)
        } else {
            CanonicalMainWorldGenerator::with_challenges(challenges)
                .generate_batch_gated(&seeds, 24, &OpenGate)
        };
        for ((&seed, got), expected) in seeds.iter().zip(&open).zip(&refs) {
            assert_eq!(
                got.as_ref(),
                Some(expected),
                "open gate {seed} {challenges:?}"
            );
        }

        // 2. Selective queries exercising skip-vault, deferred-vault, and
        //    vault-treasure filtering with pooled world buffer reuse.
        let queries = [
            make_query(
                challenges,
                vec![wildcard(
                    ItemKind::Ring,
                    UpgradeRequirement::AtLeast(3),
                    Some(ItemSource::ImpReward),
                )],
            ),
            make_query(
                challenges,
                vec![
                    wildcard(ItemKind::Weapon, UpgradeRequirement::Any, None),
                    wildcard(
                        ItemKind::Ring,
                        UpgradeRequirement::AtLeast(3),
                        Some(ItemSource::ImpReward),
                    ),
                ],
            ),
            make_query(
                challenges,
                vec![Requirement {
                    item: Some(ItemId::PlateArmor),
                    ..wildcard(
                        ItemKind::Armor,
                        UpgradeRequirement::Any,
                        Some(ItemSource::VaultTreasure),
                    )
                }],
            ),
        ];

        for (qi, query) in queries.iter().enumerate() {
            let plan = QueryPlan::analyze(query);
            let depth = plan.generation_depth();
            if qi == 0 {
                assert!(!plan.wants_vault_treasure());
            } else if qi == 1 {
                assert!(plan.deferred_vault_plan(depth).is_some());
            } else {
                assert!(plan.wants_vault_treasure());
            }
            let gated = if challenges == Challenges::NONE {
                CanonicalMainWorldGenerator.generate_batch_gated(&seeds, depth, &plan)
            } else {
                CanonicalMainWorldGenerator::with_challenges(challenges)
                    .generate_batch_gated(&seeds, depth, &plan)
            };
            let mut matched = 0_usize;
            for ((&seed, got), full) in seeds.iter().zip(&gated).zip(&refs) {
                let want = query.matches(full);
                let actual = got.as_ref().is_some_and(|w| query.matches(w));
                assert_eq!(actual, want, "gated parity {seed} {challenges:?}");
                if let Some(world) = got {
                    if depth == 24 && plan.wants_vault_treasure() {
                        assert_eq!(world, full, "accepted world drift {seed} {challenges:?}");
                    }
                }
                matched += usize::from(want);
            }
            assert!(
                matched > 0 && matched < seeds.len(),
                "non-trivial selectivity for query {qi} {challenges:?}: {matched}/{}",
                seeds.len()
            );
        }
    }
}
