//! Exhaustive LUT accuracy tests against CPU references for `flat_gpu_luts` and `flat_tables`.

use core::f64::consts::PI;

use crate::caves_rooms::caves_trap_table;
use crate::city_rooms::city_trap_table;
use crate::flat_gpu_luts::{
    DEPTH_PAIR_JUMP_U32, DF64_ATAN_LUT, DF64_TAN_LUT, FAST_REM31_LUT, GRID_DIST_THRESH_24BIT,
    HIGH_GRASS_THRESH_24BIT, JUMP_32_U32, JUMP_POW2_U32, df64_to_f64, f64_to_df64,
};
use crate::flat_tables::{
    CONNECTION_THRESH_24BIT, ENTRANCE_EXIT_THRESH_24BIT, REGION_CONFIGS, ROOM_COUNT_THRESH_24BIT,
    STANDARD_ROOM_THRESH_24BIT, TIER_THRESH_24BIT, TRAP_TABLES_PACKED, TRAP_THRESH_24BIT,
};
use crate::generator::FLOOR_SET_TIER_PROBABILITIES;
use crate::halls_rooms::halls_trap_table;
use crate::level::sewer_trap_table;
use crate::prison_rooms::prison_trap_table;
use crate::rng::{JavaRandom, LCG_MASK, SmallBound31};

fn apply_u32_jump(state: u64, p: [u32; 4]) -> u64 {
    let m = u64::from(p[0]) | (u64::from(p[1]) << 32);
    let a = u64::from(p[2]) | (u64::from(p[3]) << 32);
    state.wrapping_mul(m).wrapping_add(a) & LCG_MASK
}

