//! Live GPU parity tests for Stage-A 4-mode Pass 1 split routing, inline-prefix
//! / tail-copy survivor readback, inline vs deferred `FlatRunState` packing,
//! lazy pipeline/buffer allocation, and double-buffered `GpuPreflightStream`.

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
    // Pass 1B direct + Pass 2 (`QuestsDirect` + `run_vault`) with 0 slots so
    // every seed survives Pass 2, exercising Vault tail copy + deferred pack.
    let mut q = Q {
        flags: Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN,
        ..Q::default()
    };
    q.trinket_selected_id = u32::MAX;
    q.vault_slot_count = 0;
    q
}

fn quest_pass_through_query() -> Q {
    // Pass 1A (trinket masks=0 -> all pass) + Pass 1B compact (any Wandmaker by
    // depth 9 -> all pass) with no vault, exercising `OutputSlot::Quest` tail
    // copy and deferred `FlatRunState` packing.
    let mut q = Q {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_WANDMAKER,
        ..Q::default()
    };
    q.quest_req_packed = 9 << 2;
    q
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
    (q.trinket_selected_id, q.trinket_offer_mask, q.ring_req_mask) = (1, 0x1B, 1 << 6);
    (q.floor_feeling_masks, q.depth_bounds, q.quest_req_packed) =
        (feelings(&[(2, 0x23), (4, 0x15)]), [19, 0, 18, 0], 0x0E27);
    (q.vault_slot_count, q.vault_slot_masks[0]) =
        (1, mask(&[I::Shortsword, I::Sword, I::Greataxe, I::Glaive]));
    (q.vault_tier_min_upg[0], q.vault_effect_mask[0]) =
        (u32::from_le_bytes([3, 19, 1, 0]), 0x1_FFFF);
    q
}

fn trinket_wandmaker_query() -> Q {
    let mut q = Q {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_WANDMAKER,
        ..Q::default()
    };
    q.trinket_offer_mask = 0x03;
    q.quest_req_packed = 1 | (8 << 2);
    q
}

fn check_batch_parity(
    ctx: &GpuContext,
    pipe: &GpuPreflightPipeline,
    tag: &str,
    h: FlatSeedBatchHeader,
    q: Q,
    expected_len: Option<usize>,
) {
    let mut cpu_surv = Vec::new();
    let cpu_states = h.eval_preflight_cpu(&q, &mut cpu_surv);
    if let Some(exp) = expected_len {
        assert_eq!(cpu_surv.len(), exp, "{tag}: cpu len");
    }

    let fast = pipe
        .run_preflight_batch_with_options(ctx, &h, &q, false)
        .expect(tag);
    assert_eq!(fast.survivors, cpu_surv, "{tag}: fast survivors");
    assert!(fast.run_states.is_empty(), "{tag}: unexpected states");

    let full = pipe.run_preflight_batch(ctx, &h, &q).expect(tag);
    assert_eq!(full.survivors, cpu_surv, "{tag}: full survivors");
    assert_eq!(full.run_states.len(), cpu_states.len(), "{tag}: state len");
    for (idx, (g, c)) in full.run_states.iter().zip(&cpu_states).enumerate() {
        assert_eq!(bytes_of(g), bytes_of(c), "{tag}: state diff #{idx}");
    }
}

#[test]
fn stage_a_inline_and_tail_readback_boundary_parity() {
    let Some((ctx, pipe)) = try_gpu() else { return };
    let pass_q = pass_through_query();
    let unsat_q = Q {
        flags: Q::FLAG_UNSATISFIABLE,
        ..Q::default()
    };

    // Exercise 0, <4095, exact 4095, 4096 (1-word tail + inline pack cap),
    // 8192 (deferred pack + staging growth) on Pass1, plus Quest (inline &
    // deferred/tail) and Vault (deferred/tail) across all 3 OutputSlots.
    let cases = [
        ("zero", hdr(0, 256, false), unsat_q, Some(0)),
        ("inline_1024", hdr(10, 1024, false), pass_q, Some(1024)),
        (
            "inline_exact_4095",
            hdr(500, 4095, false),
            pass_q,
            Some(4095),
        ),
        (
            "tail_one_word_4096",
            hdr(5_000, 4096, false),
            pass_q,
            Some(4096),
        ),
        (
            "tail_grow_8192",
            hdr(20_000, 8192, false),
            pass_q,
            Some(8192),
        ),
        (
            "quest_inline_2048",
            hdr(25_000, 2048, false),
            trinket_wandmaker_query(),
            None,
        ),
        (
            "quest_tail_deferred_4600",
            hdr(30_000, 4600, false),
            quest_pass_through_query(),
            Some(4600),
        ),
        (
            "vault_pass2_tail_4600",
            hdr(40_000, 4600, true),
            vault_pass_through_query(),
            Some(4600),
        ),
        (
            "combined_vault_deferred_5000",
            hdr(45_000, 5000, true),
            combined_vault_query(),
            None,
        ),
    ];
    for (tag, h, q, expected_len) in cases {
        check_batch_parity(&ctx, &pipe, tag, h, q, expected_len);
    }
}

#[test]
fn stage_a_double_buffered_stream_parity_and_discard() {
    let Some((ctx, pipe)) = try_gpu() else { return };
    let pass_q = pass_through_query();
    let vault_q = combined_vault_query();
    let quest_only_q = Q {
        flags: Q::FLAG_CHECK_WANDMAKER | Q::FLAG_CHECK_BLACKSMITH,
        quest_req_packed: 2 | (8 << 2) | (13 << 8),
        ..Q::default()
    };
    let mut vault_only_q = Q {
        flags: Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN,
        trinket_selected_id: u32::MAX,
        vault_slot_count: 1,
        ..Q::default()
    };
    vault_only_q.vault_slot_masks[0] = mask(&[I::Greataxe, I::Glaive, I::PlateArmor]);
    vault_only_q.vault_tier_min_upg[0] = u32::from_le_bytes([2, 19, 0, 0]);
    let tw_q = trinket_wandmaker_query();

    // Verify per-mode warmup_for_query on fresh lazy pipeline instances.
    for q in [pass_q, quest_only_q, vault_only_q, tw_q, vault_q] {
        let fresh = GpuPreflightPipeline::new(&ctx, &ctx.luts).expect("fresh pipe");
        fresh.warmup_for_query(&ctx, &q).expect("warmup_for_query");
    }
    pipe.warmup_for_query(&ctx, &vault_q).expect("warmup");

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
        ("quest_direct", hdr(4_000, 1024, false), quest_only_q),
        ("vault_direct", hdr(7_000, 1024, true), vault_only_q),
        ("tail_4096", hdr(10_000, 4096, false), pass_q),
        ("trinket_wandmaker", hdr(16_000, 1024, false), tw_q),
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
