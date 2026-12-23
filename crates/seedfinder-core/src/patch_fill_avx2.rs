//! Multi-Flip Lane Reuse AVX2 (4-try) fill-rate correction with branchless
//! `tzcnt` candidate bitmask extraction for `patch_fill::correct_fill_bits`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use std::arch::x86_64::{
    __m128i, __m256i, _mm_cvtsi32_si128, _mm256_add_epi64, _mm256_loadu_si256, _mm256_mul_epu32,
    _mm256_set1_epi64x, _mm256_srl_epi32, _mm256_srl_epi64, _mm256_storeu_si256, _mm256_sub_epi32,
};

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use crate::patch_fill::{apply_flip_3x3, pick_cell_slow_bounds};
#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use crate::patch_fill_x86::PatchFillParams;
#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use crate::rng::{JUMP_32, JavaRandom, LCG_MASK};

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn avx2_rem_4(
    b: __m256i,
    pow2: bool,
    v_p2: __m128i,
    v_recip: __m256i,
    v_bshift: __m128i,
    v_div: __m256i,
) -> __m256i {
    if pow2 {
        _mm256_srl_epi32(b, v_p2)
    } else {
        let q = _mm256_srl_epi64(_mm256_mul_epu32(b, v_recip), v_bshift);
        _mm256_sub_epi32(b, _mm256_mul_epu32(q, v_div))
    }
}

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
#[inline]
#[allow(clippy::cast_possible_truncation)]
unsafe fn build_match_mask_4(rows: &[u64], xs: &[u64; 4], ys: &[u64; 4], xor_mask: u32) -> u32 {
    // SAFETY: caller guarantees every `ys[k] in 1..=height-2` and `rows.len() == height`.
    let raw = unsafe {
        (((*rows.get_unchecked(ys[0] as usize) >> xs[0]) & 1) as u32)
            | ((((*rows.get_unchecked(ys[1] as usize) >> xs[1]) & 1) as u32) << 1)
            | ((((*rows.get_unchecked(ys[2] as usize) >> xs[2]) & 1) as u32) << 2)
            | ((((*rows.get_unchecked(ys[3] as usize) >> xs[3]) & 1) as u32) << 3)
    };
    raw ^ xor_mask
}

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
#[target_feature(enable = "avx2")]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::manual_div_ceil,
    clippy::too_many_lines
)]
pub(crate) unsafe fn correct_fill_avx2(
    rows: &mut [u64],
    p: PatchFillParams,
    mut fill_difference: i32,
    generator: &mut JavaRandom,
) {
    let max_tries = (p.width.wrapping_mul(p.height) + 9) / 10;
    let growing = fill_difference < 0;
    let target_bit = u64::from(growing);
    let xor_mask = if growing { 0_u32 } else { 0xF_u32 };

    let v_one64 = _mm256_set1_epi64x(1);
    let v_x_p2 = _mm_cvtsi32_si128(p.x_shift as i32);
    let v_x_recip = _mm256_set1_epi64x(i64::from(p.x_rem.recip));
    let v_x_bshift = _mm_cvtsi32_si128(p.x_rem.shift as i32);
    let v_x_div = _mm256_set1_epi64x(i64::from(p.x_rem.divisor));

    let v_y_p2 = _mm_cvtsi32_si128(p.y_shift as i32);
    let v_y_recip = _mm256_set1_epi64x(i64::from(p.y_rem.recip));
    let v_y_bshift = _mm_cvtsi32_si128(p.y_rem.shift as i32);
    let v_y_div = _mm256_set1_epi64x(i64::from(p.y_rem.divisor));

    let ((m1, a1), (m2, a2), (m3, a3), (m4, a4)) = (JUMP_32[0], JUMP_32[1], JUMP_32[2], JUMP_32[3]);
    let mut state = generator.state();
    let mut tries = 0_i32;

    while fill_difference != 0 {
        let s1 = state.wrapping_mul(m1).wrapping_add(a1);
        let s2 = state.wrapping_mul(m2).wrapping_add(a2);
        let s3 = state.wrapping_mul(m3).wrapping_add(a3);
        let s4 = state.wrapping_mul(m4).wrapping_add(a4);
        let s5 = s4.wrapping_mul(m1).wrapping_add(a1);
        let s6 = s4.wrapping_mul(m2).wrapping_add(a2);
        let s7 = s4.wrapping_mul(m3).wrapping_add(a3);
        let s8 = s4.wrapping_mul(m4).wrapping_add(a4);

        let bxs = [
            u64::from(((s1 >> 17) as u32) & 0x7FFF_FFFF),
            u64::from(((s3 >> 17) as u32) & 0x7FFF_FFFF),
            u64::from(((s5 >> 17) as u32) & 0x7FFF_FFFF),
            u64::from(((s7 >> 17) as u32) & 0x7FFF_FFFF),
        ];
        let bys = [
            u64::from(((s2 >> 17) as u32) & 0x7FFF_FFFF),
            u64::from(((s4 >> 17) as u32) & 0x7FFF_FFFF),
            u64::from(((s6 >> 17) as u32) & 0x7FFF_FFFF),
            u64::from(((s8 >> 17) as u32) & 0x7FFF_FFFF),
        ];

        let mut limit_lanes = 4_usize;
        for k in 0..4 {
            if (bxs[k] as u32) >= p.x_limit || (bys[k] as u32) >= p.y_limit {
                limit_lanes = k;
                break;
            }
        }

        let v_bx = unsafe { _mm256_loadu_si256(bxs.as_ptr().cast()) };
        let v_by = unsafe { _mm256_loadu_si256(bys.as_ptr().cast()) };
        let v_rx = _mm256_add_epi64(
            unsafe { avx2_rem_4(v_bx, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) },
            v_one64,
        );
        let v_ry = _mm256_add_epi64(
            unsafe { avx2_rem_4(v_by, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) },
            v_one64,
        );
        let mut xs = [0_u64; 4];
        let mut ys = [0_u64; 4];
        unsafe {
            _mm256_storeu_si256(xs.as_mut_ptr().cast(), v_rx);
            _mm256_storeu_si256(ys.as_mut_ptr().cast(), v_ry);
        }

        let end_states = [s2, s4, s6, s8];
        let valid_all = (1_u32 << limit_lanes) - 1;
        let mut lane = 0_usize;

        if limit_lanes > 0 {
            let mut match_mask = unsafe { build_match_mask_4(rows, &xs, &ys, xor_mask) };
            loop {
                let valid_window = valid_all & !((1_u32 << lane) - 1);
                let rem_before_force = max_tries - tries - 1;
                let forced_bit = if rem_before_force <= 0 {
                    1_u32 << lane
                } else {
                    let forced = lane + rem_before_force as usize;
                    if forced < limit_lanes {
                        1_u32 << forced
                    } else {
                        0
                    }
                };
                let next_mask = (match_mask & valid_window) | forced_bit;
                if next_mask == 0 {
                    tries = tries.wrapping_add((limit_lanes - lane) as i32);
                    lane = limit_lanes;
                    break;
                }
                let hit_lane = next_mask.trailing_zeros() as usize;
                let x = xs[hit_lane] as usize;
                let y = ys[hit_lane] as usize;
                fill_difference = apply_flip_3x3(rows, x, y, fill_difference, growing);
                tries = 0;
                lane = hit_lane + 1;
                if fill_difference == 0 {
                    generator.set_state(end_states[hit_lane] & LCG_MASK);
                    return;
                }
                if lane >= limit_lanes {
                    break;
                }
                // `fill_difference != 0` guarantees all 9 cells in [x-1..=x+1]x[y-1..=y+1]
                // now equal `target_bit`, so every remaining lane in that 3x3 box matches.
                let (x64, y64) = (x as u64, y as u64);
                match_mask |= u32::from(xs[0].abs_diff(x64) <= 1 && ys[0].abs_diff(y64) <= 1)
                    | (u32::from(xs[1].abs_diff(x64) <= 1 && ys[1].abs_diff(y64) <= 1) << 1)
                    | (u32::from(xs[2].abs_diff(x64) <= 1 && ys[2].abs_diff(y64) <= 1) << 2)
                    | (u32::from(xs[3].abs_diff(x64) <= 1 && ys[3].abs_diff(y64) <= 1) << 3);
            }
        }

        if limit_lanes < 4 {
            let cur_state = if lane > 0 {
                end_states[lane - 1] & LCG_MASK
            } else {
                state
            };
            let (x, y, next_state) = pick_cell_slow_bounds(
                rows,
                p.width - 2,
                p.height - 2,
                target_bit,
                tries,
                max_tries,
                cur_state,
                generator,
            );
            fill_difference = apply_flip_3x3(rows, x, y, fill_difference, growing);
            tries = 0;
            state = next_state;
        } else {
            state = s8 & LCG_MASK;
        }
    }
    generator.set_state(state);
}
