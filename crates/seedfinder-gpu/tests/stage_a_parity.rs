//! Stage-A GPU preflight (`RunInit` + `SeedPreflight` + `Vault 24-Item Superset`)
//! headless baseline WGSL 1.0 validation & bit-exact live GPU parity tests.

use std::time::Instant;

use bytemuck::bytes_of;
use naga::TypeInner;
use shpd_seedfinder_core::catalog::ItemId as I;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery as Q, FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_gpu::preflight::{
    GpuPreflightPipeline, preflight_fast_bundle, preflight_indirect_bundle, preflight_pack_bundle,
    preflight_quests_bundle, run_init_preflight_bundle, vault_preflight_bundle,
};
use shpd_seedfinder_gpu::{GpuContext, require_gpu_env, validate_wgsl_source};

type GpuPair = (GpuContext, GpuPreflightPipeline);

const FULL_FLAGS: u32 = 0x03FE & !Q::FLAG_FEELINGS_TRINKET_OVERRIDE;

fn hdr(start: u64, count: u32, challenges: u32, vault: bool) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader {
        start_seed: U64LoHi::from_u64(start),
        count,
        challenges,
        max_depth: 24,
        flags: u32::from(vault) * FlatSeedBatchHeader::FLAG_GENERATE_VAULT,
        _pad: [0; 2],
    }
}

fn slot(upg: u8, refill: u8, max_d: u8, sf: u8) -> u32 {
    u32::from_le_bytes([(upg & 0x0F) | ((refill & 0x0F) << 4), max_d, sf, 0])
}

fn mask(ids: &[I]) -> [u32; 4] {
    ids.iter().fold([0_u32; 4], |mut m, &id| {
        m[id as usize / 32] |= 1_u32 << (id as usize % 32);
        m
    })
}

fn feelings(entries: &[(usize, u8)]) -> [u32; 8] {
    entries.iter().fold([0_u32; 8], |mut m, &(d, bits)| {
        m[d / 4] |= u32::from(bits) << ((d % 4) * 8);
        m
    })
}

fn qf(flags: u32) -> Q {
    Q {
        flags,
        ..Q::default()
    }
}

