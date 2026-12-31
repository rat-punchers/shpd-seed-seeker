//! Query input limits and bounded planner regressions.
use serde_json::json;
use shpd_seedfinder_core::{
    auto_trinkets::AutoTrinketPolicy,
    catalog::{ALL_WEAPON_EFFECTS, Effect, ItemKind},
    feasibility::QueryPlan,
    floor_filters::RoomType,
    json_query::{decode, decode_unvalidated},
    main_world::CanonicalMainWorldGenerator,
    probability::estimate_match_probability,
    query::{
        EffectRequirement, EffectSet, MAX_QUERY_JSON_BYTES, MAX_REQUIREMENTS, QueryError,
        Requirement, SearchQuery,
    },
    search::{FloorGate, WorldGenerator},
    seed::DungeonSeed,
    trinkets::trinket_order,
};
use std::time::{Duration, Instant};

fn query(requirements: Vec<Requirement>) -> SearchQuery {
    let mut query = decode_unvalidated(r#"{"requirements":[]}"#).unwrap();
    query.requirements = requirements;
    query.validate().unwrap();
    query
}

#[test]
fn duplicate_keys_are_rejected_before_value_conversion() {
    for document in [
        r#"{"requirements":[],"requirements":[{"kind":"wand"}]}"#,
        r#"{"requirements":[{"kind":"ring","item":{"a":1},"item":"ring_might"}]}"#,
        r#"{"requirements":[{"kind":"wand","k\u0069nd":"ring"}]}"#,
        r#"{"requirements":[{"any_of":[],"any_of":[{"kind":"wand"}]}]}"#,
        r#"{"requirements":[{"any_of":[{"kind":"wand","kind":"ring"}]}]}"#,
        r#"{"requirements":[{"kind":"weapon","tier":{"exact":3,"exact":4}}]}"#,
        r#"{"requirements":[{"any_of":[{"kind":"wand","upgrade":{"at_least":1,"at_least":2}}]}]}"#,
        r#"{"requirements":[{"kind":"ring","level_sum":{"group":1,"group":2,"at_least":1}}]}"#,
        r#"{"requirements":[{"kind":"ring"}],"arcane_resin_filter":{"uncursed":true,"uncursed":false}}"#,
        r#"{"requirements":[],"floor_requirements":[{"depth":7,"depth":8,"rooms":["garden"]}]}"#,
    ] {
        for parse in [decode, decode_unvalidated] {
            let error = parse(document).unwrap_err();
            assert!(error.contains("duplicate key"), "{document}: {error}");
        }
    }
}

#[test]
fn query_size_and_flattened_requirement_limits_are_inclusive() {
    let base = r#"{"requirements":[{"kind":"wand"}]}"#;
    let mut document = base.to_owned();
    document.extend(std::iter::repeat_n(' ', MAX_QUERY_JSON_BYTES - base.len()));
    assert!(decode(&document).is_ok());
    document.push(' ');
    assert!(
        decode(&document)
            .unwrap_err()
            .contains("maximum supported size")
    );
    assert!(decode_unvalidated(&document).is_err());

    let row = json!({"kind": "wand"});
    let rows = vec![row.clone(); MAX_REQUIREMENTS];
    let mut direct = decode(&json!({"requirements": rows}).to_string()).unwrap();
    direct.requirements.push(direct.requirements[0]);
    assert_eq!(direct.validate(), Err(QueryError::TooManyRequirements));
    let too_many = vec![row.clone(); MAX_REQUIREMENTS + 1];
    for entries in [
        json!(too_many),
        json!([{"any_of":too_many}]),
        json!([row, {"any_of":rows}]),
    ] {
        let error = decode(&json!({"requirements":entries}).to_string()).unwrap_err();
        assert!(error.contains("too many requirements"), "{error}");
    }
    let mut group = decode(&json!({"requirements":[{"any_of":rows}]}).to_string()).unwrap();
    assert_eq!(group.slot_count(), 1);
    group.requirements.push(group.requirements[0]);
    assert_eq!(group.validate(), Err(QueryError::TooManyRequirements));
}

#[test]
fn room_lists_are_bounded_before_stable_deduplication() {
    let mut query = decode(
        r#"{"requirements":[],"floor_requirements":[{"depth":7,
        "rooms":["exit","entrance","exit"],"any_rooms":["garden","garden"]}]}"#,
    )
    .unwrap();
    let floor = &query.floor_requirements[0];
    assert_eq!(floor.rooms, [RoomType::Exit, RoomType::Entrance]);
    assert_eq!(floor.any_rooms, [RoomType::SpecialGarden]);
    for key in ["rooms", "any_rooms"] {
        let rooms = vec!["garden"; RoomType::ALL.len() + 1];
        let document = json!({"requirements":[],"floor_requirements":[{"depth":7,key:rooms}]});
        assert!(
            decode(&document.to_string())
                .unwrap_err()
                .contains("too many entries")
        );
    }
    query.floor_requirements[0].rooms = vec![RoomType::Exit; RoomType::ALL.len() + 1];
    assert_eq!(query.validate(), Err(QueryError::TooManyRooms));
}

