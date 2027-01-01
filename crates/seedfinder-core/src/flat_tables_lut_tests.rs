//! Exhaustive LUT accuracy tests against CPU references for `flat_gpu_luts` and `flat_tables`.

use core::f64::consts::PI;

use crate::caves_rooms::caves_trap_table;
use crate::city_rooms::city_trap_table;
use crate::flat_gpu_luts::{
    DEPTH_PAIR_JUMP_U32, DF64_ATAN_LUT, DF64_TAN_LUT, FAST_REM31_LUT, GRID_DIST_THRESH_24BIT,
    HIGH_GRASS_THRESH_24BIT, JUMP_32_U32, JUMP_POW2_U32, TRINKET_RETRY_JUMPS_U32, df64_to_f64,
    f64_to_df64,
};
use crate::flat_tables::{
    CONNECTION_THRESH_24BIT, ENTRANCE_EXIT_THRESH_24BIT, REGION_CONFIGS, ROOM_COUNT_THRESH_24BIT,
    STANDARD_ROOM_THRESH_24BIT, TIER_THRESH_24BIT, TRAP_TABLES_PACKED, TRAP_THRESH_24BIT,
};
use crate::generator::FLOOR_SET_TIER_PROBABILITIES;
use crate::halls_rooms::halls_trap_table;
use crate::level::sewer_trap_table;
use crate::prison_rooms::prison_trap_table;
use crate::rng::{JavaRandom, LCG_MASK, SmallBound31, lcg_jump_params};

fn apply_u32_jump(state: u64, p: [u32; 4]) -> u64 {
    let m = u64::from(p[0]) | (u64::from(p[1]) << 32);
    let a = u64::from(p[2]) | (u64::from(p[3]) << 32);
    state.wrapping_mul(m).wrapping_add(a) & LCG_MASK
}

