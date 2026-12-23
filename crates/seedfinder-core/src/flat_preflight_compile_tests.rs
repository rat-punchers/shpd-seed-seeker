#![forbid(unsafe_code)]

use crate::auto_trinkets;
use crate::catalog::{ArmorEffect, Effect, ItemId, ItemKind, WeaponEffect};
use crate::challenges::Challenges;
use crate::feasibility::QueryPlan;
use crate::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};
use crate::floor_filters::FloorRequirement;
use crate::level_prelude::Feeling;
use crate::main_world::CanonicalMainWorldGenerator;
use crate::model::ItemSource;
use crate::query::{
    ArcaneResinFilter, EffectRequirement, EffectSet, LevelSum, Requirement, SearchQuery,
    TierRequirement, UpgradeRequirement,
};
use crate::quests::WandmakerQuestType;
use crate::seed::DungeonSeed;

type Q = FlatPreflightQuery;

fn req(kind: ItemKind) -> Requirement {
    Requirement::any(kind)
}

fn item_req(id: ItemId) -> Requirement {
    let mut r = req(crate::catalog::item(id).kind);
    r.item = Some(id);
    r
}

fn query_of(max_depth: u8, requirements: Vec<Requirement>) -> SearchQuery {
    SearchQuery {
        floor_requirements: Vec::new(),
        auto_apply_trinket: false,
        arcane_resin_filter: ArcaneResinFilter::default(),
        arcane_resin_auto: false,
        arcane_resin: 0,
        requirements,
        max_depth,
        challenges: Challenges::NONE,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    }
}

fn assert_zero_false_negatives(name: &str, query: &SearchQuery, start_seed: u64, count: u32) {
    let plan = QueryPlan::analyze(query);
    let compiled = plan.compile_flat_preflight();
    let header = FlatSeedBatchHeader {
        start_seed: U64LoHi::from_u64(start_seed),
        count,
        max_depth: u32::from(plan.generation_depth()),
        challenges: u32::from(query.challenges.bits()),
        flags: u32::from(plan.needs_vault_treasure),
        ..FlatSeedBatchHeader::default()
    };
    let mut survivors = Vec::new();
    let _ = header.eval_preflight_cpu(&compiled, &mut survivors);
    let surv_set: std::collections::HashSet<u32> = survivors.iter().copied().collect();

    let seeds: Vec<DungeonSeed> = (0..count)
        .map(|i| DungeonSeed::new(start_seed + u64::from(i)).expect("valid seed"))
        .collect();
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let matches = auto_trinkets::search_batch(&generator, query, &plan, &seeds);

    for (idx, hit) in matches.iter().enumerate() {
        if hit.is_some() {
            let offset = u32::try_from(idx).expect("offset fits u32");
            assert!(
                surv_set.contains(&offset),
                "FALSE NEGATIVE in {name}: seed {} matched CPU engine but was rejected by Stage-A preflight (flags={:#x})",
                start_seed + u64::from(offset),
                compiled.flags,
            );
        }
    }
}

#[test]
fn compiles_expected_flags_and_active_labels() {
    // Plain un-filtered late query has no Stage-A filters.
    let plain = query_of(24, vec![item_req(ItemId::PlateArmor)]);
    let plain_pf = QueryPlan::analyze(&plain).compile_flat_preflight();
    assert!(!plain_pf.has_active_filters());
    assert!(plain_pf.active_filter_labels().is_empty());

    // Unsatisfiable query sets FLAG_UNSATISFIABLE.
    let mut impossible_req = item_req(ItemId::RingWealth);
    impossible_req.upgrade = UpgradeRequirement::AtLeast(4);
    let impossible = query_of(4, vec![impossible_req]);
    let imp_pf = QueryPlan::analyze(&impossible).compile_flat_preflight();
    assert_eq!(imp_pf.flags, Q::FLAG_UNSATISFIABLE);
    assert_eq!(imp_pf.active_filter_labels(), vec!["unsatisfiable"]);

    // Combined trinket + early artifact + feeling + wandmaker + vault query.
    let mut tr = item_req(ItemId::MimicTooth);
    tr.max_depth = Some(4);
    let mut art = item_req(ItemId::ChaliceOfBlood);
    art.max_depth = Some(1);
    let mut vault_item = item_req(ItemId::Greatsword);
    vault_item.source = Some(ItemSource::VaultTreasure);
    vault_item.upgrade = UpgradeRequirement::AtLeast(3);
    vault_item.effect =
        EffectRequirement::OneOf(EffectSet::single(Effect::Weapon(WeaponEffect::Grim)));
    let mut q = query_of(24, vec![tr, art, vault_item]);
    q.wandmaker_quest = Some(WandmakerQuestType::Rotberry);
    q.floor_requirements.push(FloorRequirement {
        depth: 7,
        feeling: Some(Feeling::Dark),
        rooms: Vec::new(),
        any_rooms: Vec::new(),
    });
    let pf = QueryPlan::analyze(&q).compile_flat_preflight();
    assert!(pf.has_active_filters());
    assert_eq!(
        pf.active_filter_labels(),
        vec!["trinkets", "decks", "feelings", "wandmaker", "vault-24"]
    );
    assert_eq!(pf.flags & Q::FLAG_FEELINGS_TRINKET_OVERRIDE, 0);
    assert_eq!(pf.trinket_selected_id, 0xFF);
    assert_eq!(pf.vault_slot_count, 1);
}

