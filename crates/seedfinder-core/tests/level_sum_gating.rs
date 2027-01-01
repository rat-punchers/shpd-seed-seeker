//! Regression and gated-vs-ungated parity tests for combined-level (`level_sum`)
//! ring requirements in `QueryPlan` gating, preflight, and impossibility checks.

use std::collections::BTreeSet;
use std::num::NonZeroUsize;

use shpd_seedfinder_core::catalog::ItemId;
use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_core::json_query::decode;
use shpd_seedfinder_core::main_world::{
    CanonicalMainWorldGenerator, generate_main_world_with_trinket,
};
use shpd_seedfinder_core::model::{Accessibility, ItemSource, WorldItem};
use shpd_seedfinder_core::quests::QuestSummary;
use shpd_seedfinder_core::search::{FloorGate, SearchOptions, SearchProgress, search_parallel};
use shpd_seedfinder_core::seed::DungeonSeed;

fn ring(id: ItemId, upgrade: u8, depth: u8, source: ItemSource) -> WorldItem {
    WorldItem {
        item: id,
        upgrade,
        effect: None,
        cursed: false,
        depth,
        source,
        accessibility: Accessibility::Independent,
        secret: false,
    }
}

fn flat_preflight_survivors(
    plan: &QueryPlan,
    start: u64,
    count: u32,
    challenges: u32,
) -> BTreeSet<u64> {
    let compiled = plan.compile_flat_preflight();
    let header = FlatSeedBatchHeader {
        start_seed: U64LoHi::from_u64(start),
        count,
        max_depth: u32::from(plan.generation_depth()),
        challenges,
        flags: u32::from(plan.wants_vault_treasure()),
        ..FlatSeedBatchHeader::default()
    };
    let mut offsets = Vec::new();
    header.eval_preflight_cpu(&compiled, &mut offsets);
    offsets.into_iter().map(|i| start + u64::from(i)).collect()
}