#[test]
fn overlapping_weapon_effects_leave_automatic_choice_unset() {
    // Omitting a different effect from every filter gives 2^27 intersections.
    let mut query = query(
        ALL_WEAPON_EFFECTS
            .iter()
            .map(|omitted| {
                let set = EffectSet::from_effects(
                    ALL_WEAPON_EFFECTS
                        .iter()
                        .filter(|effect| *effect != omitted)
                        .copied()
                        .map(Effect::Weapon),
                )
                .unwrap();
                Requirement {
                    effect: EffectRequirement::OneOf(set),
                    ..Requirement::any(ItemKind::Weapon)
                }
            })
            .collect(),
    );
    query.auto_apply_trinket = true;
    // No quest pools can short-circuit this test before the intersection cap.
    query.max_depth = 1;
    let start = Instant::now();
    let plan = QueryPlan::analyze(&query);
    assert!(!plan.is_unsatisfiable());
    let policy = AutoTrinketPolicy::prepare(&query).unwrap();
    assert!(policy.preferred().is_empty());
    assert_eq!(plan.selected_trinket(DungeonSeed::MIN), None);
    assert!(estimate_match_probability(&query).is_nan());
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn four_reward_pools_with_many_distinct_deadlines_exhaust_the_prize_budget() {
    let query = query(
        [
            ItemKind::Weapon,
            ItemKind::Armor,
            ItemKind::Wand,
            ItemKind::Ring,
        ]
        .into_iter()
        .flat_map(|kind| {
            (9..=24).map(move |depth| Requirement {
                max_depth: Some(depth),
                ..Requirement::any(kind)
            })
        })
        .collect(),
    );
    assert_eq!(query.requirements.len(), MAX_REQUIREMENTS);
    let start = Instant::now();
    assert!(estimate_match_probability(&query).is_nan());
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn mixed_trinket_assignments_bound_residual_equipment_queries() {
    for steps in [0, 13] {
        let requirements = trinket_order(DungeonSeed::MIN)
            .into_iter()
            .zip(1..=12)
            .flat_map(|(id, group)| {
                [
                    Requirement {
                        item: Some(id),
                        trinket_transmutations: steps,
                        alternative_group: Some(group),
                        ..Requirement::any(ItemKind::Trinket)
                    },
                    Requirement {
                        alternative_group: Some(group),
                        ..Requirement::any(ItemKind::Ring)
                    },
                ]
            })
            .collect();
        let mut query = query(requirements);
        query.max_depth = 1;
        assert!(estimate_match_probability(&query).is_nan());
    }
}

#[test]
fn blanket_expansion_keeps_matching_worlds_when_the_witness_budget_runs_out() {
    // 24 distinct deadlines times the entire weapon catalog exceed the
    // witness cap even for a single blanket. Only one ordinary item is needed.
    let mut requirements: Vec<_> = (1..=24)
        .map(|depth| Requirement {
            alternative_group: Some(1),
            max_depth: Some(depth),
            ..Requirement::any(ItemKind::Weapon)
        })
        .collect();
    requirements.resize(
        MAX_REQUIREMENTS,
        Requirement {
            blanket: true,
            ..Requirement::any(ItemKind::Weapon)
        },
    );
    let query = query(requirements);
    let start = Instant::now();
    let plan = QueryPlan::analyze(&query);
    assert!(!plan.is_unsatisfiable());
    assert!(start.elapsed() < Duration::from_secs(1));
    for seed in [DungeonSeed::MIN, DungeonSeed::new(1).unwrap()] {
        let world = CanonicalMainWorldGenerator.generate(seed, query.max_depth);
        assert!(query.matches(&world));
        assert!(plan.viable_after_floor(query.max_depth, &world.items, &world.quests));
        let gated = CanonicalMainWorldGenerator.generate_batch_gated(
            &[seed],
            plan.generation_depth(),
            &plan,
        );
        assert!(gated[0].as_ref().is_some_and(|world| query.matches(world)));
    }
}

#[test]
fn unchecked_depth_and_trinket_limits_do_not_index_past_tables_or_the_deck() {
    let mut resin = decode(r#"{"arcane_resin":4,"requirements":[{"kind":"wand"}]}"#).unwrap();
    resin.max_depth = u8::MAX;
    assert!(estimate_match_probability(&resin).is_finite());
    let mut trinket = decode(r#"{"requirements":[{"item":"rat_skull"}]}"#).unwrap();
    trinket.requirements[0].trinket_transmutations = u8::MAX;
    assert!(
        QueryPlan::analyze(&trinket)
            .continue_after_run_init(&shpd_seedfinder_core::run::RunState::new(0))
    );
}

#[test]
fn automatic_trinkets_budget_member_stacks_across_profiles() {
    let mut rows = vec![json!({"kind":"weapon"}); 14];
    for group in 1..=6 {
        let frost = json!({"item":"wand_frost","identity_group":group});
        rows.push(json!({"any_of":[frost,{"kind":"wand"}]}));
        rows.push(json!({"kind":"wand","identity_group":group}));
    }
    let document = json!({"requirements":rows,"arcane_resin":6,"auto_apply_trinket":true});
    let query = decode(&document.to_string()).unwrap();
    assert_eq!(query.requirements.len(), 32);
    let start = Instant::now();
    let plan = QueryPlan::analyze(&query);
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_millis(250), "{elapsed:?}");
    assert!(!plan.is_unsatisfiable());
    let policy = AutoTrinketPolicy::prepare(&query).unwrap();
    assert!(policy.preferred().is_empty());
}

// Six distinct wand filters leave enough matching cells for one more Frost.
// A separate unrestricted wand or a seventh identity with a copy exceeds the budget.
fn wand_query(extra: Vec<serde_json::Value>) -> SearchQuery {
    let mut rows = json!([
        {"item":"wand_frost"},{"item":"wand_lightning"},{"item":"wand_disintegration"},
        {"item":"wand_corrosion"},{"item":"wand_fireblast"},{"item":"wand_warding"}
    ]);
    rows.as_array_mut().unwrap().extend(extra);
    decode(&json!({"requirements":rows}).to_string()).unwrap()
}

#[test]
fn unknown_member_stack_is_not_hidden_by_a_finite_alternative() {
    let frost = json!({"item":"wand_frost"});
    let regrowth = json!({"item":"wand_regrowth","identity_group":1});
    let copy = json!({"kind":"wand","identity_group":1});
    let either = json!({"any_of":[frost,regrowth]});
    assert!(estimate_match_probability(&wand_query(vec![frost])) > 0.0);
    let stacked = wand_query(vec![regrowth, copy.clone()]);
    assert!(estimate_match_probability(&stacked).is_nan());
    assert!(estimate_match_probability(&wand_query(vec![either, copy])).is_nan());
}

#[test]
fn unknown_separate_wand_is_not_hidden_by_sharing_a_copy() {
    let mut wands = wand_query(vec![json!({"item":"wand_frost"})]);
    assert!(estimate_match_probability(&wands) > 0.0);
    wands.requirements.push(Requirement::any(ItemKind::Wand));
    assert!(estimate_match_probability(&wands).is_nan());
    wands.requirements.last_mut().unwrap().allow_extra_copies = true;
    assert!(estimate_match_probability(&wands).is_nan());
}

#[test]
fn resin_budget_exhaustion_preserves_unknown() {
    let mut query = wand_query(vec![json!({"kind":"weapon"}); 14]);
    assert!(estimate_match_probability(&query) > 0.0);
    query.arcane_resin = 12;
    assert!(estimate_match_probability(&query).is_nan());
}