fn full_query(offer: u32, fm: [u32; 8], v_wep: [u32; 4]) -> Q {
    let mut q = qf(FULL_FLAGS);
    (q.trinket_selected_id, q.trinket_offer_mask, q.ring_req_mask) = (1, offer, 1 << 6);
    (q.floor_feeling_masks, q.depth_bounds, q.quest_req_packed) = (fm, [19, 0, 18, 0], 0x0E27);
    (q.vault_slot_count, q.vault_slot_masks[0]) = (1, v_wep);
    (q.vault_tier_min_upg[0], q.vault_effect_mask[0]) = (slot(3, 0, 19, 1), 0x1_FFFF);
    q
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

fn chk((ctx, pipe): &GpuPair, tag: &str, h: FlatSeedBatchHeader, q: Q) -> usize {
    let mut cpu_s = Vec::new();
    let cpu_st = h.eval_preflight_cpu(&q, &mut cpu_s);
    let gpu = pipe.run_preflight_batch(ctx, &h, &q).expect(tag);
    let fast = pipe
        .run_preflight_batch_with_options(ctx, &h, &q, false)
        .expect(tag);
    assert_eq!(gpu.survivors, cpu_s, "{tag}: survivor mismatch");
    assert_eq!(fast.survivors, cpu_s, "{tag}: fast survivor mismatch");
    assert!(fast.run_states.is_empty(), "{tag}: unexpected states");
    assert_eq!(gpu.run_states.len(), cpu_st.len(), "{tag}: state count");
    for (i, (g, c)) in gpu.run_states.iter().zip(&cpu_st).enumerate() {
        assert_eq!(bytes_of(g), bytes_of(c), "{tag}: diff #{i}");
    }
    cpu_s.len()
}

/// CI-safe headless test: validates all Stage-A WGSL bundles under baseline WGSL 1.0.
#[test]
fn stage_a_shaders_validate_baseline_wgsl_1_0() {
    assert_eq!(
        run_init_preflight_bundle().build(),
        preflight_fast_bundle().build()
    );
    for (name, bundle) in [
        ("preflight_fast", preflight_fast_bundle()),
        ("preflight_quests", preflight_quests_bundle()),
        ("vault_preflight", vault_preflight_bundle()),
        ("preflight_indirect", preflight_indirect_bundle()),
        ("preflight_pack", preflight_pack_bundle()),
    ] {
        let src = bundle.build();
        assert!(!src.contains("enable subgroups"), "{name}: subgroups");
        let m = validate_wgsl_source(&src).unwrap_or_else(|e| panic!("{name}:\n{e}"));
        if name == "preflight_fast" {
            assert!(!src.contains("array<u32, 19>"), "{name}: room-deck array");
            let has_19 = m.types.iter().any(|(_, ty)| {
                matches!(ty.inner, TypeInner::Array { size: naga::ArraySize::Constant(n), .. } if n.get() == 19)
            });
            assert!(!has_19, "{name}: 19-elem room array in naga IR");
        }
        if name == "preflight_quests" {
            let eps: Vec<&str> = m.entry_points.iter().map(|e| e.name.as_str()).collect();
            for ep in [
                "run_init_preflight_quests_direct",
                "run_init_preflight_quests_compact",
            ] {
                assert!(eps.contains(&ep), "{name}: missing {ep} in {eps:?}");
            }
        }
        let span = m.types.iter().find_map(|(_, ty)| {
            (ty.name.as_deref() == Some("PreflightParams")).then_some(match ty.inner {
                TypeInner::Struct { span, .. } => span,
                _ => 0,
            })
        });
        assert_eq!(span, Some(304), "{name}: PreflightParams std430 size");
    }
}

/// CI-safe headless test: verifies pure-`u32` IEEE-754 rounding & thresholds.
#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn stage_a_pure_u32_f32_rounding_is_bit_exact() {
    for sum in [2_u32, 3, 6, 9, 11, 12, 13, 14, 15, 17, 36, 39, 100] {
        for u in [0, 1, 2, 0x55_5555, 0x80_0000, 0xAA_AAAB, 0xFF_FFFF] {
            let p = u * sum;
            let r = if p < 0x0100_0000 {
                p
            } else {
                let s = 8 - p.leading_zeros();
                let (h, rem) = (1_u32 << (s - 1), p & ((1_u32 << s) - 1));
                ((p >> s) + u32::from(rem > h || (rem == h && ((p >> s) & 1) != 0))) << s
            };
            assert_eq!(r >> 24, ((u as f32 / 16_777_216.0) * sum as f32) as u32);
        }
    }
    let th = [(15_099_494_u32, 0.9_f32), (0x55_5556, 1.0 / 3.0)];
    for (t, f) in th.into_iter().chain([(0xAA_AAAB, 2.0 / 3.0)]) {
        assert!(((t - 1) as f32 / 16_777_216.0) < f && (t as f32 / 16_777_216.0) >= f);
    }
}

