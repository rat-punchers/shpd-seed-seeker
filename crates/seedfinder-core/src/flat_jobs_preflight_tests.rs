//! Differential parity tests for Stage-A `eval_preflight_batch_cpu` vs canonical preflight.

#![forbid(unsafe_code)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use crate::catalog::{ArmorEffect, Effect, ItemId, ItemKind, WeaponEffect};
use crate::challenges::Challenges;
use crate::feasibility::{QueryPlan, SeedPreflight};
use crate::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};
use crate::floor_filters::FloorRequirement;
use crate::generator::deck_sequence_from_category;
use crate::level_prelude::{Feeling, LimitedDrops, roll_feeling};
use crate::query::{
    ArcaneResinFilter, EffectRequirement, EffectSet, Requirement, SearchQuery, UpgradeRequirement,
};
use crate::quests::{ImpQuest, WandmakerQuestType};
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory, RunState};
use crate::trinkets::TrinketEffects;
use crate::vault_floor::vault_equipment_superset_preflight;

use super::eval_preflight_batch_cpu;

const START: i64 = 100_000;
const COUNT: u32 = 256;

fn header(challenges: Challenges, vault: bool) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader {
        start_seed: U64LoHi::from_i64(START),
        count: COUNT,
        challenges: u32::from(challenges.bits()),
        max_depth: 24,
        flags: u32::from(vault) * FlatSeedBatchHeader::FLAG_GENERATE_VAULT,
        _pad: [0; 2],
    }
}

fn base_query(max_depth: u8) -> SearchQuery {
    SearchQuery {
        auto_apply_trinket: false,
        arcane_resin: 0,
        arcane_resin_auto: false,
        arcane_resin_filter: ArcaneResinFilter::default(),
        requirements: Vec::new(),
        floor_requirements: Vec::new(),
        max_depth,
        challenges: Challenges::NONE,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    }
}

const fn bit_for(id: ItemId, base: ItemId) -> u32 {
    1_u32 << (id as usize - base as usize)
}

fn run_at(idx: u32) -> RunState {
    RunState::with_challenges(START + i64::from(idx), Challenges::NONE)
}

fn eval_ids(hdr: &FlatSeedBatchHeader, q: &FlatPreflightQuery) -> Vec<u32> {
    let mut got = Vec::new();
    let _ = eval_preflight_batch_cpu(hdr, q, &mut got);
    got
}

fn canonical_survivors(plan: &QueryPlan, check_feelings: bool) -> Vec<u32> {
    (0..COUNT)
        .filter(|&i| SeedPreflight::init(plan, &run_at(i), None, check_feelings).is_ok())
        .collect()
}

#[test]
fn preflight_unsatisfiable_and_run_state_roundtrip() {
    let hdr = header(Challenges::LEVEL_GENERATION, true);
    let unsat = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_UNSATISFIABLE,
        ..FlatPreflightQuery::default()
    };
    let mut survivors = vec![99, 100];
    assert!(eval_preflight_batch_cpu(&hdr, &unsat, &mut survivors).is_empty());
    assert!(survivors.is_empty());

    let pid = (ItemId::ParchmentScrap as usize - ItemId::RatSkull as usize) as u32;
    let pass = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_TRINKET_SELECTED_KNOWN,
        trinket_selected_id: pid,
        ..FlatPreflightQuery::default()
    };
    let states = hdr.eval_preflight_cpu(&pass, &mut survivors);
    assert_eq!((survivors.len(), states.len()), (256, 256));
    for (&idx, state) in survivors.iter().zip(&states).take(32) {
        let parts = state.to_parts().expect("valid FlatRunState");
        let seed = START + i64::from(idx);
        let exp = RunState::with_challenges(seed, Challenges::LEVEL_GENERATION);
        assert_eq!(parts.run.dungeon_seed, seed);
        assert!(parts.run.generate_vault && parts.run.challenges == exp.challenges);
        assert_eq!(parts.run.generator, exp.generator);
        let exp_tr = TrinketEffects::new(Some(ItemId::ParchmentScrap), seed);
        assert_eq!(parts.trinket.selected, exp_tr.selected);
        assert_eq!(parts.trinket.pack_state(), exp_tr.pack_state());
    }
}

