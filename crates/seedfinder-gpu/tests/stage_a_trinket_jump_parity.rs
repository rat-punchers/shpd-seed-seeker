//! Stage-A direct trinket-offer jump, `JUMP_92` deck skip, exact retry fallback,
//! and `feeling_start` region-skip GPU/CPU parity tests.

use shpd_seedfinder_core::catalog::{ItemId as I, item};
use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery as Q, FlatSeedBatchHeader};
use shpd_seedfinder_core::floor_filters::FloorRequirement;
use shpd_seedfinder_core::level_prelude::Feeling as F;
use shpd_seedfinder_core::query::{ArcaneResinFilter, Requirement, SearchQuery};
use shpd_seedfinder_core::rng::{JavaRandom, scramble_seed};
use shpd_seedfinder_core::run::{GeneratorCategory as Cat, RunState};
use shpd_seedfinder_gpu::preflight::{GpuPreflightPipeline, preflight_fast_bundle};
use shpd_seedfinder_gpu::{GpuContext, require_gpu_env, validate_wgsl_source};

type GpuPair = (GpuContext, GpuPreflightPipeline);

/// All 7 exact retry seeds from `seedfinder-core/src/trinkets/offers.rs`:
/// each hits state `2^48 - 1` at the named draw, forcing a Java rejection retry.
const RETRY_SEEDS: [(i64, u64); 7] = [
    (6_022_558_980_965_420_433_i64, 1),
    (-6_227_612_817_427_042_571, 13),
    (3_680_003_057_082_725_729, 25),
    (-240_873_716_263_099_442, 37),
    (-5_264_637_157_560_847_973, 45),
    (-3_879_573_583_733_306_857, 59),
    (-5_257_296_883_048_039_328, 68),
];

fn hdr(start: u64, count: u32) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader::new(start, count, 0, 24, false)
}

fn try_gpu() -> Option<GpuPair> {
    let ctx = match GpuContext::try_new() {
        Ok(Some(c)) => c,
        Ok(None) if !require_gpu_env() => return None,
        Ok(None) => panic!("SEEDFINDER_REQUIRE_GPU=1 set but no GPU adapter found"),
        Err(e) => panic!("GPU init failed: {e}"),
    };
    let pipe = GpuPreflightPipeline::new(&ctx, &ctx.luts).expect("pipeline compile");
    Some((ctx, pipe))
}

fn parity((ctx, pipe): &GpuPair, tag: &str, h: FlatSeedBatchHeader, q: Q) -> Vec<u32> {
    let mut cpu = Vec::new();
    let _ = h.eval_preflight_cpu(&q, &mut cpu);
    let gpu = pipe.run_survivors(ctx, &h, &q).expect(tag);
    assert_eq!(gpu, cpu, "{tag}: GPU/CPU survivor mismatch");
    gpu
}

fn item_req(id: I) -> Requirement {
    let mut r = Requirement::any(item(id).kind);
    r.item = Some(id);
    r
}

fn reqs(ids: &[I]) -> Vec<Requirement> {
    ids.iter().copied().map(item_req).collect()
}

fn plan_q(max_depth: u8, requirements: Vec<Requirement>, floors: &[(u8, F)]) -> Q {
    let floor_requirements = floors
        .iter()
        .map(|&(depth, feeling)| FloorRequirement {
            depth,
            feeling: Some(feeling),
            rooms: Vec::new(),
            any_rooms: Vec::new(),
        })
        .collect();
    let sq = SearchQuery {
        floor_requirements,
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
    };
    QueryPlan::analyze(&sq).compile_flat_preflight()
}

#[allow(clippy::cast_precision_loss)]
fn trinket_order_from_seed(trinket_seed: i64) -> [u32; 17] {
    let mut rng = JavaRandom::new(scramble_seed(trinket_seed));
    let mut weights = [1.0_f32; 17];
    std::array::from_fn(|_| {
        let val = rng.next_f32() * weights.iter().sum::<f32>();
        let _ = rng.next_i32();
        let mut acc = 0.0_f32;
        let idx = weights
            .iter()
            .position(|&w| {
                acc += w;
                val < acc
            })
            .expect("positive weight");
        weights[idx] = 0.0;
        u32::try_from(idx).expect("fits u32")
    })
}

fn wrong_jumped_trinket_seed(dungeon_seed: i64) -> i64 {
    let mut rng = JavaRandom::new(scramble_seed(dungeon_seed.wrapping_add(1)));
    for _ in 0..70 {
        let _ = rng.next_i32();
    }
    rng.next_i64()
}

