//! Live GPU parity tests for Track 2 `preflight_fast.wgsl` speedups:
//! `feel_start` across all 4 regions, `FLAG_PREFLIGHT_FEELINGS_FIRST` toggled
//! ON/OFF, all 7 prefix-retry fallback seeds, and `lim == 4..=17` trinket paths.

use shpd_seedfinder_core::catalog::{ItemId as I, ItemKind};
use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery as Q, FlatSeedBatchHeader};
use shpd_seedfinder_core::floor_filters::FloorRequirement;
use shpd_seedfinder_core::level_prelude::Feeling;
use shpd_seedfinder_core::query::{
    ArcaneResinFilter, Requirement, SearchQuery, UpgradeRequirement,
};
use shpd_seedfinder_gpu::preflight::GpuPreflightPipeline;
use shpd_seedfinder_gpu::{GpuContext, require_gpu_env};

type GpuPair = (GpuContext, GpuPreflightPipeline);

fn hdr(start: u64, count: u32) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader::new(start, count, 0, 24, false)
}

fn feelings(entries: &[(usize, u8)]) -> [u32; 8] {
    entries.iter().fold([0_u32; 8], |mut m, &(d, bits)| {
        m[d / 4] |= u32::from(bits) << ((d % 4) * 8);
        m
    })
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

fn chk((ctx, pipe): &GpuPair, tag: &str, h: FlatSeedBatchHeader, q: Q) -> Vec<u32> {
    let mut cpu = Vec::new();
    let _ = h.eval_preflight_cpu(&q, &mut cpu);
    let gpu = pipe.run_survivors(ctx, &h, &q).expect(tag);
    assert_eq!(gpu, cpu, "{tag}: GPU/CPU survivor mismatch");
    gpu
}

fn probe_mask(seed_u64: u64, bits: u32, mut make_q: impl FnMut(u32) -> Q) -> u32 {
    let (h, mut out, mut mask) = (hdr(seed_u64, 1), Vec::new(), 0_u32);
    for b in 0..bits {
        if h.eval_preflight_cpu(&make_q(1_u32 << b), &mut out) == 1 {
            mask |= 1_u32 << b;
        }
    }
    mask
}

#[test]
fn gpu_feel_start_regions_and_feelings_first_parity() {
    let Some(gpu) = try_gpu() else { return };

    for (tag, entries, last) in [
        ("r0_d2_d4", &[(2_usize, 0x08_u8), (4, 0x04)][..], 4_u32),
        ("r1_d7_only", &[(7, 0x80)][..], 7),
        ("r2_d12_d14", &[(12, 0x80), (14, 0x20)][..], 14),
        ("r3_d17_dark", &[(17, 0x80)][..], 17),
        ("r4_d22_d24", &[(22, 0x40), (24, 0x05)][..], 24),
        ("unconstrained_tail", &[(16, 0x02)][..], 24),
    ] {
        for extra in [0_u32, Q::FLAG_FEELINGS_TRINKET_OVERRIDE] {
            let mut q = Q {
                flags: Q::FLAG_CHECK_FEELINGS | extra,
                floor_feeling_masks: feelings(entries),
                ..Q::default()
            };
            q.depth_bounds[0] = last;
            chk(&gpu, tag, hdr(1_000, 1024), q);
        }
    }

    let make_req = |kind, id, t| Requirement {
        item: Some(id),
        trinket_transmutations: t,
        ..Requirement::any(kind)
    };
    let mut rose = make_req(ItemKind::Artifact, I::DriedRose, 0);
    rose.max_depth = Some(9);
    let mut wealth = make_req(ItemKind::Ring, I::RingWealth, 0);
    wealth.upgrade = UpgradeRequirement::Exact(4);
    let row_q = SearchQuery {
        floor_requirements: vec![FloorRequirement {
            depth: 17,
            feeling: Some(Feeling::Dark),
            rooms: Vec::new(),
            any_rooms: Vec::new(),
        }],
        auto_apply_trinket: false,
        arcane_resin_filter: ArcaneResinFilter::default(),
        arcane_resin_auto: false,
        arcane_resin: 0,
        requirements: vec![
            wealth,
            rose,
            make_req(ItemKind::Trinket, I::DimensionalSundial, 1),
        ],
        max_depth: 24,
        challenges: Challenges::NONE,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    };
    let row_pf = QueryPlan::analyze(&row_q).compile_flat_preflight();
    assert_ne!(row_pf.flags & Q::FLAG_PREFLIGHT_FEELINGS_FIRST, 0);

    let mut four_pf = Q {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_FEELINGS,
        trinket_offer_mask: 0x000F,
        floor_feeling_masks: feelings(&[(4, 0x08), (7, 0x80)]),
        ..Q::default()
    };
    four_pf.depth_bounds[0] = 7;

    let mut two_dark = Q {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_FEELINGS | Q::FLAG_PREFLIGHT_FEELINGS_FIRST,
        trinket_offer_mask: 0x0100,
        floor_feeling_masks: feelings(&[(7, 0x80), (12, 0x80)]),
        ..Q::default()
    };
    two_dark.depth_bounds[0] = 12;

    for (tag, base_q) in [
        ("row", row_pf),
        ("four_tr", four_pf),
        ("two_dark", two_dark),
    ] {
        let q_on = Q {
            flags: base_q.flags | Q::FLAG_PREFLIGHT_FEELINGS_FIRST,
            ..base_q
        };
        let q_off = Q {
            flags: base_q.flags & !Q::FLAG_PREFLIGHT_FEELINGS_FIRST,
            ..base_q
        };
        let on = chk(&gpu, &format!("{tag}_ff_on"), hdr(20_000, 1024), q_on);
        let off = chk(&gpu, &format!("{tag}_ff_off"), hdr(20_000, 1024), q_off);
        assert_eq!(
            on, off,
            "{tag}: FLAG_PREFLIGHT_FEELINGS_FIRST changed result"
        );
    }
}

#[test]
fn gpu_retry_fallback_and_trinket_transmutation_paths_parity() {
    let Some(gpu) = try_gpu() else { return };

    // All 7 prefix-retry seeds: require exact 4 offers + 5th card + first art/ring/wand.
    let retry_seeds = [
        6_022_558_980_965_420_433_i64,
        -6_227_612_817_427_042_571,
        3_680_003_057_082_725_729,
        -240_873_716_263_099_442,
        -5_264_637_157_560_847_973,
        -3_879_573_583_733_306_857,
        -5_257_296_883_048_039_328,
    ];
    for (idx, seed) in retry_seeds.into_iter().enumerate() {
        let su = seed.cast_unsigned();
        let offer_mask = probe_mask(su, 17, |m| Q {
            flags: Q::FLAG_CHECK_TRINKETS,
            trinket_offer_mask: m,
            ..Q::default()
        });
        assert_eq!(offer_mask.count_ones(), 4);
        let top5 = probe_mask(su, 17, |m| Q {
            flags: Q::FLAG_CHECK_TRINKETS,
            trinket_transmute_mask: m,
            trinket_transmute_limit: 1,
            ..Q::default()
        });
        let card5 = top5 & !offer_mask;
        assert_eq!(card5.count_ones(), 1);
        let art0 = probe_mask(su, 11, |m| Q {
            flags: Q::FLAG_CHECK_DECKS,
            artifact_req_mask: m,
            depth_bounds: [0, 1, 0, 0],
            ..Q::default()
        });
        let ring0 = probe_mask(su, 12, |m| Q {
            flags: Q::FLAG_CHECK_DECKS,
            ring_req_mask: m,
            depth_bounds: [0, 0, 1, 0],
            ..Q::default()
        });
        let wand0 = probe_mask(su, 13, |m| Q {
            flags: Q::FLAG_CHECK_DECKS,
            wand_req_mask: m,
            depth_bounds: [0, 0, 0, 1],
            ..Q::default()
        });
        let q = Q {
            flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_DECKS,
            trinket_offer_mask: offer_mask,
            trinket_transmute_mask: card5,
            trinket_transmute_limit: 1,
            artifact_req_mask: art0,
            ring_req_mask: ring0,
            wand_req_mask: wand0,
            depth_bounds: [0, 1, 1, 1],
            ..Q::default()
        };
        let surv = chk(
            &gpu,
            &format!("retry_{idx}"),
            hdr(su.wrapping_sub(8), 17),
            q,
        );
        assert!(surv.contains(&8), "retry_{idx}: exact retry seed rejected");
    }

    // `lim == 4` and `lim in 5..=17` (t = 0, 1, 2, 5, 9, 12, 13) in ALL & ANY modes.
    for (tag, offer, trans, t, any) in [
        ("lim4_all", 0x0003, 0, 0, false),
        ("lim4_any", 0x000F, 0, 0, true),
        ("lim4_zero_t", 0x0001, 0x0002, 0, false),
        ("lim5_t1", 0, 0x0020, 1, false),
        ("lim6_mix_all", 0x0001, 0x0040, 2, false),
        ("lim9_mix_any", 0x0006, 0x0300, 5, true),
        ("lim13_t9", 0x0010, 0x1800, 9, false),
        ("lim16_t12", 0, 0x8000, 12, false),
        ("lim17_t13", 0x0001, 0x1_0000, 13, false),
    ] {
        let q = Q {
            flags: Q::FLAG_CHECK_TRINKETS | if any { Q::FLAG_TRINKET_MODE_ANY } else { 0 },
            trinket_offer_mask: offer,
            trinket_transmute_mask: trans,
            trinket_transmute_limit: t,
            ..Q::default()
        };
        chk(&gpu, tag, hdr(50_000, 1024), q);
    }
}