#[test]
fn preflight_trinkets_and_feelings_match_seed_preflight_across_256_seeds() {
    type Q = FlatPreflightQuery;
    let hdr = header(Challenges::NONE, false);

    let mut req_tr = Requirement::any(ItemKind::Trinket);
    (req_tr.item, req_tr.trinket_transmutations) = (Some(ItemId::MimicTooth), 2);
    let mut sq = base_query(10);
    sq.requirements.push(req_tr);
    let q_tr = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_transmute_mask: bit_for(ItemId::MimicTooth, ItemId::RatSkull),
        trinket_transmute_limit: 2,
        ..FlatPreflightQuery::default()
    };
    let got = eval_ids(&hdr, &q_tr);
    assert_eq!(got, canonical_survivors(&QueryPlan::analyze(&sq), false));
    assert!(!got.is_empty() && got.len() < COUNT as usize);

    let any_mask =
        bit_for(ItemId::RatSkull, ItemId::RatSkull) | bit_for(ItemId::MimicTooth, ItemId::RatSkull);
    let q_any = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_TRINKET_MODE_ANY,
        trinket_offer_mask: any_mask,
        ..FlatPreflightQuery::default()
    };
    let exp_any: Vec<u32> = (0..COUNT)
        .filter(|&i| {
            let off = crate::trinkets::initial_offers_from_generator(&run_at(i).generator);
            off.contains(&ItemId::RatSkull) || off.contains(&ItemId::MimicTooth)
        })
        .collect();
    assert_eq!(eval_ids(&hdr, &q_any), exp_any);

    let mut sq_f = base_query(14);
    for (depth, feeling) in [(1, Feeling::None), (2, Feeling::Grass), (7, Feeling::Dark)] {
        sq_f.floor_requirements.push(FloorRequirement {
            depth,
            feeling: Some(feeling),
            rooms: Vec::new(),
            any_rooms: Vec::new(),
        });
    }
    let mut fbytes = [0_u8; 32];
    fbytes[1] = 1 << Feeling::None as u8;
    fbytes[2] = 1 << Feeling::Grass as u8;
    fbytes[7] = 1 << Feeling::Dark as u8;
    let q_feel = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_FEELINGS | Q::FLAG_FEELINGS_TRINKET_OVERRIDE,
        depth_bounds: [14, 0, 0, 0],
        floor_feeling_masks: core::array::from_fn(|i| {
            u32::from_le_bytes(fbytes[i * 4..i * 4 + 4].try_into().unwrap())
        }),
        ..FlatPreflightQuery::default()
    };
    let got_f = eval_ids(&hdr, &q_feel);
    assert_eq!(got_f, canonical_survivors(&QueryPlan::analyze(&sq_f), true));
    assert!(!got_f.is_empty() && got_f.len() < COUNT as usize);
}

#[test]
fn preflight_wandmaker_blacksmith_and_decks_match_canonical_across_256_seeds() {
    type Q = FlatPreflightQuery;
    let hdr = header(Challenges::NONE, false);

    for (variant, code, bs_dl) in [
        (WandmakerQuestType::CorpseDust, 1_u32, 12_u32),
        (WandmakerQuestType::ElementalEmbers, 2_u32, 13_u32),
        (WandmakerQuestType::Rotberry, 3_u32, 14_u32),
    ] {
        let mut sq = base_query(bs_dl as u8);
        (sq.wandmaker_quest, sq.require_blacksmith) = (Some(variant), true);
        let q = FlatPreflightQuery {
            flags: Q::FLAG_CHECK_WANDMAKER | Q::FLAG_CHECK_BLACKSMITH,
            quest_req_packed: code | (9 << 2) | (bs_dl << 8),
            ..FlatPreflightQuery::default()
        };
        let got = eval_ids(&hdr, &q);
        assert_eq!(got, canonical_survivors(&QueryPlan::analyze(&sq), false));
        assert!(!got.is_empty() && got.len() < COUNT as usize);
    }

    let q_decks = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_DECKS,
        artifact_req_mask: bit_for(ItemId::EtherealChains, ItemId::AlchemistsToolkit),
        ring_req_mask: bit_for(ItemId::RingHaste, ItemId::RingAccuracy),
        wand_req_mask: bit_for(ItemId::WandFireblast, ItemId::WandMagicMissile),
        depth_bounds: [0, 4, 5, 5],
        ..FlatPreflightQuery::default()
    };
    let got = eval_ids(&hdr, &q_decks);
    let expected: Vec<u32> = (0..COUNT)
        .filter(|&i| {
            let g = run_at(i).generator;
            let art = crate::artifacts::ArtifactDeck::capture_order(
                g.category(GeneratorCategory::Artifact),
            );
            let rings = deck_sequence_from_category(g.category(GeneratorCategory::Ring), 5);
            let wands = deck_sequence_from_category(g.category(GeneratorCategory::Wand), 5);
            art[..4.min(art.len())].contains(&ItemId::EtherealChains)
                && rings.contains(&Some(ItemId::RingHaste))
                && wands.contains(&Some(ItemId::WandFireblast))
        })
        .collect();
    assert_eq!(got, expected);
    assert!(!got.is_empty() && got.len() < COUNT as usize);
}