fn first_deck_bit(seed: u64, kind: u8, n_bits: u32) -> u32 {
    let (h, mut out) = (hdr(seed, 1), Vec::new());
    for b in 0..n_bits {
        let mut q = Q {
            flags: Q::FLAG_CHECK_DECKS,
            depth_bounds: [0, 1, 1, 1],
            ..Q::default()
        };
        match kind {
            0 => q.artifact_req_mask = 1 << b,
            1 => q.ring_req_mask = 1 << b,
            _ => q.wand_req_mask = 1 << b,
        }
        if h.eval_preflight_cpu(&q, &mut out) == 1 {
            return b;
        }
    }
    panic!("no matching first deck bit for kind={kind}");
}

/// CI-safe headless validation of the updated Pass 1A WGSL bundle.
#[test]
fn preflight_fast_trinket_jump_wgsl_validates_baseline_1_0() {
    let src = preflight_fast_bundle().build();
    assert!(!src.contains("skip_shuffle_list"), "dead shuffle helper");
    assert!(src.contains("trinket_retry_jumps"), "missing retry LUT");
    assert!(src.contains("limited_for_region"), "missing region skip");
    validate_wgsl_source(&src).expect("preflight_fast must validate baseline WGSL 1.0");
}

/// Live GPU/CPU parity across all 7 exact retry seeds embedded at lane 32 of
/// 64-seed batches (true/wrong offers, `JUMP_92` decks, ALL/ANY transmutations).
#[test]
fn stage_a_parity_exact_retry_seeds() {
    let Some(gpu) = try_gpu() else { return };
    for (seed, draw) in RETRY_SEEDS {
        let seed_u64 = seed.cast_unsigned();
        let batch = hdr(seed_u64.wrapping_sub(32), 64);
        let lane = |tag: &str, q: Q, exp: bool| {
            let s = parity(&gpu, tag, batch, q);
            assert_eq!(s.contains(&32), exp, "{tag}: lane 32 expected={exp}");
        };
        let true_seed = RunState::new(seed).generator.category(Cat::Trinket).seed;
        let true_seed = true_seed.expect("valid trinket seed");
        let wrong_seed = wrong_jumped_trinket_seed(seed);
        assert_ne!(true_seed, wrong_seed, "draw {draw}: retry must shift seed");

        let true_ord = trinket_order_from_seed(true_seed);
        let wrong_ord = trinket_order_from_seed(wrong_seed);
        let true_mask = true_ord[..4].iter().fold(0_u32, |m, &c| m | (1 << c));
        let wrong_mask = wrong_ord[..4].iter().fold(0_u32, |m, &c| m | (1 << c));
        assert_ne!(true_mask, wrong_mask, "draw {draw}: offer masks collided");

        // 1 & 2. True 4-offer mask survives; wrong jumped 4-offer mask rejected.
        let mut q = Q {
            flags: Q::FLAG_CHECK_TRINKETS,
            trinket_offer_mask: true_mask,
            ..Q::default()
        };
        lane(&format!("r{draw}_true"), q, true);
        q.trinket_offer_mask = wrong_mask;
        lane(&format!("r{draw}_wrong"), q, false);

        // 3. DECKS without TRINKETS (JUMP_92 fast path + retry fallback + 22).
        let (a0, r0, w0) = (
            first_deck_bit(seed_u64, 0, 11),
            first_deck_bit(seed_u64, 1, 12),
            first_deck_bit(seed_u64, 2, 13),
        );
        let mut qd = Q {
            flags: Q::FLAG_CHECK_DECKS,
            artifact_req_mask: 1 << a0,
            ring_req_mask: 1 << r0,
            wand_req_mask: 1 << w0,
            depth_bounds: [0, 1, 1, 1],
            ..Q::default()
        };
        lane(&format!("r{draw}_dk_hit"), qd, true);
        qd.ring_req_mask = 1 << ((r0 + 1) % 12);
        lane(&format!("r{draw}_dk_miss"), qd, false);

        // 4. Transmutation tail (limits 1, 2, 3, 13; ALL and ANY modes).
        for lim in [1_u32, 2, 3, 13] {
            let hit = true_ord[3 + lim as usize];
            let miss = true_ord[(4 + lim as usize).min(16)];
            let mut qt = Q {
                flags: Q::FLAG_CHECK_TRINKETS,
                trinket_offer_mask: 1 << true_ord[0],
                trinket_transmute_mask: 1 << hit,
                trinket_transmute_limit: lim,
                ..Q::default()
            };
            lane(&format!("r{draw}_all_l{lim}_h"), qt, true);
            if lim < 13 {
                qt.trinket_transmute_mask = 1 << miss;
                lane(&format!("r{draw}_all_l{lim}_m"), qt, false);
            }
            qt.flags |= Q::FLAG_TRINKET_MODE_ANY;
            qt.trinket_offer_mask = (1 << true_ord[0]) | (1 << true_ord[16]);
            qt.trinket_transmute_mask = (1 << hit) | (1 << true_ord[16]);
            lane(&format!("r{draw}_any_l{lim}_h"), qt, true);
            if lim < 12 {
                qt.trinket_transmute_mask = (1 << miss) | (1 << true_ord[16]);
                lane(&format!("r{draw}_any_l{lim}_m"), qt, false);
            }
        }
    }
}

