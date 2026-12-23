//! Live GPU compute parity smoke tests for `lcg48.wgsl`.
//!
//! Skips cleanly on headless CI without a GPU adapter unless `SEEDFINDER_REQUIRE_GPU=1`.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

mod gpu_test_util;

use gpu_test_util::{acquire_gpu_or_skip, dispatch, storage_bg, storage_bgl};
use shpd_seedfinder_core::flat_abi::U64LoHi;
use shpd_seedfinder_core::rng::{JavaRandom, RandomStack, scramble_seed, seed_for_depth};
use shpd_seedfinder_gpu::{WgslBundle, create_storage_init, create_storage_rw, read_back_slice};

const LCG_STEPS: usize = 10_000;
const TEST_KERNELS_WGSL: &str = include_str!("lcg48_test_kernels.wgsl");

fn verify_lcg_primitives(idx: usize, seed: i64, g: &[u32]) {
    let std_w = [
        16.0_f32, 8.0, 8.0, 4.0, 4.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    ];
    let conn_w = [0.0_f32, 0.0, 22.0, 3.0, 0.0, 0.0];
    let sc = U64LoHi::from_i64(scramble_seed(seed));
    assert_eq!((g[0], g[1]), (sc.lo, sc.hi), "mx3 idx={idx}");
    let (d1, d9, d19, v19) = (
        U64LoHi::from_i64(seed_for_depth(seed, 1, 0)),
        U64LoHi::from_i64(seed_for_depth(seed, 9, 0)),
        U64LoHi::from_i64(seed_for_depth(seed, 19, 0)),
        U64LoHi::from_i64(seed_for_depth(seed, 19, 1)),
    );
    assert_eq!(
        (g[2], g[3]),
        (d1.lo ^ d9.lo ^ d19.lo, d1.hi ^ d9.hi ^ d19.hi)
    );
    assert_eq!((g[4], g[5]), (v19.lo, v19.hi), "depth idx={idx}");

    let mut st = RandomStack::with_base_seed(0);
    st.push(seed);
    let b_acc = (1_i32..=64).fold(0_u32, |acc, b| {
        acc.wrapping_mul(131) ^ (st.int_bound(b) as u32).wrapping_add(b as u32)
    });
    assert_eq!(g[6], b_acc, "int_bound 1..=64 idx={idx}");
    let mix = (st.int_bound(100) as u32) ^ ((st.int_bound(1_073_741_825) as u32) << 1);
    assert_eq!(g[7], mix, "int_bound large idx={idx}");
    assert_eq!(g[8], st.int_range(-7, 13) as u32);
    assert_eq!(g[9], st.float().to_bits());
    let ch = ((st.chances(&std_w).unwrap() as u32) << 16) | (st.chances(&conn_w).unwrap() as u32);
    assert_eq!(g[10], ch, "chances_24bit idx={idx}");
    let x31 = (st.int() as u32) >> 1;
    assert_eq!(g[11], x31 % (3 + (idx as u32 % 61)), "fast_rem31 idx={idx}");
}

#[test]
fn gpu_lcg48_matches_cpu_bit_for_bit() {
    let Some(ctx) = acquire_gpu_or_skip() else {
        return;
    };
    let wgsl = WgslBundle::new()
        .with_lcg48()
        .with_entry(TEST_KERNELS_WGSL)
        .build();
    let io_layout = storage_bgl(&ctx.device, "lcg-bgl1", &[true, false, false]);
    let layouts = [&ctx.luts.bind_group_layout, &io_layout];
    let p_steps = ctx.create_compute_pipeline("lcg-steps", &wgsl, "test_lcg_10k_steps", &layouts);
    let p_prims = ctx.create_compute_pipeline("lcg-prims", &wgsl, "test_lcg_primitives", &layouts);

    let mut host_rng = JavaRandom::new(0x2026_1222);
    let mut seeds = vec![
        0_i64,
        1,
        -1,
        0xFFFF_FFFF_FFFF,
        0x1234_5678_9ABC_DEF0,
        i64::MIN,
        i64::MAX,
        42,
    ];
    seeds.extend((seeds.len()..1024).map(|_| host_rng.next_i64()));
    let seeds_pod: Vec<_> = seeds.iter().map(|&s| U64LoHi::from_i64(s)).collect();
    let seeds_buf = create_storage_init(&ctx.device, "seeds", &seeds_pod, true);
    let step_buf = create_storage_rw(&ctx.device, "steps", (LCG_STEPS * 4) as u64);
    let misc_buf = create_storage_rw(&ctx.device, "misc", (seeds.len() * 12 * 4) as u64);
    let io_group = storage_bg(
        &ctx.device,
        "lcg-bg1",
        &io_layout,
        &[&seeds_buf, &step_buf, &misc_buf],
    );

    dispatch(
        &ctx,
        &p_steps,
        &[(0, &ctx.luts.bind_group), (1, &io_group)],
        1,
    );
    let gpu_steps: Vec<u32> =
        read_back_slice(&ctx.device, &ctx.queue, &step_buf, LCG_STEPS).unwrap();
    let jump_errs: Vec<u32> = read_back_slice(&ctx.device, &ctx.queue, &misc_buf, 10).unwrap();
    assert_eq!(jump_errs, vec![0_u32; 10], "lcg_advance_n/pow2 mismatch");
    for (s_idx, &seed) in seeds[..5].iter().enumerate() {
        let mut cpu = JavaRandom::new(seed);
        for i in 0..2000 {
            let b32 = cpu.next_i32() as u32;
            assert_eq!(
                gpu_steps[s_idx * 2000 + i],
                b32 ^ ((b32 >> 8) << 3) ^ (b32 >> 1)
            );
        }
    }

    dispatch(
        &ctx,
        &p_prims,
        &[(0, &ctx.luts.bind_group), (1, &io_group)],
        (seeds.len() as u32).div_ceil(64),
    );
    let gpu_misc: Vec<u32> =
        read_back_slice(&ctx.device, &ctx.queue, &misc_buf, seeds.len() * 12).unwrap();
    for (idx, &seed) in seeds.iter().enumerate() {
        verify_lcg_primitives(idx, seed, &gpu_misc[idx * 12..(idx + 1) * 12]);
    }
    eprintln!(
        "lcg48 parity ({LCG_STEPS} steps + {} seeds on {}): 0 diffs (100% bit-exact)",
        seeds.len(),
        ctx.info.adapter_name
    );
}

#[test]
fn headless_lcg48_test_kernels_validate_baseline_wgsl_1_0() {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(TEST_KERNELS_WGSL)
        .validate()
        .expect("lcg48_test_kernels.wgsl must validate under baseline WGSL 1.0");
}
