use super::*;
use crate::catalog::{Effect, WeaponEffect, item};
use crate::challenges::Challenges;
use crate::feasibility::QueryPlan;
use crate::feasibility::seed_preview::PreflightConfig;
use crate::main_world::{CanonicalMainWorldGenerator, generate_main_world_with_trinket};
use crate::run::RunState;
use crate::search::{FloorGate, WorldGenerator};
use crate::seed::DungeonSeed;

#[test]
fn grassy_grave_tomb_can_hold_a_regular_weapon() {
    // AAA-AAA-AAB, floor 18 in the pinned main-floor fixture.
    let query = crate::json_query::decode(
        r#"{"max_depth":18,"auto_apply_trinket":false,"requirements":[
            {"item":"kunai","effect":["Shocking"],"source":"tomb"}]}"#,
    )
    .unwrap();
    let plan = QueryPlan::analyze(&query);
    assert!(!plan.is_unsatisfiable());
    let world = CanonicalMainWorldGenerator
        .generate_batch_gated(&[DungeonSeed::new(1).unwrap()], 18, &plan)
        .pop()
        .flatten()
        .expect("known tomb weapon was pruned");
    assert!(query.matches(&world));
}

#[test]
fn every_observed_prize_is_possible_at_its_actual_depth() {
    let config = PreflightConfig {
        preview_depth: 24,
        check_prize_rooms: true,
        ..PreflightConfig::default()
    };
    let mut sources = std::collections::HashSet::new();
    let mut bonuses = 0;
    for id in 0..48_u64 {
        let seed =
            DungeonSeed::new((id * 3_355_211_884_971 + 812_345_678_901) % crate::seed::TOTAL_SEEDS)
                .unwrap();
        let challenges = if id % 2 == 0 {
            Challenges::NONE
        } else {
            Challenges::LEVEL_GENERATION
        };
        let run = RunState::with_challenges(i64::try_from(seed.value()).unwrap(), challenges);
        let selected = (id % 3 == 0).then_some(crate::catalog::ItemId::MimicTooth);
        let preview =
            SeedPreview::compute(config, &[None; 25], None, &run, Some(selected)).unwrap();
        let world = generate_main_world_with_trinket(seed, 24, challenges, selected).unwrap();
        for drop in world.items {
            if crate::feasibility::quest_for_source(drop.source).is_some() {
                continue;
            }
            let req = Requirement {
                item: Some(drop.item),
                upgrade: UpgradeRequirement::Exact(drop.upgrade),
                require_uncursed: !drop.cursed,
                effect: drop
                    .effect
                    .map_or(EffectRequirement::Any, EffectRequirement::exactly),
                source: Some(drop.source),
                ..Requirement::any(item(drop.item).kind)
            };
            if required_rooms(&req).is_none() {
                continue;
            }
            sources.insert(drop.source);
            bonuses += usize::from(needs_bonus(&req));
            assert!(
                reachable(&preview, &req, drop.depth - 1, drop.depth),
                "{seed}: {drop:?}"
            );
        }
    }
    assert!(sources.len() >= 5);
    assert!(bonuses > 0);
}

#[test]
fn bonus_chests_and_cursed_prizes_have_different_sources() {
    let mut req = Requirement {
        upgrade: UpgradeRequirement::AtLeast(3),
        ..Requirement::any(ItemKind::Weapon)
    };
    let all = required_rooms(&req).unwrap();
    assert!(all.contains(RoomType::SpecialTraps));
    assert!(all.contains(RoomType::SecretMaze));
    assert!(all.contains(RoomType::SpecialSacrifice));
    req.weapon_category = Some(WeaponCategory::Thrown);
    assert_eq!(
        required_rooms(&req),
        Some(RoomSet::from_types([
            RoomType::SpecialPool,
            RoomType::SpecialSentry
        ]))
    );
    req.weapon_category = None;
    req.effect = EffectRequirement::exactly(Effect::Weapon(WeaponEffect::Annoying));
    assert_eq!(
        required_rooms(&req),
        Some(RoomSet::from_types([RoomType::SpecialSacrifice]))
    );
}

#[test]
fn missing_and_exhausted_sources_prune_without_losing_alternatives() {
    let seeds = (0..32)
        .map(|n| DungeonSeed::new(n).unwrap())
        .collect::<Vec<_>>();
    let generator = CanonicalMainWorldGenerator;
    let full = generator.generate_batch(&seeds, 9);
    let mut absent = 0;
    let mut exhausted = 0;
    let mut matches = 0;
    for sources in [
        &[ItemSource::Statue][..],
        &[ItemSource::ArmoredStatue, ItemSource::SacrificialFire][..],
    ] {
        let mut query = crate::json_query::decode(
            r#"{"max_depth":9,"requirements":[{"kind":"weapon"}],"auto_apply_trinket":false}"#,
        )
        .unwrap();
        query.requirements = sources
            .iter()
            .map(|&source| Requirement {
                source: Some(source),
                alternative_group: (sources.len() > 1).then_some(1),
                ..Requirement::any(ItemKind::Weapon)
            })
            .collect();
        query.validate().unwrap();
        let plan = QueryPlan::analyze(&query);
        assert!(plan.preflight_config.check_prize_rooms);
        let gated = generator.generate_batch_gated(&seeds, 9, &plan);
        for (world, actual) in full.iter().zip(&gated) {
            let run = RunState::new(i64::try_from(world.seed.value()).unwrap());
            let viable = plan.continue_after_run_init(&run);
            absent += usize::from(!viable);
            exhausted += usize::from(viable && actual.is_none());
            if query.matches(world) {
                matches += 1;
                assert!(viable);
                assert_eq!(actual.as_ref(), Some(world));
            }
        }
    }
    assert!(absent > 0 && exhausted > 0 && matches > 0);
}
