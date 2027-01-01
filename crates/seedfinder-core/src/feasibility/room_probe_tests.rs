//! Soundness tests for trinket safety & activation tracking and isolated
//! depth-0 & mid-run `RoomLoot` item-property exactness.

use crate::catalog::{ItemId, item as catalog_item};
use crate::challenges::Challenges;
use crate::feasibility::artifact_probe::{
    self, floor_is_probeable_for_loot, is_probe_safe_trinket,
};
use crate::feasibility::prize_rooms::probed_item_could_match;
use crate::feasibility::seed_preview::{PreflightConfig, SeedPreview};
use crate::flat_engine::Tier1Pool;
use crate::flat_engine::floor::{FloorGoal, generate_regular_floor_gated};
use crate::floor_filters::RoomType;
use crate::level_prelude::LimitedDrops;
use crate::model::ItemSource;
use crate::query::{EffectRequirement, EffectSet, Requirement, UpgradeRequirement};
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory, RunState};
use crate::seed::DungeonSeed;
use crate::shop::ShopRunState;
use crate::trinkets::{TrinketEffects, trinket_order};

fn seed_at(index: u64) -> DungeonSeed {
    DungeonSeed::new((index * 2_654_435_761 + 19_283_746) % crate::seed::TOTAL_SEEDS).unwrap()
}

fn full_config(depth: u8) -> PreflightConfig {
    PreflightConfig {
        preview_depth: depth,
        check_prize_rooms: true,
        predict_blacksmith: true,
        predict_imp: true,
        need_artifact_deck: true,
        need_wand_deck: true,
        need_ring_deck: true,
    }
}

#[test]
fn trinket_safety_matrix_and_trinket_active_exactness() {
    assert!(!is_probe_safe_trinket(None));
    assert!(is_probe_safe_trinket(Some(None)));
    let all = trinket_order(DungeonSeed::MIN);
    assert_eq!(all.len(), 17);
    let mut safe = 0_usize;
    for id in all {
        let expected = !matches!(id, ItemId::MossyClump | ItemId::TrapMechanism);
        assert_eq!(is_probe_safe_trinket(Some(Some(id))), expected, "{id:?}");
        safe += usize::from(expected);
    }
    assert_eq!(safe, 15);

    let mut pool = Tier1Pool::new();
    let (mut saw_secret_lab, mut saw_pit_lab_d4) = (false, false);
    let cfg = full_config(24);
    for idx in 0..256_u64 {
        let seed = i64::try_from(seed_at(idx).value()).unwrap();
        let ch = if idx % 2 == 0 {
            Challenges::NONE
        } else {
            Challenges::LEVEL_GENERATION
        };
        let mut run = RunState::with_challenges_for_search(seed, ch);
        let preview =
            SeedPreview::compute(cfg, &[None; 25], None, &run, Some(Some(ItemId::MimicTooth)))
                .unwrap();
        let (mut lim, mut quests, mut shop) = (
            LimitedDrops::default(),
            crate::quests::QuestState::new(),
            ShopRunState::default(),
        );
        let mut seeds = DepthSeedStream::new(seed);
        let mut rng = RandomStack::with_base_seed(0);
        rng.skip_cosmetics = true;
        let mut alchemy = false;
        for d in (1..=24_u8).filter(|d| d % 5 != 0) {
            assert_eq!(
                preview.budgets[usize::from(d)].trinket_active,
                rng.trinket.selected.is_some(),
                "trinket_active mismatch seed={seed} depth={d}"
            );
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
            if d == 2 && summary.rooms.contains(RoomType::SecretLaboratory) {
                saw_secret_lab = true;
            }
            if d == 4
                && summary.rooms.contains(RoomType::SpecialPit)
                && summary.rooms.contains(RoomType::SpecialLaboratory)
            {
                saw_pit_lab_d4 = true;
            }
            alchemy |= summary.alchemy_available;
            if rng.trinket.selected.is_none() && alchemy && lim.trinket_catalyst_dropped {
                rng.trinket = TrinketEffects::new(Some(ItemId::MimicTooth), seed);
            }
        }
    }
    assert!(saw_secret_lab && saw_pit_lab_d4);
}

