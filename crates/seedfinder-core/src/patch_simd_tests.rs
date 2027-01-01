use super::*;
use crate::rng::JavaRandom;

#[test]
fn avx2_dual_stream_fill_matches_scalar() {
    if !is_x86_feature_detected!("avx2") {
        return;
    }
    let mut seed_rng = JavaRandom::new(0x51D_F111);
    let edge_dims = [
        (8, 1),
        (8, 2),
        (8, 3),
        (9, 2),
        (10, 1),
        (15, 7),
        (16, 1),
        (16, 4),
        (17, 3),
        (33, 9),
        (64, 11),
    ];
    for case in 0..128 {
        let (w, h) = if case < edge_dims.len() {
            edge_dims[case]
        } else {
            (
                8 + (seed_rng.next_i32().unsigned_abs() as usize % 57),
                1 + (seed_rng.next_i32().unsigned_abs() as usize % 32),
            )
        };
        let seed = seed_rng.next_i64();
        let threshold: u64 = match case % 5 {
            0 => 0,
            1 => 1 << 24,
            _ => u64::from(seed_rng.next_i32().unsigned_abs()) & 0x00FF_FFFF,
        };
        #[allow(clippy::cast_precision_loss)]
        let fill = (threshold as f32) / 16_777_216.0_f32;
        let (mut ref_rows, mut ref_rng) = (vec![0_u64; h], JavaRandom::new(seed));
        let mut ref_filled = 0;
        for row in &mut ref_rows {
            for x in 0..w {
                if ref_rng.next_f32() < fill {
                    *row |= 1_u64 << x;
                    ref_filled += 1;
                }
            }
        }
        let (mut rows, mut st) = (vec![0_u64; h], JavaRandom::new(seed).state());
        let got = unsafe { fill_f32_below_bits_avx2::<true>(&mut st, &mut rows, w, threshold) };
        assert_eq!(
            (rows, got, st),
            (ref_rows.clone(), ref_filled, ref_rng.state()),
            "avx2 {w}x{h}"
        );
        if is_x86_feature_detected!("popcnt") && is_x86_feature_detected!("bmi2") {
            let (mut rows2, mut st2) = (vec![0_u64; h], JavaRandom::new(seed).state());
            let got2 = unsafe {
                fill_f32_below_bits_avx2_bmi2::<true>(&mut st2, &mut rows2, w, threshold)
            };
            assert_eq!(
                (rows2, got2, st2),
                (ref_rows.clone(), ref_filled, ref_rng.state()),
                "bmi2 {w}x{h}"
            );
            let (mut rows3, mut st3) = (vec![0_u64; h], JavaRandom::new(seed).state());
            let _ = unsafe {
                fill_f32_below_bits_avx2_bmi2::<false>(&mut st3, &mut rows3, w, threshold)
            };
            assert_eq!(
                (rows3, st3),
                (ref_rows, ref_rng.state()),
                "uncounted {w}x{h}"
            );
        }
    }
}
