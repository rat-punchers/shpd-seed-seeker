//! Live GPU parity tests for Stage-A inline-prefix / tail-copy survivor
//! readback, lazy pipeline/buffer allocation, and double-buffered
//! `GpuPreflightStream` overlap.

use bytemuck::bytes_of;
use shpd_seedfinder_core::catalog::ItemId as I;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery as Q, FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_gpu::{GpuContext, GpuPreflightPipeline, require_gpu_env};

fn try_gpu() -> Option<(GpuContext, GpuPreflightPipeline)> {
    let ctx = match GpuContext::try_new() {
        Ok(Some(c)) => c,
        Ok(None) if !require_gpu_env() => return None,
        Ok(None) => panic!("SEEDFINDER_REQUIRE_GPU=1 set but no GPU adapter found"),
        Err(e) => panic!("GPU init failed: {e}"),
    };
    let pipe = GpuPreflightPipeline::new(&ctx, &ctx.luts).expect("pipeline compile");
    Some((ctx, pipe))
}

fn hdr(start: u64, count: u32, vault: bool) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader {
        start_seed: U64LoHi::from_u64(start),
        count,
        challenges: 0,
        max_depth: 24,
        flags: u32::from(vault) * FlatSeedBatchHeader::FLAG_GENERATE_VAULT,
        _pad: [0; 2],
    }
}

fn pass_through_query() -> Q {
    let mut q = Q {
        flags: Q::FLAG_TRINKET_SELECTED_KNOWN,
        ..Q::default()
    };
    q.trinket_selected_id = 1;
    q
}

fn vault_pass_through_query() -> Q {
    // Pass 2 runs (`FLAG_CHECK_VAULT_SUPERSET | FLAG_TRINKET_SELECTED_KNOWN`)
    // with 0 slots so every seed survives Pass 2, exercising Pass 2 tail copy.
    let mut q = Q {
        flags: Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN,
        ..Q::default()
    };
    q.trinket_selected_id = u32::MAX;
    q.vault_slot_count = 0;
    q
}

fn mask(ids: &[I]) -> [u32; 4] {
    let mut m = [0_u32; 4];
    for &id in ids {
        m[id as usize / 32] |= 1_u32 << (id as usize % 32);
    }
    m
}

fn feelings(entries: &[(usize, u8)]) -> [u32; 8] {
    let mut m = [0_u32; 8];
    for &(d, bits) in entries {
        m[d / 4] |= u32::from(bits) << ((d % 4) * 8);
    }
    m
}

fn combined_vault_query() -> Q {
    let mut q = Q {
        flags: Q::FLAG_CHECK_TRINKETS
            | Q::FLAG_CHECK_DECKS
            | Q::FLAG_CHECK_FEELINGS
            | Q::FLAG_CHECK_WANDMAKER
            | Q::FLAG_CHECK_BLACKSMITH
            | Q::FLAG_CHECK_VAULT_SUPERSET
            | Q::FLAG_TRINKET_SELECTED_KNOWN,
        ..Q::default()
    };
    q.trinket_selected_id = 1;
    q.trinket_offer_mask = 0x1B;
    q.ring_req_mask = 1 << 6;
    q.floor_feeling_masks = feelings(&[(2, 0x23), (4, 0x15)]);
    q.depth_bounds = [19, 0, 18, 0];
    q.quest_req_packed = 0x0E27;
    q.vault_slot_count = 1;
    q.vault_slot_masks[0] = mask(&[I::Shortsword, I::Sword, I::Greataxe, I::Glaive]);
    q.vault_tier_min_upg[0] = u32::from_le_bytes([3, 19, 1, 0]);
    q.vault_effect_mask[0] = 0x1_FFFF;
    q
}