#[test]
fn flat_abi_lcg_jump_luts_match_java_random_advance() {
    for seed in [0_i64, 1, 42, -1, 0x1234_5678_9ABC_i64] {
        let base = JavaRandom::new(seed).state();
        let chk = |lut: &[[u32; 4]], steps: fn(usize) -> u64, tag: &str| {
            for (i, &p) in lut.iter().enumerate() {
                let mut r = JavaRandom::new(seed);
                r.advance(steps(i));
                assert_eq!(apply_u32_jump(base, p), r.state(), "{tag}[{i}]");
            }
        };
        chk(&JUMP_POW2_U32, |i| 1_u64 << i, "JUMP_POW2");
        chk(&JUMP_32_U32, |i| (i as u64) + 1, "JUMP_32");
        chk(&DEPTH_PAIR_JUMP_U32, |i| (i as u64) * 2, "DEPTH_PAIR_JUMP");
    }
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn flat_abi_fast_rem31_lut_matches_small_bound_and_modulo() {
    for d in 0_u32..=64 {
        let sb = SmallBound31::compute(d);
        let entry = FAST_REM31_LUT[d as usize];
        assert_eq!(entry[0], sb.rem.divisor);
        assert_eq!(entry[1], sb.rem.recip);
        let expected_shift = if sb.rem.recip == 0 {
            sb.pow2_shift
        } else {
            sb.rem.shift
        };
        assert_eq!((entry[2], entry[3]), (expected_shift, sb.limit));
        if d >= 2 && !d.is_power_of_two() {
            for x in [0, 1, d - 1, d, d + 1, 12_345, sb.limit - 1, (1 << 31) - 1] {
                let q = ((u64::from(x) * u64::from(entry[1])) >> entry[2]) as u32;
                assert_eq!(x - q * d, x % d, "d={d} x={x}");
            }
        }
    }
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn flat_abi_df64_tan_and_atan_luts_match_f64_reference() {
    let chk = |lut: &[[f32; 2]; 66], f: fn(f64) -> f64, tag: &str| {
        assert_eq!(lut[65], [0.0, 0.0]);
        for (i, &e) in lut[..=64].iter().enumerate() {
            let exp = f(i as f64);
            assert!((df64_to_f64(e) - exp).abs() <= 1e-14, "{tag}[{i}]");
            assert_eq!(e[0].to_bits(), f64_to_df64(exp)[0].to_bits());
        }
    };
    chk(&DF64_TAN_LUT, |i| (i * (PI / 256.0)).tan(), "tan");
    chk(&DF64_ATAN_LUT, |i| (i / 64.0).atan(), "atan");
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn flat_abi_grid_dist_and_high_grass_thresholds_match_f32_formulas() {
    assert_eq!(&GRID_DIST_THRESH_24BIT[513..516], &[0, 0, 0]);
    for s2 in 0..=512_u32 {
        let t = GRID_DIST_THRESH_24BIT[s2 as usize];
        let rhs = 8.0_f32 + ((f64::from(s2) * 0.25).sqrt() as f32);
        if t > 0 {
            assert!(((t - 1) as f32 / 16_777_216.0_f32) * 12.0_f32 < rhs);
        }
        if t < (1 << 24) {
            assert!((t as f32 / 16_777_216.0_f32) * 12.0_f32 >= rhs);
        }
    }
    assert_eq!(&HIGH_GRASS_THRESH_24BIT[10..12], &[0, 0]);
    for count in 0..=9_u32 {
        let t = HIGH_GRASS_THRESH_24BIT[count as usize];
        let rhs = (count as f32) / 12.0_f32;
        if t > 0 {
            assert!(((t - 1) as f32 / 16_777_216.0_f32) < rhs);
        }
        assert!((t as f32 / 16_777_216.0_f32) >= rhs);
    }
}

#[allow(clippy::cast_precision_loss)]
fn verify_chances_table(weights: &[f32], thresh: &[u32], name: &str, full_sweep: bool) {
    let mut prefix = Vec::with_capacity(weights.len());
    let mut sum = 0.0_f32;
    for &w in weights {
        sum += w.max(0.0);
        prefix.push(sum);
    }
    for w in thresh[..weights.len()].windows(2) {
        assert!(w[0] <= w[1], "{name} non-monotonic");
    }
    let check_u = |u: u32| {
        let val = (u as f32 / 16_777_216.0_f32) * sum;
        let expected = prefix.iter().position(|&p| val < p);
        let actual = thresh[..weights.len()].iter().position(|&t| u < t);
        assert_eq!(actual, expected, "{name} mismatch at u={u}");
    };
    if full_sweep {
        for u in 0..(1_u32 << 24) {
            check_u(u);
        }
        return;
    }
    check_u(0);
    check_u((1 << 24) - 1);
    for &t in &thresh[..weights.len()] {
        for u in [t.saturating_sub(1), t, (t + 1).min((1 << 24) - 1)] {
            check_u(u);
        }
    }
}

#[test]
fn flat_abi_all_24bit_chances_luts_match_cpu_reference_across_all_24bit_outputs() {
    let trap_refs = [
        (0_usize, sewer_trap_table(1)),
        (1, sewer_trap_table(2)),
        (12, prison_trap_table()),
        (26, caves_trap_table()),
        (40, city_trap_table()),
        (57, halls_trap_table()),
    ];
    for (idx, (off, (specs, weights))) in trap_refs.iter().enumerate() {
        let th = &TRAP_THRESH_24BIT[*off..*off + specs.len()];
        verify_chances_table(weights, th, "trap", idx == 1);
        for (i, spec) in specs.iter().enumerate() {
            let p = TRAP_TABLES_PACKED[*off + i];
            assert_eq!(p & 0xFF, u32::from(spec.kind as u8));
            assert_eq!(
                ((p >> 8) & 1 != 0, (p >> 9) & 1 != 0),
                (spec.avoids_closed_spaces, spec.can_be_hidden)
            );
        }
    }
    let s0 = [16., 8., 8., 4., 4., 1., 0., 1., 0., 1., 0., 1., 1., 0., 0.];
    let s16 = [16., 8., 8., 4., 4., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1.];
    let s2 = [16., 8., 8., 4., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.];
    let mut s10 = [1.0_f32; 15];
    s10[..5].copy_from_slice(&[10., 10., 10., 5., 5.]);
    for (i, w) in [s0, s16, s2, s10, s16, s10, s10].iter().enumerate() {
        verify_chances_table(w, &STANDARD_ROOM_THRESH_24BIT[i], "std_room", i == 0);
    }
    let conns: [[f32; 6]; 6] = [
        [20., 1., 0., 2., 2., 1.],
        [20., 0., 0., 0., 0., 0.],
        [0., 0., 22., 3., 0., 0.],
        [12., 0., 0., 5., 5., 3.],
        [0., 0., 18., 3., 3., 1.],
        [15., 4., 0., 2., 3., 2.],
    ];
    for (i, w) in conns.iter().enumerate() {
        verify_chances_table(w, &CONNECTION_THRESH_24BIT[i], "conn", false);
    }
    let ees = [
        ([4., 3., 0., 0.], "ee0", false),
        ([4., 3., 2., 1.], "ee1", true),
    ];
    for (i, (w, name, full)) in ees.iter().enumerate() {
        verify_chances_table(w, &ENTRANCE_EXIT_THRESH_24BIT[i], name, *full);
    }
    for (i, w) in FLOOR_SET_TIER_PROBABILITIES.iter().enumerate() {
        verify_chances_table(w, &TIER_THRESH_24BIT[i], "tier", false);
    }
    let rcs: [&[f32]; 6] = [
        &[1., 3., 1.],
        &[1., 1.],
        &[2., 1.],
        &[1., 4.],
        &[4., 1.],
        &[6., 3., 1.],
    ];
    for (i, w) in rcs.iter().enumerate() {
        verify_chances_table(w, &ROOM_COUNT_THRESH_24BIT[i], "room_count", false);
    }
    assert_eq!(REGION_CONFIGS[4].prequeued_torches, 2);
}

const RETRY_LIMIT: u32 = 0xFFFF_FFF0;
const RETRY_POSSIBLE: u32 = 0xFFFE_FFF1;

fn retry_approx(hi: u32, lo: u32, e: [u32; 4]) -> u32 {
    hi.wrapping_mul(e[0])
        .wrapping_add(lo.wrapping_mul(e[1]))
        .wrapping_add(e[2])
}

#[allow(clippy::cast_possible_truncation)]
fn wgsl_two_stage_retry(state: u64) -> bool {
    let (lo, hi) = ((state & 0xFFFF) as u32, (state >> 16) as u32);
    let max_a = TRINKET_RETRY_JUMPS_U32
        .iter()
        .fold(0_u32, |m, &e| m.max(retry_approx(hi, lo, e)));
    if max_a < RETRY_POSSIBLE {
        return false;
    }
    TRINKET_RETRY_JUMPS_U32.iter().any(|&e| {
        let a = retry_approx(hi, lo, e);
        a >= RETRY_POSSIBLE && a.wrapping_add((lo * (e[0] & 0xFFFF) + e[3]) >> 16) >= RETRY_LIMIT
    })
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn flat_abi_trinket_retry_jumps_and_wgsl_jump_constants_are_exact() {
    const SHUFFLES: [(u64, u32); 6] = [(0, 12), (12, 12), (24, 12), (36, 9), (44, 10), (58, 12)];
    let mut offsets = Vec::with_capacity(43);
    for (mut off, mut b) in SHUFFLES {
        while b > 1 {
            off += 1;
            if !b.is_power_of_two() {
                offsets.push(off);
            }
            b -= 1;
        }
    }
    assert_eq!(offsets.len(), 43);
    let exact_48 = |s: u64| {
        offsets.iter().any(|&off| {
            let (m, a) = lcg_jump_params(off);
            ((s.wrapping_mul(m).wrapping_add(a) & LCG_MASK) >> 16) as u32 >= RETRY_LIMIT
        })
    };
    let below = (u64::from(RETRY_LIMIT - 1) << 16) | 0xFFFF;
    let at_lim = u64::from(RETRY_LIMIT) << 16;
    for (idx, &off) in offsets.iter().enumerate() {
        let ((m, a), e) = (lcg_jump_params(off), TRINKET_RETRY_JUMPS_U32[idx]);
        let exp = [
            m as u32,
            (m >> 16) as u32,
            (a >> 16) as u32,
            a as u32 & 0xFFFF,
        ];
        assert_eq!(e, exp);
        for target in [below, at_lim, LCG_MASK] {
            let mut rng = JavaRandom::from_raw_state(target);
            rng.advance((1 << 48) - off);
            let s = rng.state();
            assert_eq!(wgsl_two_stage_retry(s), exact_48(s), "idx={idx}");
            assert!(target < at_lim || wgsl_two_stage_retry(s), "fn idx={idx}");
        }
        // Wrapping state: approx == u32::MAX, carry > 0, (approx + carry) wraps below RETRY_LIMIT.
        let mut inv = 1_u32;
        for _ in 0..5 {
            inv = inv.wrapping_mul(2_u32.wrapping_sub(e[0].wrapping_mul(inv)));
        }
        let lo = 0x8000_u32;
        let carry = (lo * (e[0] & 0xFFFF) + e[3]) >> 16;
        let sum = lo.wrapping_mul(e[1]).wrapping_add(e[2]);
        let hi = u32::MAX.wrapping_sub(sum).wrapping_mul(inv);
        let s = (u64::from(hi) << 16) | u64::from(lo);
        let approx = retry_approx(hi, lo, e);
        let top32 = ((s.wrapping_mul(m).wrapping_add(a) & LCG_MASK) >> 16) as u32;
        assert!(carry > 0 && approx == u32::MAX && top32 < RETRY_LIMIT);
        assert_eq!(approx.wrapping_add(carry), top32);
        assert_eq!(wgsl_two_stage_retry(s), exact_48(s), "wrap idx={idx}");
    }
    let wgsl_jumps: [(u64, [u32; 3], [u32; 3]); 6] = [
        (2, [0x0A69, 0xB460, 0xBB20], [0xE6BA, 0x942D, 0x0040]),
        (3, [0xC4B5, 0xBD0A, 0xD498], [0x593D, 0x544E, 0x0AA8]),
        (5, [0xC03D, 0xFCF9, 0x6E00], [0xE2BF, 0x92AC, 0x5D56]),
        (7, [0x3B05, 0x7ED2, 0x37BC], [0x5D11, 0xD192, 0x17A0]),
        (71, [0x4805, 0x817D, 0x76CE], [0xA451, 0x8C1C, 0x76D6]),
        (92, [0x9771, 0xB87B, 0xDA9E], [0xB29C, 0x4BFD, 0x3165]),
    ];
    let limbs = |v: u64| [0, 16, 32].map(|s| ((v >> s) & 0xFFFF) as u32);
    for (k, ml, al) in wgsl_jumps {
        let (m, a) = lcg_jump_params(k);
        assert_eq!((ml, al), (limbs(m), limbs(a)), "JUMP_{k}");
    }
}
