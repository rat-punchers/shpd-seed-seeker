//! Live GPU compute parity smoke tests for `lcg48.wgsl` and `df64.wgsl`.
//!
//! Skips cleanly on headless CI without a GPU adapter unless `SEEDFINDER_REQUIRE_GPU=1`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

mod gpu_test_util;

use core::f64::consts::FRAC_PI_2;

use gpu_test_util::{acquire_gpu_or_skip, dispatch, storage_bg, storage_bgl};
use shpd_seedfinder_core::flat_abi::U64LoHi;
use shpd_seedfinder_core::java_math::round_f64;
use shpd_seedfinder_core::rng::{JavaRandom, RandomStack, scramble_seed, seed_for_depth};
use shpd_seedfinder_gpu::{WgslBundle, create_storage_init, create_storage_rw, read_back_slice};

const ANGLE_FACTOR: f64 = 180.0 / core::f64::consts::PI;
const DF64_CASES: usize = 10_000;
const LCG_STEPS: usize = 10_000;
const TEST_KERNELS_WGSL: &str = include_str!("lcg_df64_test_kernels.wgsl");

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
        .with_df64()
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

fn verify_df64_outputs(inputs: &[f32], out: &[u32]) -> (usize, usize, usize) {
    let (mut fb_c, mut fb_t, mut fb_a) = (0_usize, 0_usize, 0_usize);
    for i in 0..DF64_CASES {
        let (inp, o) = (&inputs[i * 12..(i + 1) * 12], &out[i * 6..(i + 1) * 6]);
        if o[1] != 0 {
            fb_c += 1;
        } else {
            let p = inp[0] + inp[2];
            let linear = (1.0_f32 - inp[1]) * p;
            let (x, d) = (f64::from(p), (inp[3] as i32) * 2);
            let eq = 4.0_f64.powf(f64::from(d)) * ((x % 0.5) - 0.25).powf(f64::from(d + 1))
                + 0.25
                + 0.5 * (2.0 * x).floor();
            let exp = 360.0_f32
                * ((f64::from(inp[1]) * eq + f64::from(linear) - f64::from(inp[2])) as f32);
            assert_eq!(o[0], exp.to_bits(), "unguarded curve diff at i={i}");
        }
        if o[3] != 0 {
            fb_t += 1;
        } else {
            let slope = (f64::from(inp[4]) / ANGLE_FACTOR + FRAC_PI_2).tan();
            let intercept = f64::from(inp[6]) - slope * f64::from(inp[5]);
            let val = if slope.abs() >= 1.0 {
                (f64::from(inp[7]) - intercept) / slope
            } else {
                slope * f64::from(inp[7]) + intercept
            };
            assert_eq!(
                o[2] as i32,
                round_f64(val) as i32,
                "unguarded tan diff at i={i}"
            );
        }
        if o[5] != 0 {
            fb_a += 1;
        } else {
            let slope = f64::from((inp[11] - inp[9]) / (inp[10] - inp[8]));
            let mut exp = (ANGLE_FACTOR * (slope.atan() + FRAC_PI_2)) as f32;
            if inp[8] > inp[10] {
                exp -= 180.0;
            }
            assert_eq!(o[4], exp.to_bits(), "unguarded atan diff at i={i}");
        }
    }
    (fb_c, fb_t, fb_a)
}

#[test]
fn gpu_df64_matches_f64_zero_unguarded_mismatches() {
    let Some(ctx) = acquire_gpu_or_skip() else {
        return;
    };
    let wgsl = WgslBundle::new()
        .with_lcg48()
        .with_df64()
        .with_entry(TEST_KERNELS_WGSL)
        .build();
    let empty_layout = storage_bgl(&ctx.device, "empty-bgl1", &[]);
    let df64_layout = storage_bgl(&ctx.device, "df64-bgl2", &[true, false]);
    let pipe = ctx.create_compute_pipeline(
        "df64-10k",
        &wgsl,
        "test_df64_10k",
        &[&ctx.luts.bind_group_layout, &empty_layout, &df64_layout],
    );

    let mut rng = JavaRandom::new(0x5EED_DF64);
    let mut inputs = Vec::with_capacity(DF64_CASES * 12);
    for i in 0..DF64_CASES {
        let exp = if i % 10 == 0 {
            1.0
        } else if i % 17 == 0 {
            0.0
        } else {
            2.0
        };
        let ang = [0.0, 45.0, 90.0, 180.0]
            .get(i)
            .copied()
            .unwrap_or_else(|| rng.next_f32() * 360.0);
        let (f0, f1, f2) = (
            (rng.next_f32() - 0.5) * 200.0,
            (rng.next_f32() - 0.5) * 200.0,
            (rng.next_f32() - 0.5) * 200.0,
        );
        let h: [f32; 4] =
            core::array::from_fn(|_| f32::from(rng.next_i32_bound(401) as i16 - 200) * 0.5);
        inputs.extend_from_slice(&[
            rng.next_f32(),
            0.1 + 0.9 * rng.next_f32(),
            rng.next_f32(),
            exp,
            ang,
            f0,
            f1,
            f2,
            h[0],
            h[1],
            h[2],
            h[3],
        ]);
    }
    let in_buf = create_storage_init(&ctx.device, "df64-in", &inputs, true);
    let out_buf = create_storage_rw(&ctx.device, "df64-out", (DF64_CASES * 6 * 4) as u64);
    let empty_group = storage_bg(&ctx.device, "empty-bg1", &empty_layout, &[]);
    let df64_group = storage_bg(&ctx.device, "df64-bg2", &df64_layout, &[&in_buf, &out_buf]);
    dispatch(
        &ctx,
        &pipe,
        &[
            (0, &ctx.luts.bind_group),
            (1, &empty_group),
            (2, &df64_group),
        ],
        (DF64_CASES as u32).div_ceil(64),
    );
    let out: Vec<u32> = read_back_slice(&ctx.device, &ctx.queue, &out_buf, DF64_CASES * 6).unwrap();

    let (fb_c, fb_t, fb_a) = verify_df64_outputs(&inputs, &out);
    eprintln!(
        "df64 parity ({DF64_CASES} cases on {}): 0 unguarded diffs | fallbacks: curve={fb_c} ({:.3}%), tan={fb_t} ({:.3}%), atan={fb_a} ({:.3}%)",
        ctx.info.adapter_name,
        fb_c as f64 * 100.0 / DF64_CASES as f64,
        fb_t as f64 * 100.0 / DF64_CASES as f64,
        fb_a as f64 * 100.0 / DF64_CASES as f64,
    );
    let max_fb = DF64_CASES / 200;
    assert!(fb_c < max_fb && fb_t < max_fb && fb_a < max_fb);
}

#[test]
fn headless_lcg_df64_test_kernels_validate_baseline_wgsl_1_0() {
    WgslBundle::new()
        .with_lcg48()
        .with_df64()
        .with_entry(TEST_KERNELS_WGSL)
        .validate()
        .expect("lcg_df64_test_kernels.wgsl must validate under baseline WGSL 1.0");
}
