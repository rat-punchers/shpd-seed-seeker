//! Stage-A (`RunInit` + `SeedPreflight` + Vault-24 superset)
//! GPU vs 1T/MT CPU benchmark and live bit-exact parity verification.

use shpd_seedfinder_core::catalog::ItemId as I;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery as Q, FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_gpu::{GpuContext, GpuPreflightPipeline};

use crate::{median_ms, speedup};

const START_SEED: u64 = 1_000_000;
const FULL_FLAGS: u32 = 0x03FE & !Q::FLAG_FEELINGS_TRINKET_OVERRIDE;

fn batch_header(seeds: u32) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader {
        start_seed: U64LoHi::from_u64(START_SEED),
        count: seeds,
        challenges: 0,
        max_depth: 24,
        flags: FlatSeedBatchHeader::FLAG_GENERATE_VAULT,
        _pad: [0; 2],
    }
}

fn pack_slot(upg: u8, refill: u8, max_d: u8, sf: u8) -> u32 {
    u32::from_le_bytes([(upg & 0x0F) | ((refill & 0x0F) << 4), max_d, sf, 0])
}

fn item_mask(ids: &[I]) -> [u32; 4] {
    let mut m = [0_u32; 4];
    for &id in ids {
        m[id as usize / 32] |= 1_u32 << (id as usize % 32);
    }
    m
}

fn feeling_masks(entries: &[(usize, u8)]) -> [u32; 8] {
    let mut m = [0_u32; 8];
    for &(d, bits) in entries {
        m[d / 4] |= u32::from(bits) << ((d % 4) * 8);
    }
    m
}

fn pass1_query() -> Q {
    let mut q = Q {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_DECKS | Q::FLAG_CHECK_FEELINGS,
        ..Q::default()
    };
    q.trinket_offer_mask = 2;
    q.ring_req_mask = 1 << 6;
    q.floor_feeling_masks = feeling_masks(&[(2, 0x21)]);
    q.depth_bounds = [10, 0, 16, 0];
    q
}

fn full_vault24_query() -> Q {
    let mut q = Q {
        flags: FULL_FLAGS,
        ..Q::default()
    };
    q.trinket_selected_id = 1;
    q.trinket_offer_mask = 0x13;
    q.ring_req_mask = 1 << 6;
    q.floor_feeling_masks = feeling_masks(&[(2, 0x21)]);
    q.depth_bounds = [19, 0, 18, 0];
    q.quest_req_packed = 0x0E27;
    q.vault_slot_count = 1;
    q.vault_slot_masks[0] = item_mask(&[I::Greataxe, I::Glaive]);
    q.vault_tier_min_upg[0] = pack_slot(3, 0, 19, 1);
    q.vault_effect_mask[0] = 0x1_FFFF;
    q
}

fn eval_preflight_cpu_mt(header: &FlatSeedBatchHeader, query: &Q, threads: usize) -> Vec<u32> {
    if header.count == 0 {
        return Vec::new();
    }
    let workers = u32::try_from(threads.max(1)).unwrap_or(u32::MAX);
    let chunk = header.count.div_ceil(workers).max(1);
    let base_seed = header.start_seed.to_u64();

    let mut ranges = Vec::new();
    let mut off = 0_u32;
    while off < header.count {
        let len = (header.count - off).min(chunk);
        ranges.push((off, len));
        off += len;
    }

    std::thread::scope(|s| {
        let handles: Vec<_> = ranges
            .into_iter()
            .map(|(offset, count)| {
                let mut sub = *header;
                sub.start_seed = U64LoHi::from_u64(base_seed.wrapping_add(u64::from(offset)));
                sub.count = count;
                s.spawn(move || {
                    let mut surv = Vec::new();
                    let _ = sub.eval_preflight_cpu(query, &mut surv);
                    for idx in &mut surv {
                        *idx += offset;
                    }
                    surv
                })
            })
            .collect();
        let mut all_surv = Vec::new();
        for h in handles {
            all_surv.extend(h.join().expect("Stage A CPU worker panicked"));
        }
        all_surv
    })
}

fn count_u32_diffs(a: &[u32], b: &[u32]) -> usize {
    let common = a.len().min(b.len());
    let elem = a[..common]
        .iter()
        .zip(&b[..common])
        .filter(|(x, y)| x != y)
        .count();
    elem + a.len().abs_diff(b.len())
}

fn print_stage_a_row(
    label: &str,
    seeds: u32,
    gpu_ms: f64,
    single_ms: f64,
    parallel_ms: f64,
    survivors: usize,
    diffs: usize,
) {
    let m_seeds_s = (f64::from(seeds) / 1e6) / (gpu_ms * 1e-3);
    println!(
        "{label:<28} | {gpu_ms:7.2} | {m_seeds_s:9.2} | {single_ms:9.2} | {:6.1}x | {parallel_ms:9.2} | {:6.1}x | {survivors:9} | {diffs} diffs",
        speedup(single_ms, gpu_ms),
        speedup(parallel_ms, gpu_ms),
    );
}

pub(crate) fn run_stage_a(ctx: &GpuContext, seeds: u32, threads: usize) -> usize {
    let pipe = GpuPreflightPipeline::new(ctx, &ctx.luts).expect("Stage A pipeline compile failed");
    let header = batch_header(seeds);
    let cases = [
        ("trinket+deck+feeling", pass1_query()),
        ("full_stage_a+vault24", full_vault24_query()),
    ];

    println!("=== Stage A: Preflight & Vault-24 Superset ({seeds} seeds, MT={threads}T) ===");
    println!(
        "{:<28} | {:>7} | {:>9} | {:>9} | {:>7} | {:>9} | {:>7} | {:>9} | Parity",
        "Workload", "GPU ms", "M seeds/s", "1T CPU ms", "vs 1T", "MT CPU ms", "vs MT", "Survivors"
    );
    println!("{}", "-".repeat(118));

    let mut total_diffs = 0_usize;
    for (name, query) in cases {
        let mut ref_surv = Vec::new();
        let _ = header.eval_preflight_cpu(&query, &mut ref_surv);
        let mt_surv = eval_preflight_cpu_mt(&header, &query, threads);
        let gpu_surv = pipe
            .run_survivors(ctx, &header, &query)
            .expect("Stage A GPU dispatch failed");
        let diffs = count_u32_diffs(&gpu_surv, &ref_surv) + count_u32_diffs(&mt_surv, &ref_surv);
        total_diffs += diffs;

        let gpu_ms = median_ms(|| {
            pipe.run_survivors(ctx, &header, &query)
                .expect("Stage A GPU bench")
                .len()
        });
        let single_ms = median_ms(|| {
            let mut sv = Vec::new();
            let _ = header.eval_preflight_cpu(&query, &mut sv);
            sv.len()
        });
        let parallel_ms = median_ms(|| eval_preflight_cpu_mt(&header, &query, threads).len());

        print_stage_a_row(
            name,
            seeds,
            gpu_ms,
            single_ms,
            parallel_ms,
            ref_surv.len(),
            diffs,
        );
    }
    total_diffs
}
