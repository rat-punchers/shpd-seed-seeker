use super::correct_fill_bits;
use crate::rng::{FastBound, JavaRandom, LCG_MASK};

#[allow(clippy::cast_sign_loss)]
fn scalar_ref(rows: &mut [u64], w: i32, h: i32, mut diff: i32, rng: &mut JavaRandom) {
    let (len, growing) = (w * h, diff < 0);
    let (xb, yb) = (FastBound::new(w - 2), FastBound::new(h - 2));
    while diff != 0 {
        let mut tries = 0;
        let (x, y) = loop {
            let (x, y) = (
                rng.next_i32_fast_bound(&xb) + 1,
                rng.next_i32_fast_bound(&yb) + 1,
            );
            tries += 1;
            if (((rows[y as usize] >> x) & 1) != 0) == growing || tries * 10 >= len {
                break (x as usize, y as usize);
            }
        };
        for row in &mut rows[(y - 1)..=(y + 1)] {
            for nx in (x - 1)..=(x + 1) {
                if diff != 0 && (((*row >> nx) & 1) != 0) != growing {
                    *row ^= 1_u64 << nx;
                    diff += if growing { 1 } else { -1 };
                }
            }
        }
    }
}

#[test]
#[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
fn batched_correct_fill_matches_scalar_including_max_tries_and_rejections() {
    let mut seed_rng = JavaRandom::new(0xFA11_CAFE);
    for (w, h) in [(3, 3), (6, 6), (10, 10), (10, 13), (15, 18), (34, 28)] {
        let mask = (1_u64 << w) - 1;
        let total = w * h;
        for raw_diff in [-45, -7, -1, 1, 8, 50] {
            let init: Vec<u64> = (0..h as usize)
                .map(|_| {
                    if raw_diff < -30 {
                        0
                    } else {
                        (seed_rng.next_i64() as u64) & mask
                    }
                })
                .collect();
            let filled: i32 = init.iter().map(|r| r.count_ones() as i32).sum();
            let diff = if raw_diff < 0 {
                raw_diff.max(-(total - filled))
            } else {
                raw_diff.min(filled)
            };
            let (mut fast_rows, mut ref_rows) = (init.clone(), init);
            let mut fast_rng = JavaRandom::new(seed_rng.next_i64());
            let mut ref_rng = fast_rng.clone();
            correct_fill_bits(&mut fast_rows, w, h, diff, &mut fast_rng);
            scalar_ref(&mut ref_rows, w, h, diff, &mut ref_rng);
            assert_eq!(
                (fast_rows, fast_rng),
                (ref_rows, ref_rng),
                "{w}x{h} diff={diff}"
            );
        }
        let near_reject = (((1_u64 << 31) - 1) << 17) | 0x3333;
        let reject_diff = -total.min(12);
        for back in [1_usize, 2, 3, 4, 7] {
            let mut prev = near_reject;
            for _ in 0..back {
                prev = prev.wrapping_sub(0xB).wrapping_mul(0xDFE0_5BCB_1365) & LCG_MASK;
            }
            let (mut fast_rows, mut ref_rows) = (vec![0_u64; h as usize], vec![0_u64; h as usize]);
            let mut fast_rng = JavaRandom::from_raw_state(prev);
            let mut ref_rng = fast_rng.clone();
            correct_fill_bits(&mut fast_rows, w, h, reject_diff, &mut fast_rng);
            scalar_ref(&mut ref_rows, w, h, reject_diff, &mut ref_rng);
            assert_eq!(
                (fast_rows, fast_rng),
                (ref_rows, ref_rng),
                "{w}x{h} reject back={back}"
            );
        }
    }
}

#[test]
fn partial_and_full_flips_at_right_edge_preserve_row_order() {
    for growing in [true, false] {
        let initial = if growing { 0 } else { u64::MAX };
        for remaining in 1..=10 {
            let mut rows = [initial; 3];
            let left = super::flip(&mut rows, 62, 1, remaining, growing);
            assert_eq!(left, remaining.saturating_sub(9));
            let mut expected = [initial; 3];
            for cell in 0..usize::try_from(remaining.min(9)).unwrap() {
                expected[cell / 3] ^= 1_u64 << (61 + cell % 3);
            }
            assert_eq!(rows, expected);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
#[allow(unsafe_code, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
fn avx512_and_avx2_fill_match_scalar() {
    use crate::patch_fill_avx2::correct_fill_avx2;
    use crate::patch_fill_x86::correct_fill_avx512;

    let mut seed_rng = JavaRandom::new(0x51D_3301);
    for (w, h) in [(3, 3), (6, 6), (10, 10), (10, 13), (15, 18), (34, 28)] {
        let mask = (1_u64 << w) - 1;
        let total = w * h;

        for raw_diff in [-45, -7, -1, 1, 8, 50] {
            let init: Vec<u64> = (0..h as usize)
                .map(|_| (seed_rng.next_i64() as u64) & mask)
                .collect();
            let filled: i32 = init.iter().map(|r| r.count_ones() as i32).sum();
            let diff = if raw_diff < 0 {
                raw_diff.max(-(total - filled))
            } else {
                raw_diff.min(filled)
            };
            if diff == 0 {
                continue;
            }
            let seed = seed_rng.next_i64();
            let mut ref_rows = init.clone();
            let mut ref_rng = JavaRandom::new(seed);
            scalar_ref(&mut ref_rows, w, h, diff, &mut ref_rng);

            if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512dq") {
                let mut rows = init.clone();
                let mut rng = JavaRandom::new(seed);
                // SAFETY: both instruction sets are supported.
                unsafe { correct_fill_avx512(&mut rows, w, h, diff, &mut rng) };
                assert_eq!(
                    (rows, rng),
                    (ref_rows.clone(), ref_rng.clone()),
                    "avx512 {w}x{h} diff={diff}"
                );
            }
            if is_x86_feature_detected!("avx2")
                && is_x86_feature_detected!("popcnt")
                && is_x86_feature_detected!("bmi2")
            {
                let mut rows = init.clone();
                let mut rng = JavaRandom::new(seed);
                // SAFETY: all three instruction sets are supported.
                unsafe { correct_fill_avx2(&mut rows, w, h, diff, &mut rng) };
                assert_eq!((rows, rng), (ref_rows, ref_rng), "avx2 {w}x{h} diff={diff}");
            }
        }
    }
}