fn canonical_imp_depth(run: &RunState) -> u8 {
    use crate::regular_level::init_base_rooms_into as init_r;
    let mut st = DepthSeedStream::new(run.dungeon_seed);
    let (mut sp, mut sec) = (run.special_rooms.clone(), run.secret_rooms.clone());
    let (mut lim, mut rng) = (LimitedDrops::default(), RandomStack::with_base_seed(0));
    let (mut r, mut imp) = (Vec::new(), ImpQuest::default());
    for d in (1..=19_u8).filter(|d| d % 5 != 0) {
        rng.push(st.next_for_depth(u32::from(d)));
        lim.roll_for_floor(i32::from(d), &mut rng);
        let f = roll_feeling(i32::from(d), &mut rng);
        crate::builder::RegularLevelBuilder::skip_for_regular_level(&mut rng);
        let _ = init_r(
            &mut r,
            &mut sp,
            &mut sec,
            &mut lim,
            u32::from(d),
            f,
            &mut rng,
        );
        if (17..=19).contains(&d) && imp.begin_room_schedule(&mut rng, d) {
            rng.pop();
            return d;
        }
        rng.pop();
    }
    unreachable!("imp always spawns in 17..=19")
}

#[test]
fn preflight_vault_24_superset_matches_canonical_across_256_seeds() {
    use {ArmorEffect as A, ItemId as I, WeaponEffect as W};
    type Q = FlatPreflightQuery;
    let hdr = header(Challenges::NONE, true);
    let parch_id = (I::ParchmentScrap as usize - I::RatSkull as usize) as u32;
    let (mut s0_mask, mut s1_mask) = ([0_u32; 4], [0_u32; 4]);
    let t5 = [I::Greatsword, I::Glaive, I::WarHammer, I::Greataxe];
    for id in t5 {
        s0_mask[id as usize / 32] |= 1_u32 << (id as usize % 32);
    }
    s1_mask[I::PlateArmor as usize / 32] |= 1_u32 << (I::PlateArmor as usize % 32);

    let wpn_eff = (1_u32 << W::Grim as u8) | (1_u32 << W::Projecting as u8);
    let arm_eff = 1_u32 << A::Brimstone as u8;
    let mut req_plate = Requirement::any(ItemKind::Armor);
    req_plate.item = Some(I::PlateArmor);
    req_plate.upgrade = UpgradeRequirement::AtLeast(1);
    req_plate.effect = EffectRequirement::OneOf(EffectSet::single(Effect::Armor(A::Brimstone)));

    for (trinket, tid) in [(None, u32::MAX), (Some(I::ParchmentScrap), parch_id)] {
        let q = FlatPreflightQuery {
            flags: Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN,
            trinket_selected_id: tid,
            vault_slot_count: 2,
            vault_tier_min_upg: [
                u32::from_le_bytes([2 | (0x08 << 4), 19, 1, 0]),
                u32::from_le_bytes([1 | (0x0C << 4), 19, 1, 0]),
                0,
                0,
            ],
            vault_effect_mask: [wpn_eff, arm_eff],
            vault_slot_masks: [s0_mask, s1_mask, [0; 4], [0; 4]],
            ..FlatPreflightQuery::default()
        };
        let expected: Vec<u32> = (0..COUNT)
            .filter(|&i| {
                let seed = START + i64::from(i);
                let depth = canonical_imp_depth(&run_at(i));
                let fx = TrinketEffects::new(trinket, seed);
                let sup = vault_equipment_superset_preflight(seed, depth, &fx).unwrap();
                let s0 = sup.items.iter().any(|eq| {
                    let ok_ef = matches!(eq.effect, Some(Effect::Weapon(W::Grim | W::Projecting)));
                    t5.contains(&eq.item) && eq.upgrade >= 2 && ok_ef
                }) || (sup.refillable_tier_mask & 0x08) != 0;
                let s1 =
                    sup.maybe_matches(&req_plate, depth) || (sup.refillable_tier_mask & 0x0C) != 0;
                s0 && s1
            })
            .collect();
        assert_eq!(eval_ids(&hdr, &q), expected, "trinket={trinket:?}");
    }
}
