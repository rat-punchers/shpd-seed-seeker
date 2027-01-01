use super::*;
use crate::catalog::ItemKind;
use crate::challenges::Challenges;
use crate::feasibility::QueryPlan;
use crate::flat_abi::FlatPreflightQuery as Q;
use crate::floor_filters::FloorRequirement;
use crate::level_prelude::Feeling;
use crate::query::{ArcaneResinFilter, Requirement, SearchQuery, UpgradeRequirement};
use crate::search::FloorGate;

fn req(id: ItemId, t: u8) -> Requirement {
    Requirement {
        item: Some(id),
        trinket_transmutations: t,
        ..Requirement::any(ItemKind::Trinket)
    }
}

#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
fn integer_offer_ranks_match_java_at_every_transition() {
    let max_bits = (1_u32 << 24) - 1;
    let mut round_ups_1_17 = 0_u32;
    for count in 1..=100_u32 {
        assert_eq!(offer_rank(0, count), 0);
        assert_eq!(
            offer_rank(max_bits, count),
            ((max_bits as f32 / 16_777_216.0) * count as f32) as u32
        );
        for rank in 1..=count {
            let boundary = (rank << 24) / count;
            for bits in boundary.saturating_sub(2)..=(boundary + 2).min(max_bits) {
                let expected = ((bits as f32 / 16_777_216.0) * count as f32) as u32;
                let got = offer_rank(bits, count);
                assert_eq!(got, expected, "count={count}, bits={bits}");
                if count <= 17 && got != ((bits * count) >> 24) {
                    round_ups_1_17 += 1;
                }
            }
        }
    }
    // Across count in 1..=17, exactly 13 inputs round up across an integer boundary.
    assert_eq!(round_ups_1_17, 13);
    // Counts 17, 16, 15, 13 need zero rounding correction.
    for count in [17_u32, 16, 15, 13] {
        for rank in 1..=count {
            let boundary = (rank << 24) / count;
            for bits in boundary.saturating_sub(2)..=(boundary + 2).min(max_bits) {
                let expected = ((bits as f32 / 16_777_216.0) * count as f32) as u32;
                assert_eq!((bits * count) >> 24, expected);
            }
        }
    }
}

#[test]
fn every_shuffle_can_force_a_java_retry_before_the_private_seed() {
    for (seed, draw) in [
        (6_022_558_980_965_420_433_i64, 1),
        (-6_227_612_817_427_042_571, 13),
        (3_680_003_057_082_725_729, 25),
        (-240_873_716_263_099_442, 37),
        (-5_264_637_157_560_847_973, 45),
        (-3_879_573_583_733_306_857, 59),
        (-5_257_296_883_048_039_328, 68),
    ] {
        let mut rng = JavaRandom::new(scramble_seed(seed + 1));
        rng.advance(draw);
        assert_eq!(rng.state(), LCG_MASK);
        rng.advance(PREFIX - draw);
        let actual = trinket_seed(seed);
        assert_ne!(actual, rng.next_i64(), "ignored retry at draw {draw}");
        let generator = RunState::new(seed).generator;
        assert_eq!(
            Some(actual),
            generator.category(GeneratorCategory::Trinket).seed
        );
    }
}

#[test]
fn fast_trinket_order_matches_canonical_draw_across_1024_seeds() {
    for i in 0..1024_u64 {
        let raw = if i == 0 {
            0
        } else if i == 1 {
            crate::seed::TOTAL_SEEDS - 1
        } else {
            (i * 3_355_211_884_971 + 17) % crate::seed::TOTAL_SEEDS
        };
        let seed = DungeonSeed::new(raw).expect("valid seed");
        let run = RunState::new(i64::try_from(raw).expect("fits i64"));
        let canonical = draw_order_from_generator::<17>(&run.generator);
        assert_eq!(super::super::trinket_order(seed), canonical, "seed {raw}");
        assert_eq!(
            super::super::order_from_generator(&run.generator),
            canonical,
            "generator seed {raw}"
        );
    }
}

#[test]
fn presets_smiths_rule_and_pre_post_init_parity() {
    let base_query = |requirements, floor_requirements| SearchQuery {
        floor_requirements,
        auto_apply_trinket: false,
        arcane_resin_filter: ArcaneResinFilter::default(),
        arcane_resin_auto: false,
        arcane_resin: 0,
        requirements,
        max_depth: 24,
        challenges: Challenges::NONE,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    };
    let floor = |depth, feeling| FloorRequirement {
        depth,
        feeling: Some(feeling),
        rooms: Vec::new(),
        any_rooms: Vec::new(),
    };

    // Ring of Wealth: t=1 DimensionalSundial + DriedRose<=9 + RingWealth+4 + Dark@17.
    let mut rose = Requirement::any(ItemKind::Artifact);
    rose.item = Some(ItemId::DriedRose);
    rose.max_depth = Some(9);
    let mut wealth = Requirement::any(ItemKind::Ring);
    wealth.item = Some(ItemId::RingWealth);
    wealth.upgrade = UpgradeRequirement::Exact(4);
    let row = base_query(
        vec![wealth, rose, req(ItemId::DimensionalSundial, 1)],
        vec![floor(17, Feeling::Dark)],
    );
    let row_plan = QueryPlan::analyze(&row);
    assert!(row_plan.feelings_first());
    assert_ne!(
        row_plan.compile_flat_preflight().flags & Q::FLAG_PREFLIGHT_FEELINGS_FIRST,
        0
    );

    // Four Trinkets: 4x t=0 + Grass@4 + Dark@7 -> trinkets first on both CPU and GPU.
    let four_tr = base_query(
        vec![
            req(ItemId::RatSkull, 0),
            req(ItemId::ParchmentScrap, 0),
            req(ItemId::MimicTooth, 0),
            req(ItemId::MossyClump, 0),
        ],
        vec![floor(4, Feeling::Grass), floor(7, Feeling::Dark)],
    );
    let four_plan = QueryPlan::analyze(&four_tr);
    assert!(!four_plan.feelings_first());
    assert_eq!(
        four_plan.compile_flat_preflight().flags & Q::FLAG_PREFLIGHT_FEELINGS_FIRST,
        0
    );

    // 2-Dark-floor + 1 trinket -> feelings first on both CPU and GPU.
    let two_dark = base_query(
        vec![req(ItemId::MimicTooth, 0)],
        vec![floor(7, Feeling::Dark), floor(12, Feeling::Dark)],
    );
    let two_dark_plan = QueryPlan::analyze(&two_dark);
    assert!(two_dark_plan.feelings_first());
    assert_ne!(
        two_dark_plan.compile_flat_preflight().flags & Q::FLAG_PREFLIGHT_FEELINGS_FIRST,
        0
    );

    // DISINTEGRATE: EyeOfNewt t=1 -> 5-draw fast path, no matching needed.
    let disint = base_query(vec![req(ItemId::EyeOfNewt, 1)], Vec::new());
    let disint_plan = QueryPlan::analyze(&disint);

    // Pre-init and post-init checks agree across 512 seeds for all three queries.
    for plan in [&row_plan, &four_plan, &disint_plan] {
        for seed in 0..512_i64 {
            let run = RunState::new(seed);
            assert_eq!(
                plan.continue_before_run_init(seed),
                plan.continue_after_run_init_trinkets_and_feelings(&run, true),
                "seed={seed}"
            );
            assert!(plan.continue_after_run_init_trinkets_and_feelings(&run, false));
        }
    }
}