#[test]
fn stage_a_parity_all_filter_families() {
    let Some(gpu) = try_gpu() else { return };
    let run = |tag: &str, h, q| chk(&gpu, tag, h, q);

    // 1. Unsatisfiable, pass-through (1,024 FlatRunStates), i64::MAX edge seeds.
    assert_eq!(
        run("unsat", hdr(0, 256, 0, false), qf(Q::FLAG_UNSATISFIABLE)),
        0
    );
    let mut qp = qf(Q::FLAG_TRINKET_SELECTED_KNOWN);
    qp.trinket_selected_id = 1;
    assert_eq!(run("pass_1024", hdr(0, 1024, 0x15, true), qp), 1024);
    qp.trinket_selected_id = 16;
    let max_h = hdr((i64::MAX as u64) - 32, 64, 0xFFFF, false);
    assert_eq!(run("edge_max", max_h, qp), 64);

    // 2. Trinkets (ALL + ANY) & Decks (Artifact + Ring + Wand).
    let mut qt = qf(Q::FLAG_CHECK_TRINKETS);
    qt.trinket_offer_mask = 3;
    (qt.trinket_transmute_mask, qt.trinket_transmute_limit) = (32, 3);
    run("tr_all", hdr(100, 1024, 0, false), qt);
    qt.flags |= Q::FLAG_TRINKET_MODE_ANY;
    qt.trinket_offer_mask = 0x84;
    (qt.trinket_transmute_mask, qt.trinket_transmute_limit) = (0x1_1000, 13);
    run("tr_any", hdr(2000, 1024, 0, false), qt);
    let mut qd = qf(Q::FLAG_CHECK_DECKS);
    (qd.artifact_req_mask, qd.ring_req_mask, qd.wand_req_mask) = (0x401, 0x808, 0x1001);
    qd.depth_bounds = [0, 5, 10, 12];
    run("decks", hdr(5000, 1024, 0, false), qd);

    // 3. Feelings (strict & override, depths 1..=24) & Quests (Wandmaker + Blacksmith).
    let fm = feelings(&[(2, 0x23), (6, 0x8C), (19, 0x51), (24, 0x05)]);
    for (tag, extra) in [("feel", 0), ("feel_ovr", Q::FLAG_FEELINGS_TRINKET_OVERRIDE)] {
        let mut q = qf(Q::FLAG_CHECK_FEELINGS | extra);
        (q.floor_feeling_masks, q.depth_bounds[0]) = (fm, 24);
        run(tag, hdr(9000, 1024, 0, false), q);
    }
    for (v, wdl, bdl) in [(0, 7, 12), (1, 8, 13), (2, 9, 14), (3, 8, 12)] {
        let mut q = qf(Q::FLAG_CHECK_WANDMAKER | Q::FLAG_CHECK_BLACKSMITH);
        q.quest_req_packed = (v & 3) | (wdl << 2) | (bdl << 8);
        run(&format!("quests_v{v}"), hdr(12_000, 1024, 0, false), q);
    }

    // 4. Vault 24-item superset: melee, missile, armor, wand/ring, ParchmentScrap, refillable.
    let v_wep = mask(&[I::Shortsword, I::Sword, I::Greataxe, I::Glaive]);
    let v_mis = mask(&[I::FishingSpear, I::Tomahawk, I::HeavyBoomerang, I::Trident]);
    let v_arm = mask(&[I::LeatherArmor, I::MailArmor, I::ScaleArmor, I::PlateArmor]);
    let v_rw = mask(&[I::RingHaste, I::WandFireblast, I::WandLightning]);
    let mut v = qf(Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN);
    (v.trinket_selected_id, v.vault_slot_count) = (u32::MAX, 4);
    v.vault_slot_masks = [v_wep, v_mis, v_arm, v_rw];
    let t4 = [
        slot(2, 8, 19, 1),
        slot(1, 0, 19, 0),
        slot(2, 4, 19, 1),
        slot(1, 0, 19, 0),
    ];
    (v.vault_tier_min_upg, v.vault_effect_mask) = (t4, [0x1_FFFF, 0x1FFF]);
    let v4 = run("vault_4slot_none", hdr(40_000, 2048, 0, true), v);
    assert!(v4 > 0 && v4 < 2048);

    (v.trinket_selected_id, v.vault_slot_count) = (1, 2);
    v.vault_slot_masks = [v_arm, v_wep, [0; 4], [0; 4]];
    v.vault_tier_min_upg = [slot(3, 4, 18, 5), slot(3, 8, 18, 1), 0, 0];
    v.vault_effect_mask = [0x03FF, 0x00FF];
    run("vault_parchment", hdr(60_000, 2048, 0, true), v);

    (v.trinket_selected_id, v.vault_slot_count) = (u32::MAX, 1);
    v.vault_slot_masks[0] = mask(&[I::WornShortsword]);
    v.vault_tier_min_upg[0] = slot(9, 0xE, 19, 0);
    let rf = run("vault_refill_only", hdr(40_000, 2048, 0, true), v);
    assert!(rf > 0 && rf < 2048);

    v.flags = Q::FLAG_CHECK_VAULT_SUPERSET;
    assert_eq!(run("vault_unk_tr", hdr(40_000, 1024, 0, true), v), 1024);
    v.flags |= Q::FLAG_TRINKET_SELECTED_KNOWN | Q::FLAG_CHECK_TRINKETS;
    v.trinket_offer_mask = 0x1F;
    assert_eq!(run("vault_zero_p1", hdr(0, 256, 0, true), v), 0);

    // 5. Fast+Quest without vault (`OutputSlot::Quest`) & full combined (+Vault-24).
    let mut tq = qf(Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_WANDMAKER);
    (tq.trinket_offer_mask, tq.quest_req_packed) = (0x05, 2 | (8 << 2));
    run("trinket_wandmaker", hdr(80_000, 1024, 0, false), tq);
    let mut qu = qf(Q::FLAG_CHECK_WANDMAKER | Q::FLAG_CHECK_VAULT_SUPERSET);
    qu.quest_req_packed = 1 | (8 << 2);
    run("quest_vault_unk_tr", hdr(85_000, 1024, 0, true), qu);
    let fq = full_query(0x1B, fm, v_wep);
    run("full_combined", hdr(100_000, 2048, 0, true), fq);
}

