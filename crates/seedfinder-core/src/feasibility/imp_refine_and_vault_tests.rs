//! Tests for MimicTooth/Spyglass Imp budget refinement, depth-0 zero-probe
//! invariants on presets, early-artifact preview exits, and byte-identical
//! vault cache reuse.

use crate::catalog::ItemId;
use crate::challenges::Challenges;
use crate::feasibility::QueryPlan;
use crate::feasibility::artifact_probe;
use crate::feasibility::quest_preflight::SeedPreflight;
use crate::feasibility::seed_preview::{PreflightConfig, SeedPreview};
use crate::flat_engine::Tier1Pool;
use crate::flat_engine::floor::{FloorGoal, generate_regular_floor_gated};
use crate::level_prelude::LimitedDrops;
use crate::main_world::{generate_main_world, generate_main_world_gated};
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory, RunState};
use crate::seed::DungeonSeed;
use crate::shop::ShopRunState;
use crate::trinkets::TrinketEffects;

fn seed_at(index: u64) -> DungeonSeed {
    DungeonSeed::new((index * 2_654_435_761 + 19_283_746) % crate::seed::TOTAL_SEEDS).unwrap()
}

#[test]
#[allow(clippy::too_many_lines)]
fn imp_refine_bounds_mimic_tooth_and_spyglass_and_presets_do_zero_depth0_probes() {
    let mut pool = Tier1Pool::new();
    let cfg = PreflightConfig {
        preview_depth: 19,
        check_prize_rooms: true,
        predict_blacksmith: true,
        predict_imp: true,
        need_artifact_deck: true,
        need_wand_deck: true,
        need_ring_deck: true,
    };
    let art = GeneratorCategory::Artifact;
    let mut tightened = 0_usize;
    for trinket in [ItemId::MimicTooth, ItemId::CrackedSpyglass] {
        for idx in 0..96_u64 {
            let seed = i64::try_from(seed_at(idx).value()).unwrap();
            let mut run = RunState::with_challenges_for_search(seed, Challenges::NONE);
            let mut preview =
                SeedPreview::compute(cfg, &[None; 25], None, &run, Some(Some(trinket))).unwrap();
            let before = preview.budgets;
            let mut probed = 0_u32;
            assert!(artifact_probe::refine(
                &mut preview,
                &run,
                Some(Some(trinket)),
                &mut probed,
                &mut pool,
                |_| true,
            ));
            let after_first = preview.budgets;
            assert!(artifact_probe::refine(
                &mut preview,
                &run,
                Some(Some(trinket)),
                &mut probed,
                &mut pool,
                |_| true,
            ));
            assert_eq!(
                preview.budgets, after_first,
                "second refine double-subtracted"
            );
            let imp_depth = preview.imp.unwrap().depth;
            let (mut lim, mut quests, mut shop) = (
                LimitedDrops::default(),
                crate::quests::QuestState::new(),
                ShopRunState::default(),
            );
            let mut seeds = DepthSeedStream::new(seed);
            let mut rng = RandomStack::with_base_seed(0);
            rng.skip_cosmetics = true;
            let mut alchemy = false;
            for d in (1..imp_depth).filter(|d| d % 5 != 0) {
                let b = preview.budgets[usize::from(d)];
                assert!(b.direct_artifact_max >= b.post_room_direct_artifact_max);
                tightened +=
                    usize::from(b.direct_artifact_max < before[usize::from(d)].direct_artifact_max);
                let art_before = run.generator.category(art).dropped;
                let first = run.generator.using_first_deck;
                let avail = run.generator.category_probabilities[art as usize];
                rng.push(seeds.next_for_depth(u32::from(d)));
                let summary = generate_regular_floor_gated(
                    &mut run,
                    &mut lim,
                    &mut quests,
                    &mut shop,
                    u32::from(d),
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
                let refill = first && !run.generator.using_first_deck;
                let rem = run.generator.category_probabilities[art as usize];
                let used_overall = avail + f32::from(u8::from(refill)) > rem;
                let actual = run.generator.category(art).dropped - art_before;
                assert!(
                    actual <= i32::from(b.direct_artifact_max) + i32::from(used_overall),
                    "under-bound seed={seed} d={d} trinket={trinket:?}"
                );
                alchemy |= summary.alchemy_available;
                if rng.trinket.selected.is_none() && alchemy && lim.trinket_catalyst_dropped {
                    rng.trinket = TrinketEffects::new(Some(trinket), seed);
                }
            }
        }
    }
    assert!(tightened > 50);

    let zero_probe_presets = [
        r#"{"max_depth":24,"requirements":[{"item":"assassins_blade","upgrade":3,"effect":["Blooming"],"max_depth":7},{"kind":"armor","effect":["Camouflage"]},{"item":"ring_arcana","upgrade":{"at_least":2}}]}"#,
        r#"{"max_depth":24,"requirements":[{"kind":"melee_weapon","tier":{"exact":5},"upgrade":3,"effect":["Vampiric"]},{"item":"plate_armor","upgrade":3,"effect":["Thorns"]},{"item":"ring_arcana","upgrade":4},{"item":"chalice_of_blood"}]}"#,
        r#"{"max_depth":24,"auto_apply_trinket":false,"floor_requirements":[{"depth":17,"feeling":"dark","any_rooms":["garden","secret_garden"]}],"requirements":[{"item":"ring_wealth","upgrade":4},{"item":"dried_rose","max_depth":9},{"kind":"armor","tier":{"at_most":4},"upgrade":3,"max_depth":4},{"kind":"weapon","tier":{"at_most":4},"upgrade":3,"max_depth":9}]}"#,
        r#"{"max_depth":14,"wandmaker_quest":"corpse_dust","requirements":[{"item":"wand_corruption","upgrade":3},{"kind":"melee_weapon","tier":{"exact":5},"upgrade":3},{"item":"plate_armor","upgrade":3}]}"#,
    ];
    for doc in zero_probe_presets {
        let query = crate::json_query::decode(doc).unwrap();
        let plan = QueryPlan::analyze(&query);
        for idx in 0..64_u64 {
            let run = RunState::new(i64::try_from(seed_at(idx).value()).unwrap());
            if let Ok(Some(mut pf)) =
                SeedPreflight::init_with_pool(&plan, &run, Some(None), false, &mut pool)
            {
                let _ = pf.refine_rooms(&run, &mut pool);
                assert_eq!(pf.depth0_prize_probes, 0, "depth-0 probe on {doc}");
            }
        }
    }

    let chest_only = crate::json_query::decode(
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"melee_weapon","upgrade":3,"source":"chest"}]}"#,
    )
    .unwrap();
    let plan = QueryPlan::analyze(&chest_only);
    let (mut probed, mut rejected) = (0_u32, 0_usize);
    for idx in 0..64_u64 {
        let run = RunState::new(i64::try_from(seed_at(idx).value()).unwrap());
        if let Ok(Some(mut pf)) =
            SeedPreflight::init_with_pool(&plan, &run, Some(None), false, &mut pool)
        {
            let alive = pf.refine_rooms(&run, &mut pool);
            probed += pf.depth0_prize_probes;
            rejected += usize::from(!alive);
        }
    }
    assert!(probed > 0 && rejected > 0);
}