#[test]
fn flat_abi_lcg_jump_luts_match_java_random_advance() {
    let seeds = [0_i64, 1, 42, -1, 0x1234_5678_9ABC_i64];
    for &seed in &seeds {
        let base = JavaRandom::new(seed).state();
        for (i, &p) in JUMP_POW2_U32.iter().enumerate() {
            let mut r = JavaRandom::new(seed);
            r.advance(1_u64 << i);
            assert_eq!(apply_u32_jump(base, p), r.state(), "JUMP_POW2[{i}]");
        }
        for (i, &p) in JUMP_32_U32.iter().enumerate() {
            let mut r = JavaRandom::new(seed);
            r.advance((i as u64) + 1);
            assert_eq!(apply_u32_jump(base, p), r.state(), "JUMP_32[{i}]");
        }
        for (i, &p) in DEPTH_PAIR_JUMP_U32.iter().enumerate() {
            let mut r = JavaRandom::new(seed);
            r.advance((i as u64) * 2);
            assert_eq!(apply_u32_jump(base, p), r.state(), "DEPTH_PAIR_JUMP[{i}]");
        }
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
        assert_eq!(entry[2], expected_shift);
        assert_eq!(entry[3], sb.limit);
        if d >= 2 && !d.is_power_of_two() {
            for &x in &[
                0_u32,
                1,
                d - 1,
                d,
                d + 1,
                12_345,
                sb.limit - 1,
                (1 << 31) - 1,
            ] {
                let q = ((u64::from(x) * u64::from(entry[1])) >> entry[2]) as u32;
                let rem = x - q * d;
                assert_eq!(rem, x % d, "d={d} x={x}");
            }
        }
    }
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn flat_abi_df64_tan_and_atan_luts_match_f64_reference() {
    assert_eq!(DF64_TAN_LUT[65], [0.0, 0.0]);
    assert_eq!(DF64_ATAN_LUT[65], [0.0, 0.0]);
    for (i, &entry) in DF64_TAN_LUT[..=64].iter().enumerate() {
        let angle = (i as f64) * (PI / 256.0);
        let expected = angle.tan();
        let actual = df64_to_f64(entry);
        assert!(
            (actual - expected).abs() <= 1e-14,
            "DF64_TAN_LUT[{i}] got={actual} ref={expected}"
        );
        assert_eq!(entry[0].to_bits(), f64_to_df64(expected)[0].to_bits());
    }
    for (i, &entry) in DF64_ATAN_LUT[..=64].iter().enumerate() {
        let slope = (i as f64) / 64.0;
        let expected = slope.atan();
        let actual = df64_to_f64(entry);
        assert!(
            (actual - expected).abs() <= 1e-14,
            "DF64_ATAN_LUT[{i}] got={actual} ref={expected}"
        );
        assert_eq!(entry[0].to_bits(), f64_to_df64(expected)[0].to_bits());
    }
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn flat_abi_grid_dist_and_high_grass_thresholds_match_f32_formulas() {
    assert_eq!(&GRID_DIST_THRESH_24BIT[513..516], &[0, 0, 0]);
    for s2 in 0..=512_u32 {
        let t = GRID_DIST_THRESH_24BIT[s2 as usize];
        let rhs = 8.0_f32 + ((f64::from(s2) * 0.25).sqrt() as f32);
        if t > 0 {
            let below = ((t - 1) as f32 / 16_777_216.0_f32) * 12.0_f32;
            assert!(below < rhs, "s2={s2} t-1 failed");
        }
        if t < (1 << 24) {
            let at = (t as f32 / 16_777_216.0_f32) * 12.0_f32;
            assert!(at >= rhs, "s2={s2} t failed");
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
        if t > 0 {
            check_u(t - 1);
        }
        if t < (1 << 24) {
            check_u(t);
        }
        if t + 1 < (1 << 24) {
            check_u(t + 1);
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
        let n = specs.len();
        verify_chances_table(
            weights,
            &TRAP_THRESH_24BIT[*off..*off + n],
            "trap",
            idx == 1,
        );
        for (i, spec) in specs.iter().enumerate() {
            let packed = TRAP_TABLES_PACKED[*off + i];
            assert_eq!(packed & 0xFF, u32::from(spec.kind as u8));
            assert_eq!((packed >> 8) & 1 != 0, spec.avoids_closed_spaces);
            assert_eq!((packed >> 9) & 1 != 0, spec.can_be_hidden);
        }
    }
    let std_weights: [[f32; 15]; 7] = [
        [
            16.0, 8.0, 8.0, 4.0, 4.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0,
        ],
        [
            16.0, 8.0, 8.0, 4.0, 4.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ],
        [
            16.0, 8.0, 8.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ],
        [
            10.0, 10.0, 10.0, 5.0, 5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ],
        [
            16.0, 8.0, 8.0, 4.0, 4.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ],
        [
            10.0, 10.0, 10.0, 5.0, 5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ],
        [
            10.0, 10.0, 10.0, 5.0, 5.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ],
    ];
    for (i, w) in std_weights.iter().enumerate() {
        verify_chances_table(w, &STANDARD_ROOM_THRESH_24BIT[i], "std_room", i == 0);
    }
    let conn_weights: [[f32; 6]; 6] = [
        [20.0, 1.0, 0.0, 2.0, 2.0, 1.0],
        [20.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 22.0, 3.0, 0.0, 0.0],
        [12.0, 0.0, 0.0, 5.0, 5.0, 3.0],
        [0.0, 0.0, 18.0, 3.0, 3.0, 1.0],
        [15.0, 4.0, 0.0, 2.0, 3.0, 2.0],
    ];
    for (i, w) in conn_weights.iter().enumerate() {
        verify_chances_table(w, &CONNECTION_THRESH_24BIT[i], "conn", false);
    }
    verify_chances_table(
        &[4.0, 3.0, 0.0, 0.0],
        &ENTRANCE_EXIT_THRESH_24BIT[0],
        "ee0",
        false,
    );
    verify_chances_table(
        &[4.0, 3.0, 2.0, 1.0],
        &ENTRANCE_EXIT_THRESH_24BIT[1],
        "ee1",
        true,
    );
    for (i, w) in FLOOR_SET_TIER_PROBABILITIES.iter().enumerate() {
        verify_chances_table(w, &TIER_THRESH_24BIT[i], "tier", false);
    }
    let rc_weights: [&[f32]; 6] = [
        &[1.0, 3.0, 1.0],
        &[1.0, 1.0],
        &[2.0, 1.0],
        &[1.0, 4.0],
        &[4.0, 1.0],
        &[6.0, 3.0, 1.0],
    ];
    for (i, w) in rc_weights.iter().enumerate() {
        verify_chances_table(w, &ROOM_COUNT_THRESH_24BIT[i], "room_count", false);
    }
    assert_eq!(REGION_CONFIGS[4].prequeued_torches, 2);
}