#[test]
#[allow(clippy::too_many_lines)]
fn room_loot_probe_matches_real_painted_items_depth0_and_midrun() {
    let trinkets = [
        None,
        Some(ItemId::ParchmentScrap),
        Some(ItemId::RatSkull),
        Some(ItemId::ExoticCrystals),
        Some(ItemId::CrackedSpyglass),
        Some(ItemId::MimicTooth),
    ];
    let (mut pool, mut probe_pool) = (Tier1Pool::new(), Tier1Pool::new());
    let (mut saw_midrun_art, mut verified) = (false, 0_usize);
    let cfg = full_config(24);

    for idx in 0..96_u64 {
        let seed = i64::try_from(seed_at(idx).value()).unwrap();
        let ch = if idx % 2 == 0 {
            Challenges::NONE
        } else {
            Challenges::LEVEL_GENERATION
        };
        let trinket = trinkets[usize::try_from(idx).unwrap() % trinkets.len()];
        let mut run = RunState::with_challenges_for_search(seed, ch);
        let preview = SeedPreview::compute(cfg, &[None; 25], None, &run, Some(trinket)).unwrap();
        let mut probe_mask = 0_u32;
        for d in (1..=24_u8).filter(|d| d % 5 != 0) {
            if floor_is_probeable_for_loot(&preview, d, Some(trinket)) {
                probe_mask |= 1_u32 << d;
            }
        }
        let depth0 = artifact_probe::candidates_from(
            &preview,
            1,
            24,
            &run,
            LimitedDrops::default(),
            &crate::quests::QuestState::new(),
            probe_mask,
            false,
        );
        let (mut lim, mut quests, mut shop) = (
            LimitedDrops::default(),
            crate::quests::QuestState::new(),
            ShopRunState::default(),
        );
        let mut seeds = DepthSeedStream::new(seed);
        let mut rng = RandomStack::with_base_seed(0);
        rng.skip_cosmetics = true;
        let mut alchemy = false;
        let mut midrun = [const { None }; 25];

        for d in (1..=24_u8).filter(|d| d % 5 != 0) {
            let active = preview.budgets[usize::from(d)].trinket_active;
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

            let check = |probe: &artifact_probe::Probe, base: &RunState, pp: &mut Tier1Pool| {
                if artifact_probe::probe_floor_loot(probe, base, trinket, active, pp) != Some(true)
                {
                    return 0;
                }
                let mut n = 0;
                for item in &pool.floor_items {
                    let targeted = matches!(
                        item.source,
                        ItemSource::SacrificialFire
                            | ItemSource::Tomb
                            | ItemSource::Statue
                            | ItemSource::ArmoredStatue
                            | ItemSource::CrystalChest
                            | ItemSource::CrystalMimic
                    ) || (item.source == ItemSource::Chest && item.upgrade >= 3);
                    if !targeted {
                        continue;
                    }
                    let mut req = Requirement::any(catalog_item(item.item).kind);
                    req.item = Some(item.item);
                    req.weapon_category = item.item.weapon_category();
                    req.upgrade = UpgradeRequirement::Exact(item.upgrade);
                    if let Some(eff) = item.effect {
                        req.effect = EffectRequirement::OneOf(EffectSet::single(eff));
                    }
                    req.require_uncursed = !item.cursed;
                    req.source = Some(item.source);
                    assert!(
                        pp.floor_items
                            .iter()
                            .any(|cand| probed_item_could_match(&req, cand)),
                        "missed real item {item:?} seed={seed} trinket={trinket:?}"
                    );
                    n += 1;
                }
                n
            };

            let base0 = RunState::with_challenges_for_search(seed, ch);
            if let Some(p0) = depth0[usize::from(d)].as_ref() {
                verified += check(p0, &base0, &mut probe_pool);
            }
            if let Some(pm) = midrun[usize::from(d)].as_ref() {
                verified += check(pm, &run, &mut probe_pool);
            }
            alchemy |= summary.alchemy_available;
            if trinket.is_some()
                && rng.trinket.selected.is_none()
                && alchemy
                && lim.trinket_catalyst_dropped
            {
                rng.trinket = TrinketEffects::new(trinket, seed);
            }
            if matches!(d, 4 | 9 | 14) {
                saw_midrun_art |= run.generator.category(GeneratorCategory::Artifact).dropped > 0;
                midrun = artifact_probe::candidates_from(
                    &preview,
                    d + 1,
                    (d + 5).min(24),
                    &run,
                    lim,
                    &quests,
                    probe_mask,
                    false,
                );
            }
        }
    }
    assert!(saw_midrun_art && verified >= 150);
}