/// Real seeds and queries from fuzzing where `QueryPlan` wrongly rejected valid
/// matches because one optional `level_sum` row closed or missed a quest while
/// another row of the same ring satisfied the combined total.
#[test]
fn combined_level_same_ring_regressions_are_not_missed() {
    let cases: &[(u64, &str)] = &[
        (
            1_251_984_258_639,
            r#"{"max_depth":20,"requirements":[
                {"item":"ring_accuracy","kind":"ring","level_sum":{"at_least":2,"group":1},"source":"imp_reward","upgrade":{"at_least":2}},
                {"item":"ring_accuracy","kind":"ring","level_sum":{"at_least":2,"group":1},"upgrade":{"at_least":1}}
            ]}"#,
        ),
        (
            1_025_552_492_765,
            r#"{"challenges":["on_diet","pharmacophobia","swarm_intelligence","hostile_champions","badder_bosses"],
                "floor_requirements":[{"depth":8,"feeling":"none"}],
                "max_depth":18,
                "requirements":[
                    {"item":"ring_haste","kind":"ring","level_sum":{"at_least":3,"group":1},"upgrade":{"at_least":1}},
                    {"item":"ring_haste","kind":"ring","level_sum":{"at_least":3,"group":1},"upgrade":4},
                    {"item":"cracked_spyglass","kind":"trinket","select_trinket":true}
                ]}"#,
        ),
        (
            4_433_181_750_652,
            r#"{"challenges":["on_diet","barren_land","into_darkness","forbidden_runes","badder_bosses"],
                "max_depth":20,"wandmaker_quest":"rotberry",
                "requirements":[
                    {"item":"ring_sharpshooting","kind":"ring","level_sum":{"at_least":1,"group":1},"source":"crystal_chest","uncursed":true,"upgrade":{"at_least":0}},
                    {"item":"ring_sharpshooting","kind":"ring","level_sum":{"at_least":1,"group":1},"max_depth":19,"source":"vault_treasure","upgrade":1}
                ]}"#,
        ),
        (
            883_495_534_971,
            r#"{"challenges":["on_diet","faith_is_my_armor","pharmacophobia","into_darkness","forbidden_runes","hostile_champions","badder_bosses"],
                "max_depth":14,
                "requirements":[
                    {"item":"ring_furor","kind":"ring","level_sum":{"at_least":1,"group":1},"max_depth":11,"source":"shop","uncursed":true,"upgrade":{"at_least":0}},
                    {"item":"ring_furor","kind":"ring","level_sum":{"at_least":1,"group":1}},
                    {"item":"wondrous_resin","kind":"trinket"}
                ]}"#,
        ),
        (
            2_599_956_957_090,
            r#"{"challenges":["faith_is_my_armor","barren_land","forbidden_runes"],
                "wandmaker_quest":"rotberry",
                "requirements":[
                    {"item":"ring_sharpshooting","kind":"ring","level_sum":{"at_least":1,"group":1},"source":"vault_treasure","upgrade":2},
                    {"item":"ring_sharpshooting","kind":"ring","level_sum":{"at_least":1,"group":1},"max_depth":13,"source":"crystal_chest","upgrade":{"at_least":0}},
                    {"kind":"wand","source":"vault_treasure","upgrade":{"at_least":0}},
                    {"identity_group":3,"item":"bolas","kind":"weapon","source":"heap","upgrade":{"at_least":0}},
                    {"identity_group":3,"kind":"weapon"}
                ]}"#,
        ),
    ];

    for &(raw_seed, doc) in cases {
        let query = decode(doc).unwrap();
        query.validate().unwrap();
        let plan = QueryPlan::analyze(&query);
        assert!(!plan.is_unsatisfiable(), "seed={raw_seed} doc={doc}");

        let seed = DungeonSeed::new(raw_seed).unwrap();
        let full = generate_main_world_with_trinket(
            seed,
            query.max_depth,
            query.challenges,
            plan.selected_trinket(seed),
        )
        .unwrap();
        assert!(query.matches(&full), "oracle should match seed={raw_seed}");
        assert!(
            flat_preflight_survivors(&plan, raw_seed, 1, u32::from(query.challenges.bits()))
                .contains(&raw_seed),
            "flat preflight missed valid seed {raw_seed}"
        );

        let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
        let outcome = search_parallel(
            &generator,
            &query,
            SearchOptions {
                start_seed: raw_seed,
                end_seed_exclusive: raw_seed + 1,
                workers: NonZeroUsize::MIN,
                chunk_size: NonZeroUsize::MIN,
                max_results: NonZeroUsize::MIN,
            },
            &SearchProgress::default(),
        )
        .unwrap();
        assert_eq!(outcome.worlds.len(), 1, "missed seed {raw_seed} for {doc}");
        assert_eq!(outcome.worlds[0].seed, seed);
    }
}

#[test]
fn combined_level_static_impossibility_handles_optional_members_and_group_caps() {
    let satisfiable = [
        // One dead member (+4 before floor 17), but the second satisfies at_least=2.
        r#"{"max_depth":10,"requirements":[{"item":"ring_might","upgrade":4,"level_sum":{"group":1,"at_least":2}},{"item":"ring_might","upgrade":1,"level_sum":{"group":1,"at_least":2}}]}"#,
        // Two imp-only members share one Imp ring; Hall's condition must not demand two Imps.
        r#"{"max_depth":20,"requirements":[{"item":"ring_might","source":"imp_reward","level_sum":{"group":1,"at_least":3}},{"item":"ring_accuracy","source":"imp_reward","level_sum":{"group":1,"at_least":3}}]}"#,
        // Optional imp_reward member must not collide with a mandatory Imp-only weapon.
        r#"{"max_depth":20,"requirements":[{"item":"ring_might","source":"imp_reward","level_sum":{"group":1,"at_least":2}},{"item":"ring_might","level_sum":{"group":1,"at_least":2}},{"item":"greatsword","upgrade":4}]}"#,
    ];
    for doc in satisfiable {
        let query = decode(doc).unwrap();
        query.validate().unwrap();
        assert!(!QueryPlan::analyze(&query).is_unsatisfiable(), "{doc}");
        assert_eq!(QueryPlan::check_impossibility(&query), None, "{doc}");
    }

    let impossible = [
        // No reachable member before floor 17.
        r#"{"max_depth":10,"requirements":[{"item":"ring_might","upgrade":4,"level_sum":{"group":1,"at_least":1}}]}"#,
        // Reachable member is exact +1 (2 levels) while the +4 member is dead (< 4).
        r#"{"max_depth":10,"requirements":[{"item":"ring_might","upgrade":4,"level_sum":{"group":1,"at_least":4}},{"item":"ring_might","upgrade":1,"level_sum":{"group":1,"at_least":4}}]}"#,
    ];
    for doc in impossible {
        let query = decode(doc).unwrap();
        query.validate().unwrap();
        assert!(QueryPlan::analyze(&query).is_unsatisfiable(), "{doc}");
        assert!(QueryPlan::check_impossibility(&query).is_some(), "{doc}");
    }
}

