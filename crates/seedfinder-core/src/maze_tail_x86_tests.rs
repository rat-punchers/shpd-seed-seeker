//! Differential tests for x86-64 AVX-512 and AVX2 `maze_tail` steppers.

use super::MazeStepParams;
use crate::maze::walled_border_cols;
use crate::maze_tail_avx2::step_avx2;
use crate::maze_tail_avx512::step_avx512;
use crate::rng::{FastBound, JavaRandom};

fn run_scalar_ref(
    cols: &[u64],
    valid_cols: &[u64],
    xb: &FastBound,
    yb: &FastBound,
    mut rem: i32,
    check_valid: bool,
    rng: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    while rem > 0 {
        let (x, y) = loop {
            let x = rng.next_i32_fast_bound(xb);
            let y = rng.next_i32_fast_bound(yb);
            if (cols[usize::try_from(x).unwrap()] >> y) & 1 != 0 {
                break (x, y);
            }
        };
        if check_valid && (valid_cols[usize::try_from(x).unwrap()] >> y) & 1 != 0 {
            return Some((x, y, rem));
        }
        rng.skip_maze_direction_draws();
        rem -= 1;
    }
    None
}

#[test]
#[allow(clippy::cast_sign_loss)]
fn avx512_and_avx2_match_canonical_maze_tail_across_dims() {
    let mut seed_rng = JavaRandom::new(0x5EED_CAFE);
    for (w, h) in [
        (5, 5),
        (7, 9),
        (8, 8),
        (8, 13),
        (10, 10),
        (15, 16),
        (16, 16),
        (17, 17),
        (18, 19),
        (32, 31),
    ] {
        let cols = walled_border_cols(w, h);
        let mut valid = vec![0_u64; usize::try_from(w).unwrap()];
        valid[0] = 1_u64 << (h / 2);
        let (xb, yb) = (FastBound::new(w), FastBound::new(h));
        let p_sat = MazeStepParams::new(w as u32, h as u32, false);
        let p_act = MazeStepParams::new(w as u32, h as u32, true);
        let seed = seed_rng.next_i64();

        let mut ref_sat = JavaRandom::new(seed);
        let _ = run_scalar_ref(&cols, &cols, &xb, &yb, 2_500, false, &mut ref_sat);

        let mut ref_act = JavaRandom::new(seed);
        let exp_act = run_scalar_ref(&cols, &valid, &xb, &yb, 400, true, &mut ref_act);

        if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512dq") {
            let mut got_sat = JavaRandom::new(seed);
            let mut got_act = JavaRandom::new(seed);
            unsafe {
                step_avx512(&cols, &cols, &xb, &yb, 2_500, p_sat, &mut got_sat);
                let res = step_avx512(&cols, &valid, &xb, &yb, 400, p_act, &mut got_act);
                assert_eq!(got_sat, ref_sat, "avx512 sat {w}x{h}");
                assert_eq!((res, &got_act), (exp_act, &ref_act), "avx512 act {w}x{h}");
            }
        }

        if w <= 16 && is_x86_feature_detected!("avx2") {
            let mut got_sat = JavaRandom::new(seed);
            let mut got_act = JavaRandom::new(seed);
            unsafe {
                step_avx2(&cols, &cols, &xb, &yb, 2_500, p_sat, &mut got_sat);
                let res = step_avx2(&cols, &valid, &xb, &yb, 400, p_act, &mut got_act);
                assert_eq!(got_sat, ref_sat, "avx2 sat {w}x{h}");
                assert_eq!((res, &got_act), (exp_act, &ref_act), "avx2 act {w}x{h}");
            }
        }
    }
}
