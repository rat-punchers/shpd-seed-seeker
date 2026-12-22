//! Differential and parity tests for Step 6 exact quest, deck, and vault preflights.

use crate::auto_trinkets::{self, SeedRecipe};
use crate::catalog::{ItemId, ItemKind, item as catalog_item};
use crate::challenges::Challenges;
use crate::feasibility::QueryPlan;
use crate::feasibility::quest_preview::{blacksmith_matches, simulate_imp_ring_fallback};
use crate::feasibility::seed_preview::{PreflightConfig, SeedPreview};
use crate::main_world::{CanonicalMainWorldGenerator, generate_main_world_with_trinket};
use crate::model::ItemSource;
use crate::query::{SearchQuery, scout_matches};
use crate::run::RunState;
use crate::search::FloorGate;
use crate::seed::DungeonSeed;
use crate::trinkets::TrinketEffects;
use crate::vault_floor::{
    generate_vault_with_options, vault_equipment_preflight, vault_equipment_superset_preflight,
};

fn disable_preflight(plan: &QueryPlan) -> QueryPlan {
    let mut reference = plan.clone();
    reference.preflight_config = PreflightConfig::default();
    reference
}

fn seed_at(index: u64) -> DungeonSeed {
    DungeonSeed::new((index * 3_355_211_884_971 + 812_345_678_901) % crate::seed::TOTAL_SEEDS)
        .unwrap()
}

#[test]
#[allow(clippy::too_many_lines)]
fn blacksmith_and_imp_previews_match_generated_worlds() {
    let mut saw_spellbook = false;
    let mut saw_non_spellbook = false;
    let mut saw_parchment_diff = false;
    let config = PreflightConfig {
        preview_depth: 19,
        predict_blacksmith: true,
        predict_imp: true,
        need_artifact_deck: true,
        need_wand_deck: true,
        need_ring_deck: true,
    };
    let empty_floors = [None; 25];

    for idx in 0..24_u64 {
        let seed = seed_at(idx);
        let raw = i64::try_from(seed.value()).unwrap();
        for challenges in [Challenges::NONE, Challenges::LEVEL_GENERATION] {
            let run = RunState::with_challenges(raw, challenges);
            for selected in [None, Some(ItemId::ParchmentScrap), Some(ItemId::MimicTooth)] {
                let preview =
                    SeedPreview::compute(config, &empty_floors, None, &run, Some(selected))
                        .unwrap();
                let world =
                    generate_main_world_with_trinket(seed, 19, challenges, selected).unwrap();

                let bs = preview.blacksmith.expect("blacksmith always spawns by 14");
                assert_eq!(Some(bs.depth), world.quests.blacksmith.map(|q| q.depth));
                let bs_items: Vec<_> = world
                    .items
                    .iter()
                    .filter(|item| item.source == ItemSource::BlacksmithReward)
                    .collect();
                assert!(!bs_items.is_empty());
                if bs.keep_roll > 0.3
                    && bs.keep_roll <= 3.0
                    && selected == Some(ItemId::ParchmentScrap)
                {
                    saw_parchment_diff = true;
                }
                for item in &bs_items {
                    let mut req = crate::query::Requirement::any(catalog_item(item.item).kind);
                    req.item = Some(item.item);
                    req.upgrade = crate::query::UpgradeRequirement::Exact(item.upgrade);
                    if let Some(effect) = item.effect {
                        req.effect = crate::query::EffectRequirement::OneOf(
                            crate::query::EffectSet::single(effect),
                        );
                    }
                    assert!(
                        blacksmith_matches(bs, &req, Some(selected)),
                        "blacksmith mismatch on seed={seed} selected={selected:?} item={item:?}"
                    );
                    assert!(blacksmith_matches(bs, &req, None));
                }

                let imp = preview.imp.expect("imp always spawns by 19");
                assert_eq!(Some(imp.depth), world.quests.imp.map(|q| q.depth));
                let imp_items: Vec<_> = world
                    .items
                    .iter()
                    .filter(|item| item.source == ItemSource::ImpReward)
                    .collect();
                let is_spellbook = imp_items
                    .iter()
                    .any(|item| item.item == ItemId::UnstableSpellbook);
                let has_artifact = imp_items
                    .iter()
                    .any(|item| catalog_item(item.item).kind == ItemKind::Artifact);
                if has_artifact {
                    saw_spellbook |= is_spellbook;
                    saw_non_spellbook |= !is_spellbook;
                    let rolls = if is_spellbook {
                        imp.spellbook[0]
                    } else {
                        imp.normal[0]
                    };
                    for item in &imp_items {
                        match catalog_item(item.item).kind {
                            ItemKind::Ring => assert_eq!(item.upgrade, rolls.ring_upgrade),
                            ItemKind::Wand => assert_eq!(item.upgrade, rolls.wand_upgrade),
                            ItemKind::Armor => {
                                assert_eq!(item.item, ItemId::PlateArmor);
                                assert_eq!(item.upgrade, rolls.armor_upgrade);
                                assert_eq!(
                                    item.effect,
                                    Some(crate::catalog::Effect::Armor(rolls.armor_glyph))
                                );
                            }
                            ItemKind::Weapon => {
                                let tier = catalog_item(item.item).tier.unwrap();
                                let cat = item.item.weapon_category().unwrap();
                                if tier == 5 {
                                    assert_eq!(cat, rolls.t5_category());
                                    assert_eq!(item.upgrade, rolls.t5_upgrade);
                                    assert_eq!(
                                        item.effect,
                                        Some(crate::catalog::Effect::Weapon(rolls.t5_effect))
                                    );
                                } else {
                                    assert_eq!(tier, 4);
                                    assert_eq!(cat, rolls.t4_category());
                                    assert_eq!(item.upgrade, rolls.t4_upgrade);
                                    assert_eq!(
                                        item.effect,
                                        Some(crate::catalog::Effect::Weapon(rolls.t4_effect))
                                    );
                                }
                            }
                            ItemKind::Artifact => assert_eq!(item.upgrade, 5),
                            ItemKind::Trinket => unreachable!(),
                        }
                    }
                } else {
                    let k1 = simulate_imp_ring_fallback(imp, 0, false);
                    let k2 = simulate_imp_ring_fallback(imp, 0, true);
                    let armor = imp_items
                        .iter()
                        .find(|i| i.item == ItemId::PlateArmor)
                        .unwrap();
                    assert!(armor.upgrade == k1.armor_upgrade || armor.upgrade == k2.armor_upgrade);
                }
            }
        }
    }
    assert!(saw_spellbook && saw_non_spellbook && saw_parchment_diff);
}