#[test]
fn handles_parchment_and_feeling_override_trinkets_soundly() {
    // Guaranteed ParchmentScrap selection -> sets trinket_selected_id = 1 for vault-24.
    let mut parch = item_req(ItemId::ParchmentScrap);
    parch.select_trinket = true;
    let mut vault_wpn = req(ItemKind::Weapon);
    vault_wpn.source = Some(ItemSource::VaultTreasure);
    vault_wpn.upgrade = UpgradeRequirement::Exact(3);
    let q_parch = query_of(24, vec![parch, vault_wpn]);
    let pf_parch = QueryPlan::analyze(&q_parch).compile_flat_preflight();
    assert_ne!(pf_parch.flags & Q::FLAG_CHECK_VAULT_SUPERSET, 0);
    assert_eq!(pf_parch.trinket_selected_id, 1);

    // Ambiguous OR selection with ParchmentScrap -> conservatively disables vault-24.
    let mut alt_parch = item_req(ItemId::ParchmentScrap);
    alt_parch.select_trinket = true;
    alt_parch.alternative_group = Some(1);
    let mut alt_rat = item_req(ItemId::RatSkull);
    alt_rat.select_trinket = true;
    alt_rat.alternative_group = Some(1);
    let q_ambig = query_of(24, vec![alt_parch, alt_rat, vault_wpn]);
    let pf_ambig = QueryPlan::analyze(&q_ambig).compile_flat_preflight();
    assert_eq!(pf_ambig.flags & Q::FLAG_CHECK_VAULT_SUPERSET, 0);

    // MossyClump selected -> sets FLAG_FEELINGS_TRINKET_OVERRIDE.
    let mut mossy = item_req(ItemId::MossyClump);
    mossy.select_trinket = true;
    let mut q_moss = query_of(6, vec![mossy]);
    q_moss.floor_requirements.push(FloorRequirement {
        depth: 3,
        feeling: Some(Feeling::Grass),
        rooms: Vec::new(),
        any_rooms: Vec::new(),
    });
    let pf_moss = QueryPlan::analyze(&q_moss).compile_flat_preflight();
    assert_ne!(pf_moss.flags & Q::FLAG_CHECK_FEELINGS, 0);
    assert_ne!(pf_moss.flags & Q::FLAG_FEELINGS_TRINKET_OVERRIDE, 0);

    // Blacksmith deadline 14 prunes nothing; deadline 12 enables blacksmith filter.
    let mut q_bs14 = query_of(14, vec![]);
    q_bs14.require_blacksmith = true;
    assert_eq!(
        QueryPlan::analyze(&q_bs14).compile_flat_preflight().flags & Q::FLAG_CHECK_BLACKSMITH,
        0
    );
    let mut q_bs12 = query_of(12, vec![]);
    q_bs12.require_blacksmith = true;
    assert_ne!(
        QueryPlan::analyze(&q_bs12).compile_flat_preflight().flags & Q::FLAG_CHECK_BLACKSMITH,
        0
    );

    // LevelSum ring on depth 1 is optional -> must NOT enter deck filter.
    let mut sum_ring = item_req(ItemId::RingWealth);
    sum_ring.level_sum = Some(LevelSum {
        group: 1,
        minimum_total: 2,
    });
    let q_sum = query_of(1, vec![sum_ring]);
    assert_eq!(
        QueryPlan::analyze(&q_sum).compile_flat_preflight().flags & Q::FLAG_CHECK_DECKS,
        0
    );
}