#[test]
fn stage_a_inline_and_tail_readback_boundary_parity() {
    let Some((ctx, pipe)) = try_gpu() else { return };
    let pass_q = pass_through_query();
    let unsat_q = Q {
        flags: Q::FLAG_UNSATISFIABLE,
        ..Q::default()
    };

    // Exercise 0, <4095, exact 4095 (inline cap), 4096 (1-word tail), and 8192
    // (multi-page staging growth) on Pass 1, plus 4600 on Pass 2.
    let cases = [
        ("zero", hdr(0, 256, false), unsat_q, 0),
        ("inline_1024", hdr(10, 1024, false), pass_q, 1024),
        ("inline_exact_4095", hdr(500, 4095, false), pass_q, 4095),
        ("tail_one_word_4096", hdr(5_000, 4096, false), pass_q, 4096),
        ("tail_grow_8192", hdr(20_000, 8192, false), pass_q, 8192),
        (
            "vault_pass2_tail_4600",
            hdr(40_000, 4600, true),
            vault_pass_through_query(),
            4600,
        ),
    ];
    for (tag, h, q, expected_len) in cases {
        let mut cpu_surv = Vec::new();
        let cpu_states = h.eval_preflight_cpu(&q, &mut cpu_surv);
        assert_eq!(cpu_surv.len(), expected_len, "{tag}: cpu len");

        let fast = pipe
            .run_preflight_batch_with_options(&ctx, &h, &q, false)
            .expect(tag);
        assert_eq!(fast.survivors, cpu_surv, "{tag}: fast survivors");
        assert!(fast.run_states.is_empty(), "{tag}: unexpected states");

        let full = pipe.run_preflight_batch(&ctx, &h, &q).expect(tag);
        assert_eq!(full.survivors, cpu_surv, "{tag}: full survivors");
        assert_eq!(full.run_states.len(), cpu_states.len(), "{tag}: state len");
        for (idx, (g, c)) in full.run_states.iter().zip(&cpu_states).enumerate() {
            assert_eq!(bytes_of(g), bytes_of(c), "{tag}: state diff #{idx}");
        }
    }
}

#[test]
fn stage_a_double_buffered_stream_parity_and_discard() {
    let Some((ctx, pipe)) = try_gpu() else { return };
    let pass_q = pass_through_query();
    let vault_q = combined_vault_query();
    pipe.warmup_for_query(&ctx, &vault_q)
        .expect("warmup_for_query");

    let mut feeling_quest_q = Q {
        flags: Q::FLAG_CHECK_FEELINGS | Q::FLAG_CHECK_WANDMAKER | Q::FLAG_CHECK_BLACKSMITH,
        ..Q::default()
    };
    feeling_quest_q.floor_feeling_masks = feelings(&[(2, 0x04), (4, 0x08)]);
    feeling_quest_q.depth_bounds[0] = 6;
    feeling_quest_q.quest_req_packed = 1 | (8 << 2) | (13 << 8);

    let mut trinket_deck_q = Q {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_DECKS | Q::FLAG_CHECK_FEELINGS,
        ..Q::default()
    };
    trinket_deck_q.trinket_offer_mask = 0x06;
    trinket_deck_q.ring_req_mask = 1 << 11;
    trinket_deck_q.floor_feeling_masks = feelings(&[(3, 0x10)]);
    trinket_deck_q.depth_bounds = [4, 0, 12, 0];

    let batches = [
        (
            "unsat_empty",
            hdr(0, 512, false),
            Q {
                flags: Q::FLAG_UNSATISFIABLE,
                ..Q::default()
            },
        ),
        ("trinket_deck_feel", hdr(1_000, 1024, false), trinket_deck_q),
        ("tail_4096", hdr(10_000, 4096, false), pass_q),
        ("feeling_quest", hdr(20_000, 1024, false), feeling_quest_q),
        ("tail_grow_8192", hdr(30_000, 8192, false), pass_q),
        ("combined_vault", hdr(100_000, 1024, true), vault_q),
    ];

    let mut stream = pipe.stream(&ctx);
    let mut iter = batches.into_iter();
    let first = iter.next().unwrap();
    let mut current = Some((first, stream.submit(&first.1, &first.2).expect(first.0)));

    while let Some(((tag, h, q), pending)) = current.take() {
        if let Some(next) = iter.next() {
            let next_pending = stream.submit(&next.1, &next.2).expect(next.0);
            current = Some((next, next_pending));
        }
        let gpu_surv = stream.finish(pending).expect(tag);
        let mut cpu_surv = Vec::new();
        let _ = h.eval_preflight_cpu(&q, &mut cpu_surv);
        assert_eq!(gpu_surv, cpu_surv, "{tag}: double-buffered stream mismatch");
    }

    // Verify slot exhaustion guard and clean discard/reuse.
    let h = hdr(50_000, 256, false);
    let p0 = stream.submit(&h, &trinket_deck_q).expect("slot 0");
    let p1 = stream.submit(&h, &trinket_deck_q).expect("slot 1");
    assert!(
        stream.submit(&h, &trinket_deck_q).is_err(),
        "3rd concurrent submit should fail while both slots are in flight"
    );
    stream.discard(p0).expect("discard slot 0");
    stream.discard(p1).expect("discard slot 1");

    let p2 = stream.submit(&h, &trinket_deck_q).expect("reuse slot 0");
    let reused = stream.finish(p2).expect("finish reused");
    let mut expected = Vec::new();
    let _ = h.eval_preflight_cpu(&trinket_deck_q, &mut expected);
    assert_eq!(reused, expected, "reused stream parity");
}