/// Live GPU/CPU parity on 4,096-seed batches compiled from `QueryPlan` covering
/// trinket jumps, `JUMP_92` decks, and `feeling_start` across every region.
#[test]
fn stage_a_parity_4096_trinket_jump_decks_and_region_feelings() {
    const TR_DK: u32 = Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_DECKS;
    let Some(gpu) = try_gpu() else { return };
    let batch = hdr(100_000, 4096);
    let run = |tag: &str, q: Q| parity(&gpu, tag, batch, q);
    let p4 = |ids: &[I]| plan_q(4, reqs(ids), &[]);
    let p1 = |ids: &[I]| plan_q(1, reqs(ids), &[]);

    // 1. Trinkets: 4, 1, 2 trinkets, transmute-only, TRINKET_MODE_ANY.
    let q4 = p4(&[I::RatSkull, I::ParchmentScrap, I::MimicTooth, I::MossyClump]);
    assert_eq!(q4.trinket_offer_mask.count_ones(), 4);
    run("trinket_4", q4);
    assert!(!run("trinket_1", p4(&[I::MimicTooth])).is_empty());
    assert!(!run("trinket_2", p4(&[I::RatSkull, I::EyeOfNewt])).is_empty());

    let mut tr_only = item_req(I::WondrousResin);
    tr_only.trinket_transmutations = 2;
    let q_to = plan_q(4, vec![tr_only], &[]);
    assert!(q_to.trinket_offer_mask == 0 && q_to.trinket_transmute_mask != 0);
    assert!(!run("trinket_trans_only", q_to).is_empty());

    let (mut a, mut b) = (item_req(I::PetrifiedSeed), item_req(I::CrackedSpyglass));
    (a.alternative_group, b.alternative_group) = (Some(1), Some(1));
    let q_any = plan_q(4, vec![a, b], &[]);
    assert_ne!(q_any.flags & Q::FLAG_TRINKET_MODE_ANY, 0);
    assert!(!run("trinket_any_offer", q_any).is_empty());

    // 2. Early deck without trinkets (JUMP_92) and early deck WITH trinkets.
    let q_dk = p1(&[I::RingWealth, I::WandRegrowth, I::ChaliceOfBlood]);
    assert_eq!(q_dk.flags & TR_DK, Q::FLAG_CHECK_DECKS);
    run("decks_only_jump92", q_dk);

    let q_both = p1(&[I::MimicTooth, I::RingWealth, I::ChaliceOfBlood]);
    assert_eq!(q_both.flags & TR_DK, TR_DK);
    run("trinket_and_decks", q_both);

    // 3. Deep feelings in every region (strict & trinket-override).
    let regions: [(&str, &[(u8, F)]); 5] = [
        ("sewers_2_4", &[(2, F::Grass), (4, F::Water)]),
        ("prison_6_9", &[(6, F::Dark), (9, F::Chasm)]),
        ("caves_11_14", &[(11, F::Traps), (14, F::Secrets)]),
        ("metro_17", &[(17, F::Large)]),
        ("halls_22_24", &[(22, F::Water), (24, F::Dark)]),
    ];
    for (name, fls) in regions {
        let mut q = plan_q(24, vec![], fls);
        assert_eq!(q.flags, Q::FLAG_CHECK_FEELINGS, "{name}: feelings-only");
        run(&format!("feel_{name}_strict"), q);
        q.flags |= Q::FLAG_FEELINGS_TRINKET_OVERRIDE;
        run(&format!("feel_{name}_override"), q);

        let mut mossy = item_req(I::MossyClump);
        mossy.select_trinket = true;
        let q_m = plan_q(24, vec![mossy], fls);
        assert_ne!(q_m.flags & Q::FLAG_FEELINGS_TRINKET_OVERRIDE, 0);
        run(&format!("feel_{name}_mossy_plan"), q_m);
    }
}