#[test]
fn vault_equipment_preflight_matches_full_vault_multiset() {
    for idx in 0..8_u64 {
        let seed = seed_at(idx);
        let raw = i64::try_from(seed.value()).unwrap();
        let depth = 17 + u8::try_from(idx % 3).unwrap();
        for challenges in [Challenges::NONE, Challenges::LEVEL_GENERATION] {
            for selected in [None, Some(ItemId::ParchmentScrap)] {
                let trinket = TrinketEffects::new(selected, raw);
                let full =
                    generate_vault_with_options(raw, depth, challenges, &trinket, false, true)
                        .unwrap();
                let mut expected: Vec<_> = full
                    .world_items(depth, 0, 6)
                    .into_iter()
                    .map(|w| (w.item as u16, w.upgrade, w.effect))
                    .collect();
                expected.sort_by_key(|&(id, upg, eff)| (id, upg, format!("{eff:?}")));

                let mut actual: Vec<_> =
                    vault_equipment_preflight(raw, depth, challenges, &trinket)
                        .unwrap()
                        .into_iter()
                        .map(|eq| (eq.item as u16, eq.upgrade, eq.effect))
                        .collect();
                actual.sort_by_key(|&(id, upg, eff)| (id, upg, format!("{eff:?}")));
                assert_eq!(
                    actual, expected,
                    "vault preflight mismatch seed={seed} depth={depth} challenges={challenges:?} selected={selected:?}"
                );
            }
        }
    }
}