#[test]
fn early_artifact_preview_exit_and_vault_cache_reuse_match_ungated() {
    let row_like = crate::json_query::decode(
        r#"{"max_depth":24,"auto_apply_trinket":false,"requirements":[{"item":"dried_rose","max_depth":9},{"item":"ring_wealth","upgrade":4}]}"#,
    )
    .unwrap();
    let plan = QueryPlan::analyze(&row_like);
    let mut early_cuts = 0_usize;
    let mut pool = Tier1Pool::new();
    for idx in 0..512_u64 {
        let run = RunState::new(i64::try_from(seed_at(idx).value()).unwrap());
        let early = SeedPreview::compute_with_early_artifacts(
            plan.preflight_config,
            &plan.floor_requirements,
            plan.wandmaker_deadline,
            &run,
            Some(None),
            &[(ItemId::DriedRose, 9)],
        );
        let full = SeedPreview::compute(
            plan.preflight_config,
            &plan.floor_requirements,
            plan.wandmaker_deadline,
            &run,
            Some(None),
        );
        if early.is_none() && full.is_some() {
            early_cuts += 1;
            assert!(
                SeedPreflight::init_with_pool(&plan, &run, Some(None), false, &mut pool).is_err()
            );
        }
    }
    assert!(
        early_cuts > 50,
        "expected early artifact cuts, got {early_cuts}"
    );

    let vault_query = crate::json_query::decode(
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"plate_armor","upgrade":3,"source":"vault_treasure"}]}"#,
    )
    .unwrap();
    let vplan = QueryPlan::analyze(&vault_query);
    let (mut cache_hits, mut world_matches) = (0_usize, 0_usize);
    for idx in 0..128_u64 {
        let seed = seed_at(idx);
        let run = RunState::new(i64::try_from(seed.value()).unwrap());
        if let Ok(Some(mut pf)) =
            SeedPreflight::init_with_pool(&vplan, &run, Some(None), false, &mut pool)
        {
            let vd = pf.preview.imp_depth.expect("imp depth set");
            if pf
                .take_vault_world_items(vd, Challenges::NONE, &TrinketEffects::default(), 0)
                .is_some()
            {
                cache_hits += 1;
            }
            let gated = generate_main_world_gated(seed, 19, &vplan).unwrap();
            let ungated = generate_main_world(seed, 19).unwrap();
            if let Some(w) = gated {
                assert_eq!(w, ungated);
                world_matches += 1;
            }
        }
    }
    assert!(cache_hits > 0 && world_matches > 0);
}