#[test]
fn combined_level_floor_gate_prunes_closed_groups_without_false_rejections() {
    let closed_early = decode(
        r#"{"max_depth":24,"requirements":[
            {"item":"ring_might","max_depth":4,"level_sum":{"group":1,"at_least":3}},
            {"item":"ring_might","max_depth":4,"level_sum":{"group":1,"at_least":3}},
            {"item":"greatsword","upgrade":3}
        ]}"#,
    )
    .unwrap();
    let plan = QueryPlan::analyze(&closed_early);
    let quests = QuestSummary::default();
    assert!(plan.viable_after_floor(3, &[], &quests));
    assert!(!plan.viable_after_floor(4, &[], &quests));
    assert!(!plan.viable_after_floor(
        4,
        &[ring(ItemId::RingMight, 0, 2, ItemSource::Heap)],
        &quests
    ));
    assert!(plan.viable_after_floor(
        4,
        &[ring(ItemId::RingMight, 2, 2, ItemSource::Heap)],
        &quests
    ));

    let staggered = decode(
        r#"{"max_depth":14,"requirements":[
            {"item":"ring_furor","max_depth":6,"source":"shop","level_sum":{"group":1,"at_least":2}},
            {"item":"ring_furor","level_sum":{"group":1,"at_least":2}}
        ]}"#,
    )
    .unwrap();
    let staggered_plan = QueryPlan::analyze(&staggered);
    assert!(staggered_plan.viable_after_floor(6, &[], &quests));
    assert!(staggered_plan.viable_after_floor(13, &[], &quests));
    assert!(!staggered_plan.viable_after_floor(14, &[], &quests));
}