#[test]
fn step6_preflights_preserve_exact_matches_worlds_and_recipes() {
    let queries: &[&str] = &[
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"item":"plate_armor","upgrade":3,"source":"blacksmith_reward"}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"runic_blade","upgrade":5}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"runic_blade","upgrade":5,"effect":["Grim"]}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_fireblast","upgrade":3}]}"#,
        r#"{"max_depth":9,"auto_apply_trinket":false,"requirements":[{"item":"ethereal_chains","max_depth":9}]}"#,
        r#"{"max_depth":9,"auto_apply_trinket":false,"requirements":[{"item":"ethereal_chains","max_depth":9,"artifact_transmutations":2}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":true,"requirements":[{"item":"wand_fireblast","upgrade":2},{"item":"ring_might","upgrade":2}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"parchment_scrap","trinket_transmutations":1},{"item":"runic_blade","upgrade":5}]}"#,
        r#"{"max_depth":16,"auto_apply_trinket":false,"requirements":[{"item":"ring_wealth","max_depth":16}]}"#,
        r#"{"max_depth":17,"auto_apply_trinket":false,"requirements":[{"item":"ring_wealth","max_depth":16}],"floor_requirements":[{"depth":17,"feeling":"dark","any_rooms":["garden","secret_garden"]}]}"#,
    ];

    let seeds: Vec<DungeonSeed> = (0..64_u64).map(seed_at).collect();
    let generator = CanonicalMainWorldGenerator;
    let mut total_matches = 0_usize;

    for &doc in queries {
        let query: SearchQuery = crate::json_query::decode(doc).unwrap();
        query.validate().unwrap();
        let plan = QueryPlan::analyze(&query);
        let reference = disable_preflight(&plan);

        let actual = auto_trinkets::search_batch(&generator, &query, &plan, &seeds);
        let expected = auto_trinkets::search_batch(&generator, &query, &reference, &seeds);
        assert_eq!(actual.len(), expected.len());

        for (idx, (a, e)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(a.is_some(), e.is_some(), "doc={doc} seed={}", seeds[idx]);
            if let (Some(a), Some(e)) = (a, e) {
                assert_eq!(a.recipe, e.recipe, "doc={doc}");
                assert_eq!(a.world, e.world, "doc={doc}");
                assert_eq!(
                    scout_matches(&a.world, &query),
                    scout_matches(&e.world, &query)
                );
                let run = RunState::new(i64::try_from(seeds[idx].value()).unwrap());
                assert!(
                    plan.continue_after_run_init(&run),
                    "unknown-trinket check must keep match"
                );
                total_matches += 1;
            }
        }

        // Also check filter_batch on forced trinket recipes for the first 12 seeds.
        let recipes: Vec<SeedRecipe> = seeds[..12]
            .iter()
            .enumerate()
            .map(|(i, &seed)| SeedRecipe {
                seed,
                trinket: if i % 3 == 0 {
                    Some(ItemId::ParchmentScrap)
                } else if i % 3 == 1 {
                    Some(ItemId::MimicTooth)
                } else {
                    None
                },
            })
            .collect();
        let actual_f = auto_trinkets::filter_batch(&generator, &query, &plan, &recipes);
        let expected_f = auto_trinkets::filter_batch(&generator, &query, &reference, &recipes);
        for (a, e) in actual_f.iter().zip(&expected_f) {
            assert_eq!(a.is_some(), e.is_some(), "filter doc={doc}");
            if let (Some(a), Some(e)) = (a, e) {
                assert_eq!(a.recipe, e.recipe);
                assert_eq!(a.world, e.world);
            }
        }
    }
    assert!(
        total_matches >= 25,
        "expected ample positive coverage, got {total_matches}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn vault_superset_preflight_has_zero_false_negatives_across_1024_seeds() {
    use crate::catalog::{ArmorEffect, Effect, WeaponCategory, WeaponEffect};
    use crate::model::{Accessibility, WorldItem};
    use crate::query::{EffectRequirement, Requirement, TierRequirement, UpgradeRequirement};

    let reqs: Vec<Requirement> = vec![
        // Excluded ring (100% fast-reject).
        Requirement {
            item: Some(ItemId::RingWealth),
            upgrade: UpgradeRequirement::AtLeast(2),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Ring)
        },
        // Non-excluded ring at T3 upgrade (+3).
        Requirement {
            item: Some(ItemId::RingHaste),
            upgrade: UpgradeRequirement::AtLeast(3),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Ring)
        },
        // Specific wand at T2 upgrade (+2).
        Requirement {
            item: Some(ItemId::WandFireblast),
            upgrade: UpgradeRequirement::Exact(2),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Wand)
        },
        // Plate Armor +3 with specific glyph (can refill on T3).
        Requirement {
            item: Some(ItemId::PlateArmor),
            upgrade: UpgradeRequirement::Exact(3),
            effect: EffectRequirement::exactly(Effect::Armor(ArmorEffect::Thorns)),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Armor)
        },
        // Scale Armor +2 (cannot refill unless T2 refills).
        Requirement {
            item: Some(ItemId::ScaleArmor),
            upgrade: UpgradeRequirement::Exact(2),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Armor)
        },
        // T4 weapon +4 (first_weapon of T3) with Grim.
        Requirement {
            tier: TierRequirement::Exact(4),
            weapon_category: Some(WeaponCategory::Melee),
            upgrade: UpgradeRequirement::AtLeast(4),
            effect: EffectRequirement::exactly(Effect::Weapon(WeaponEffect::Grim)),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Weapon)
        },
        // T5 weapon +3 (second_weapon of T3).
        Requirement {
            item: Some(ItemId::Greataxe),
            upgrade: UpgradeRequirement::Exact(3),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Weapon)
        },
        // Thrown weapon +3.
        Requirement {
            weapon_category: Some(WeaponCategory::Thrown),
            upgrade: UpgradeRequirement::AtLeast(3),
            source: Some(ItemSource::VaultTreasure),
            ..Requirement::any(ItemKind::Weapon)
        },
    ];

    let mut zero_refill_count = 0_usize;
    let mut t3_refill_count = 0_usize;
    let mut fast_rejects = 0_usize;
    let mut exact_matches = 0_usize;

    for idx in 0..1024_u64 {
        let seed = seed_at(idx);
        let raw = i64::try_from(seed.value()).unwrap();
        let depth = 17 + u8::try_from(idx % 3).unwrap();
        let challenges = if idx % 5 == 0 {
            Challenges::LEVEL_GENERATION
        } else {
            Challenges::NONE
        };
        let selected = match idx % 4 {
            0 => None,
            1 => Some(ItemId::ParchmentScrap),
            2 => Some(ItemId::MimicTooth),
            _ => Some(ItemId::WondrousResin),
        };
        let trinket = TrinketEffects::new(selected, raw);

        let superset = vault_equipment_superset_preflight(raw, depth, &trinket).unwrap();
        let exact = vault_equipment_preflight(raw, depth, challenges, &trinket).unwrap();

        if superset.refillable_tier_mask == 0 {
            zero_refill_count += 1;
            for eq in &exact {
                assert!(
                    superset.items.contains(eq),
                    "superset missed exact item {eq:?} on seed={seed} depth={depth}"
                );
            }
        } else if (superset.refillable_tier_mask & (1 << 3)) != 0 {
            t3_refill_count += 1;
        }

        for req in &reqs {
            let exact_hit = exact.iter().any(|eq| {
                req.matches(&WorldItem {
                    item: eq.item,
                    upgrade: eq.upgrade,
                    effect: eq.effect,
                    cursed: false,
                    depth,
                    source: ItemSource::VaultTreasure,
                    accessibility: Accessibility::Choice {
                        group: 0,
                        option: 0,
                    },
                    secret: false,
                })
            });
            let superset_hit = superset.maybe_matches(req, depth);
            if exact_hit {
                exact_matches += 1;
                assert!(
                    superset_hit,
                    "FALSE NEGATIVE on seed={seed} depth={depth} req={req:?} mask={:#x}",
                    superset.refillable_tier_mask
                );
            } else if !superset_hit {
                fast_rejects += 1;
            }
        }
    }

    assert!(
        zero_refill_count > 500,
        "expected most vaults zero-refill, got {zero_refill_count}"
    );
    assert!(
        t3_refill_count > 100,
        "expected T3-refillable coverage, got {t3_refill_count}"
    );
    assert!(
        exact_matches > 200,
        "expected positive match coverage, got {exact_matches}"
    );
    assert!(
        fast_rejects > 4_000,
        "expected high fast-reject rate, got {fast_rejects}"
    );
}
