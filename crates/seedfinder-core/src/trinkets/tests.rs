use super::*;
use crate::catalog::{ItemKind, item};
use crate::challenges::Challenges;
use crate::generator::random_category;
use crate::main_world::CanonicalMainWorldGenerator;
use crate::query::{SearchQuery, scout_matches};
use crate::run::RunState;
use crate::search::WorldGenerator;

#[test]
fn selected_generation_preserves_prebrew_floors_and_matches_gated_search() {
    use crate::main_world::generate_main_world_with_trinket;
    let seed = DungeonSeed::MIN;
    let unselected = CanonicalMainWorldGenerator.generate(seed, 24);
    let selected =
        generate_main_world_with_trinket(seed, 24, Challenges::NONE, Some(ItemId::MimicTooth))
            .unwrap();
    // Seed zero's first lab is floor 4, so effects begin on floor 6.
    assert_eq!(
        unselected
            .items
            .iter()
            .filter(|i| i.depth <= 4)
            .collect::<Vec<_>>(),
        selected
            .items
            .iter()
            .filter(|i| i.depth <= 4)
            .collect::<Vec<_>>()
    );
    assert_ne!(unselected.items, selected.items);
    let query = crate::json_query::decode(r#"{"requirements":[{"item":"mimic_tooth","select_trinket":true},{"kind":"weapon","max_depth":24}]}"#).unwrap();
    let plan = crate::feasibility::QueryPlan::analyze(&query);
    let batch = CanonicalMainWorldGenerator.generate_batch_gated(&[seed; 5], 24, &plan);
    assert!(batch.iter().all(Option::is_some));
    for world in batch.into_iter().flatten() {
        // Search may skip vault treasure when no requirement can use it.
        assert_eq!(world, selected);
    }
}

#[test]
fn complete_order_matches_beta4_jar_and_does_not_touch_generator() {
    // TrinketOracle AAA-AAA-AAA, pinned official BETA-4 JAR.
    let expected = [
        277, 280, 273, 278, 286, 279, 282, 275, 284, 274, 285, 288, 281, 276, 272, 287, 283,
    ];
    assert_eq!(
        trinket_order(DungeonSeed::MIN).map(|id| item(id).sprite_index),
        expected
    );
    let run = RunState::new(0);
    let before = run.generator.clone();
    assert_eq!(
        order_from_generator(&run.generator),
        trinket_order(DungeonSeed::MIN)
    );
    assert_eq!(run.generator, before);
}

#[test]
fn offers_follow_catalyst_placement_in_scalar_and_gated_worlds() {
    let mut sources = std::collections::HashSet::new();
    for value in 0..100 {
        let seed = DungeonSeed::new(value).unwrap();
        let world = CanonicalMainWorldGenerator.generate(seed, 3);
        let offers: Vec<_> = world
            .items
            .iter()
            .filter(|i| item(i.item).kind == ItemKind::Trinket)
            .collect();
        assert_eq!(offers.len(), 4, "seed {value}");
        let location = offers[0];
        sources.insert(location.source);
        for offer in &offers {
            assert!((1..=3).contains(&offer.depth));
            assert_eq!(
                (offer.depth, offer.source, offer.accessibility, offer.secret),
                (
                    location.depth,
                    location.source,
                    location.accessibility,
                    location.secret
                )
            );
            assert!(trinket_order(seed)[..4].contains(&offer.item));
        }
        // Each first offer matches, each tail entry does not, and a floor
        // limit before the actual catalyst must not claim an offer.
        for (index, id) in trinket_order(seed).iter().enumerate() {
            let query = crate::json_query::decode(&format!(
                r#"{{"requirements":[{{"item":"{}"}}],"max_depth":3}}"#,
                item(*id).stable_id
            ))
            .unwrap();
            assert_eq!(
                scout_matches(&world, &query).matched_requirements,
                usize::from(index < 4)
            );
            if index == 0 {
                let plan = crate::feasibility::QueryPlan::analyze(&query);
                let generated = CanonicalMainWorldGenerator.generate_batch_gated(
                    &[seed],
                    plan.generation_depth(),
                    &plan,
                );
                assert_eq!(generated[0].as_ref(), Some(&world));
                if location.depth > 1 {
                    let early = SearchQuery {
                        max_depth: location.depth - 1,
                        ..query
                    };
                    assert_eq!(scout_matches(&world, &early).matched_requirements, 0);
                }
            }
        }
    }
    assert!(sources.contains(&crate::model::ItemSource::LockedChest));
    assert!(sources.contains(&crate::model::ItemSource::Heap));
}

#[test]
fn trinket_or_groups_and_shared_codecs_keep_offer_semantics() {
    assert!(crate::json_query::decode(r#"{"requirements":[{"kind":"trinket"}]}"#).is_err());
    let query = crate::json_query::decode(r#"{"requirements":[{"any_of":[{"item":"rat_skull"},{"item":"mimic_tooth"}]}],"max_depth":3}"#).unwrap();
    let world = CanonicalMainWorldGenerator.generate(DungeonSeed::MIN, 3);
    assert_eq!(scout_matches(&world, &query).matched_requirements, 1);
    assert_eq!(
        crate::deep_link::decode(&crate::deep_link::encode(&query).unwrap()).unwrap(),
        query
    );
    assert_eq!(
        crate::json_query::decode(&crate::json_query::encode(&query).to_string()).unwrap(),
        query
    );
    assert_eq!(query.challenges, Challenges::NONE);
    assert!(
        crate::json_query::decode(r#"{"requirements":[{"item":"rat_skull","upgrade":1}]}"#)
            .is_err()
    );
}

#[test]
fn initial_offers_are_the_complete_orders_prefix() {
    for index in 0..512_u64 {
        let seed = DungeonSeed::new(
            (index * 3_355_211_884_971 + 812_345_678_901) % crate::seed::TOTAL_SEEDS,
        )
        .unwrap();
        assert_eq!(
            initial_offers(seed),
            trinket_order(seed)[..INITIAL_OFFER_COUNT]
        );
    }
    assert_eq!(
        initial_offers(DungeonSeed::MIN),
        trinket_order(DungeonSeed::MIN)[..INITIAL_OFFER_COUNT]
    );
}

#[test]
fn private_prefix_preserves_noninitial_decks_and_reset_boundaries() {
    let seeds = [i64::MIN, -1, 0, i64::MAX]
        .into_iter()
        .chain((1..=64_i64).map(|seed| seed.wrapping_mul(3_355_211_884_971)));
    for seed in seeds {
        let mut generator = RunState::new(seed).generator;
        let mut random = RandomStack::with_base_seed(seed.wrapping_add(19));
        for category in [
            GeneratorCategory::Potion,
            GeneratorCategory::Wand,
            GeneratorCategory::Ring,
        ] {
            random_category(&mut random, &mut generator, category, 1).unwrap();
        }
        for dropped in 0..=34 {
            if [0, 1, 3, 13, 14, 15, 16, 17, 18, 33, 34].contains(&dropped) {
                let before = generator.clone();
                assert_eq!(
                    initial_offers_from_generator(&generator),
                    order_from_generator(&generator)[..INITIAL_OFFER_COUNT],
                    "seed {seed}, dropped {dropped}"
                );
                assert_eq!(generator, before);
            }
            if dropped < 34 {
                random_category(&mut random, &mut generator, GeneratorCategory::Trinket, 1)
                    .unwrap();
            }
        }
    }
}