#[test]
fn zero_false_negatives_across_diverse_queries() {
    // 1. Depth-1 Ring, Wand, and Artifact decks (1,024 seeds each).
    assert_zero_false_negatives(
        "d1_ring_wealth",
        &query_of(1, vec![item_req(ItemId::RingWealth)]),
        0,
        1024,
    );
    assert_zero_false_negatives(
        "d1_wand_regrowth",
        &query_of(1, vec![item_req(ItemId::WandRegrowth)]),
        100,
        1024,
    );
    assert_zero_false_negatives(
        "d1_chalice",
        &query_of(1, vec![item_req(ItemId::ChaliceOfBlood)]),
        200,
        1024,
    );

    // 2. Depth-4 Artifact + transmuted artifact + trinket offer + trinket OR + transmuted trinket.
    let mut art_t = item_req(ItemId::HornOfPlenty);
    art_t.artifact_transmutations = 1;
    assert_zero_false_negatives("d4_art_transmute", &query_of(4, vec![art_t]), 300, 512);

    let mut tr_or_a = item_req(ItemId::MimicTooth);
    tr_or_a.alternative_group = Some(1);
    let mut tr_or_b = item_req(ItemId::RatSkull);
    tr_or_b.alternative_group = Some(1);
    assert_zero_false_negatives("trinket_or", &query_of(4, vec![tr_or_a, tr_or_b]), 400, 512);

    let mut tr_trans = item_req(ItemId::WondrousResin);
    tr_trans.trinket_transmutations = 2;
    assert_zero_false_negatives("trinket_transmute", &query_of(4, vec![tr_trans]), 500, 512);

    // 3. Feelings with and without MossyClump override.
    let mut q_feel = query_of(4, vec![]);
    q_feel.floor_requirements.push(FloorRequirement {
        depth: 2,
        feeling: Some(Feeling::Grass),
        rooms: Vec::new(),
        any_rooms: Vec::new(),
    });
    assert_zero_false_negatives("feeling_grass_no_trinket", &q_feel, 600, 512);

    let mut mossy = item_req(ItemId::MossyClump);
    mossy.select_trinket = true;
    q_feel.requirements.push(mossy);
    assert_zero_false_negatives("feeling_grass_with_mossy", &q_feel, 600, 512);

    // 4. Wandmaker variant + Blacksmith deadline + challenges.
    let mut q_quests = query_of(12, vec![]);
    q_quests.wandmaker_quest = Some(WandmakerQuestType::CorpseDust);
    q_quests.require_blacksmith = true;
    q_quests.challenges = Challenges::DARKNESS | Challenges::NO_SCROLLS;
    assert_zero_false_negatives("quests_and_challenges", &q_quests, 700, 256);

    // 5. Vault-24 superset: named item, exact upgrade, armor glyph, auto-trinket, and ParchmentScrap.
    let mut v_armor = req(ItemKind::Armor);
    v_armor.source = Some(ItemSource::VaultTreasure);
    v_armor.tier = TierRequirement::Exact(5);
    v_armor.upgrade = UpgradeRequirement::Exact(2);
    v_armor.effect =
        EffectRequirement::OneOf(EffectSet::single(Effect::Armor(ArmorEffect::Brimstone)));
    assert_zero_false_negatives(
        "vault_exact_plate_brimstone",
        &query_of(19, vec![v_armor]),
        800,
        128,
    );

    let mut parch = item_req(ItemId::ParchmentScrap);
    parch.select_trinket = true;
    let mut v_wpn = req(ItemKind::Weapon);
    v_wpn.source = Some(ItemSource::VaultTreasure);
    v_wpn.upgrade = UpgradeRequirement::AtLeast(3);
    v_wpn.effect = EffectRequirement::OneOf(
        EffectSet::enchantments(ItemKind::Weapon).expect("weapon enchantments"),
    );
    assert_zero_false_negatives(
        "vault_with_parchment",
        &query_of(19, vec![parch, v_wpn]),
        900,
        128,
    );

    let mut q_auto = query_of(19, vec![v_wpn]);
    q_auto.auto_apply_trinket = true;
    assert_zero_false_negatives("vault_auto_trinket", &q_auto, 1000, 128);
}