#[test]
fn stage_a_65536_parity_and_throughput() {
    const N: u32 = 65_536;
    let Some((ctx, pipe)) = try_gpu() else { return };
    let (h, fm) = (hdr(1_000_000, N, 0, true), feelings(&[(2, 0x21)]));
    let full_q = full_query(0x13, fm, mask(&[I::Greataxe, I::Glaive]));
    let mut fast_q = qf(Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_DECKS | Q::FLAG_CHECK_FEELINGS);
    (fast_q.trinket_offer_mask, fast_q.ring_req_mask) = (2, 1 << 6);
    (fast_q.floor_feeling_masks, fast_q.depth_bounds) = (fm, [10, 0, 16, 0]);
    for _ in 0..3 {
        let _ = pipe.run_preflight_batch(&ctx, &h, &full_q).expect("warmup");
    }
    for (name, q) in [
        ("full_stage_a+vault24", full_q),
        ("trinket+deck+feeling", fast_q),
    ] {
        let (t_cpu, mut ref_surv) = (Instant::now(), Vec::new());
        let ref_st = h.eval_preflight_cpu(&q, &mut ref_surv);
        let cpu_ms = t_cpu.elapsed().as_secs_f64() * 1e3;
        let (mut f_ms, mut st_ms) = ([0.0_f64; 5], [0.0_f64; 5]);
        for i in 0..5 {
            let t0 = Instant::now();
            let g0 = pipe.run_preflight_batch_with_options(&ctx, &h, &q, false);
            f_ms[i] = t0.elapsed().as_secs_f64() * 1e3;
            let t1 = Instant::now();
            let g1 = pipe.run_preflight_batch(&ctx, &h, &q).expect(name);
            st_ms[i] = t1.elapsed().as_secs_f64() * 1e3;
            assert_eq!(g0.expect(name).survivors, ref_surv, "{name}: fast parity");
            assert_eq!(g1.survivors, ref_surv, "{name}: full parity");
            assert_eq!(g1.run_states.len(), ref_st.len());
            for (a, b) in g1.run_states.iter().zip(&ref_st) {
                assert_eq!(bytes_of(a), bytes_of(b), "{name}: state diff");
            }
        }
        f_ms.sort_by(f64::total_cmp);
        st_ms.sort_by(f64::total_cmp);
        let (gf, gs, nm) = (f_ms[2], st_ms[2], f64::from(N) / 1e6);
        let (rf, rs, rc) = (nm / (gf * 1e-3), nm / (gs * 1e-3), nm / (cpu_ms * 1e-3));
        let (dev, ns, sp) = (&ctx.info.adapter_name, ref_surv.len(), cpu_ms / gs);
        eprintln!(
            "[Stage A 65k | {name}] {dev} | surv={ns} | GPU(surv)={gf:.2}ms ({rf:.2}M/s) | GPU(+st)={gs:.2}ms ({rs:.2}M/s) | CPU(1T)={cpu_ms:.2}ms ({rc:.3}M/s) | {sp:.1}x"
        );
    }
}