#[test]
fn gated_search_matches_ungated_oracle_across_level_sum_queries() {
    // 64 seeds × 12 queries = 768 evaluations, reusing generated worlds.
    const START: u64 = 1_251_984_258_620;
    const COUNT: u16 = 64;

    let worlds: Vec<_> = (START..START + u64::from(COUNT))
        .map(|raw| {
            generate_main_world_with_trinket(
                DungeonSeed::new(raw).unwrap(),
                20,
                Challenges::NONE,
                None,
            )
            .unwrap()
        })
        .collect();

    let queries: &[&str] = &[
        r#"{"max_depth":20,"requirements":[{"item":"ring_accuracy","level_sum":{"group":1,"at_least":2},"source":"imp_reward","upgrade":{"at_least":2}},{"item":"ring_accuracy","level_sum":{"group":1,"at_least":2},"upgrade":{"at_least":1}}]}"#,
        r#"{"max_depth":20,"requirements":[{"item":"ring_might","level_sum":{"group":1,"at_least":1},"max_depth":6,"source":"shop"},{"item":"ring_might","level_sum":{"group":1,"at_least":1}}]}"#,
        r#"{"max_depth":20,"requirements":[{"item":"ring_haste","level_sum":{"group":1,"at_least":2},"max_depth":10},{"item":"ring_haste","level_sum":{"group":1,"at_least":2},"upgrade":4}]}"#,
        r#"{"max_depth":20,"requirements":[{"item":"ring_furor","level_sum":{"group":1,"at_least":1},"source":"vault_treasure"},{"item":"ring_furor","level_sum":{"group":1,"at_least":1},"max_depth":12}]}"#,
        r#"{"max_depth":20,"requirements":[{"kind":"ring","level_sum":{"group":1,"at_least":3},"max_depth":8},{"kind":"ring","level_sum":{"group":1,"at_least":3},"source":"imp_reward"},{"kind":"weapon","upgrade":{"at_least":3},"source":"imp_reward"}]}"#,
        r#"{"max_depth":20,"requirements":[{"kind":"ring","identity_group":1,"level_sum":{"group":1,"at_least":3},"max_depth":10},{"kind":"ring","identity_group":1,"level_sum":{"group":1,"at_least":3}}]}"#,
        r#"{"max_depth":20,"requirements":[{"item":"ring_energy","level_sum":{"group":1,"at_least":2},"source":"crystal_chest"},{"item":"ring_energy","level_sum":{"group":1,"at_least":2},"source":"heap","max_depth":14}]}"#,
        r#"{"max_depth":20,"requirements":[{"kind":"ring","level_sum":{"group":1,"at_least":4},"max_depth":12},{"kind":"ring","level_sum":{"group":1,"at_least":4},"max_depth":12},{"kind":"ring","level_sum":{"group":1,"at_least":4}}]}"#,
        r#"{"max_depth":20,"requirements":[{"item":"ring_wealth","level_sum":{"group":1,"at_least":2},"source":"vault_treasure"},{"item":"ring_accuracy","level_sum":{"group":1,"at_least":2}}]}"#,
        r#"{"max_depth":20,"requirements":[{"kind":"ring","level_sum":{"group":1,"at_least":1},"max_depth":4},{"kind":"ring","level_sum":{"group":1,"at_least":1},"max_depth":19,"source":"imp_reward"},{"kind":"ring","level_sum":{"group":2,"at_least":2},"max_depth":6},{"kind":"ring","level_sum":{"group":2,"at_least":2}}]}"#,
        r#"{"max_depth":20,"requirements":[{"kind":"ring","level_sum":{"group":1,"at_least":2},"max_depth":9},{"kind":"ring","level_sum":{"group":1,"at_least":2}},{"kind":"ring","upgrade":{"at_least":1},"blanket":true}]}"#,
        r#"{"max_depth":10,"requirements":[{"item":"ring_might","upgrade":4,"level_sum":{"group":1,"at_least":1}},{"kind":"ring","level_sum":{"group":1,"at_least":1}}]}"#,
    ];

    let generator = CanonicalMainWorldGenerator;
    let mut total_matches = 0_usize;
    for &doc in queries {
        let query = decode(doc).unwrap();
        query.validate().unwrap();
        let plan = QueryPlan::analyze(&query);
        let expected: BTreeSet<u64> = worlds
            .iter()
            .filter(|w| query.matches(w))
            .map(|w| w.seed.value())
            .collect();
        let survivors = flat_preflight_survivors(&plan, START, u32::from(COUNT), 0);
        for &seed in &expected {
            assert!(
                survivors.contains(&seed),
                "flat preflight missed {seed} for {doc}"
            );
        }
        let outcome = search_parallel(
            &generator,
            &query,
            SearchOptions {
                start_seed: START,
                end_seed_exclusive: START + u64::from(COUNT),
                workers: NonZeroUsize::new(2).unwrap(),
                chunk_size: NonZeroUsize::new(8).unwrap(),
                max_results: NonZeroUsize::new(usize::from(COUNT)).unwrap(),
            },
            &SearchProgress::default(),
        )
        .unwrap();
        let actual: BTreeSet<u64> = outcome.worlds.iter().map(|w| w.seed.value()).collect();
        assert_eq!(actual, expected, "gated vs ungated mismatch for {doc}");
        total_matches += expected.len();
    }
    assert!(total_matches > 0, "parity queries should exercise matches");
}
