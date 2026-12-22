//! Single non-monomorphized AVX2 128-state block stepper for `maze::grow_maze`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use std::arch::x86_64::{
    __m128i, __m256i, _mm_cvtsi32_si128, _mm256_blend_epi32, _mm256_blendv_ps, _mm256_castps_si256,
    _mm256_castsi256_ps, _mm256_cmpgt_epi32, _mm256_loadu_si256, _mm256_max_epu32,
    _mm256_movemask_epi8, _mm256_movemask_ps, _mm256_mul_epu32, _mm256_permute4x64_epi64,
    _mm256_permutevar8x32_epi32, _mm256_set1_epi32, _mm256_set1_epi64x, _mm256_setr_epi32,
    _mm256_setzero_si256, _mm256_shuffle_ps, _mm256_slli_epi32, _mm256_srl_epi32, _mm256_srl_epi64,
    _mm256_srlv_epi32, _mm256_sub_epi32,
};

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use crate::maze_tail::step_block_slow;
#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use crate::maze_tail_x86::{JUMP_8, MazeStepParams, advance_block_lut, load_cols_u32_32};
#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
use crate::rng::{FastBound, JUMP_32, JavaRandom};

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn avx2_rem_4(
    b: __m256i,
    pow2: bool,
    v_pow2_shift: __m128i,
    v_recip: __m256i,
    v_bshift: __m128i,
    v_div: __m256i,
) -> __m256i {
    if pow2 {
        _mm256_srl_epi32(b, v_pow2_shift)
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
#[target_feature(enable = "avx2")]
unsafe fn avx2_pack_8(r_lo: __m256i, r_hi: __m256i) -> __m256i {
    let shuf = _mm256_castps_si256(_mm256_shuffle_ps(
        _mm256_castsi256_ps(r_lo),
        _mm256_castsi256_ps(r_hi),
        0x88,
    ));
    _mm256_permute4x64_epi64::<0xD8>(shuf)
}

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
#[inline]
#[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
#[target_feature(enable = "avx2")]
unsafe fn avx2_lookup_8(rx: __m256i, ry: __m256i, v_lo: __m256i, v_hi: __m256i, wide8: bool) -> u8 {
    let lo = _mm256_permutevar8x32_epi32(v_lo, rx);
    let col = if wide8 {
        let hi = _mm256_permutevar8x32_epi32(v_hi, rx);
        let sel = _mm256_slli_epi32::<28>(rx);
        _mm256_castps_si256(_mm256_blendv_ps(
            _mm256_castsi256_ps(lo),
            _mm256_castsi256_ps(hi),
            _mm256_castsi256_ps(sel),
        ))
    } else {
        lo
    };
    let bit = _mm256_slli_epi32::<31>(_mm256_srlv_epi32(col, ry));
    _mm256_movemask_ps(_mm256_castsi256_ps(bit)) as u8
}

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
#[target_feature(enable = "avx2")]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::too_many_lines
)]
pub(crate) unsafe fn step_avx2(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    mut remaining: i32,
    p: MazeStepParams,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let wide8 = cols.len() > 8;
    let (c_lo, _) = load_cols_u32_32(cols);
    let v_cols_lo = unsafe { _mm256_loadu_si256(c_lo.as_ptr().cast()) };
    let v_cols_hi = unsafe { _mm256_loadu_si256(c_lo.as_ptr().add(8).cast()) };
    let (v_valid_lo, v_valid_hi) = if p.check_valid {
        let (vl, _) = load_cols_u32_32(valid_cols);
        (unsafe { _mm256_loadu_si256(vl.as_ptr().cast()) }, unsafe {
            _mm256_loadu_si256(vl.as_ptr().add(8).cast())
        })
    } else {
        (_mm256_setzero_si256(), _mm256_setzero_si256())
    };

    let v_rot = _mm256_setr_epi32(1, 2, 3, 4, 5, 6, 7, 0);
    let v_limit_m1 = _mm256_set1_epi32(p.min_limit.wrapping_sub(1) as i32);

    let v_x_p2 = _mm_cvtsi32_si128(p.x_shift as i32);
    let v_x_recip = _mm256_set1_epi64x(i64::from(p.x_rem.recip));
    let v_x_bshift = _mm_cvtsi32_si128(p.x_rem.shift as i32);
    let v_x_div = _mm256_set1_epi64x(i64::from(p.x_rem.divisor));

    let v_y_p2 = _mm_cvtsi32_si128(p.y_shift as i32);
    let v_y_recip = _mm256_set1_epi64x(i64::from(p.y_rem.recip));
    let v_y_bshift = _mm_cvtsi32_si128(p.y_rem.shift as i32);
    let v_y_div = _mm256_set1_epi64x(i64::from(p.y_rem.divisor));

    let (m8, a8) = JUMP_8;
    let mut state = generator.state();

    while remaining > 0 {
        let mut lanes = [0_u64; 8];
        for lane in 0..8 {
            let (m, a) = JUMP_32[lane];
            lanes[lane] = state.wrapping_mul(m).wrapping_add(a);
        }
        let mut v_max = _mm256_setzero_si256();
        let (mut hit_lo, mut hit_hi, mut val_lo, mut val_hi) = (0_u64, 0_u64, 0_u64, 0_u64);

        let mut next8 = |advance: bool| -> (__m256i, __m256i) {
            let mut b64 = [0_u64; 8];
            for lane in 0..8 {
                b64[lane] = u64::from(((lanes[lane] >> 17) as u32) & 0x7FFF_FFFF);
                if advance {
                    lanes[lane] = lanes[lane].wrapping_mul(m8).wrapping_add(a8);
                }
            }
            let b_lo = unsafe { _mm256_loadu_si256(b64.as_ptr().cast()) };
            let b_hi = unsafe { _mm256_loadu_si256(b64.as_ptr().add(4).cast()) };
            v_max = _mm256_max_epu32(v_max, _mm256_max_epu32(b_lo, b_hi));
            let rx_lo =
                unsafe { avx2_rem_4(b_lo, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) };
            let rx_hi =
                unsafe { avx2_rem_4(b_hi, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) };
            let rx = unsafe { avx2_pack_8(rx_lo, rx_hi) };
            let ry = if p.same_dim {
                rx
            } else {
                let ry_lo =
                    unsafe { avx2_rem_4(b_lo, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) };
                let ry_hi =
                    unsafe { avx2_rem_4(b_hi, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) };
                unsafe { avx2_pack_8(ry_lo, ry_hi) }
            };
            (rx, ry)
        };

        let (mut rx_prev, ry0) = next8(true);
        let mut rot_prev = _mm256_permutevar8x32_epi32(ry0, v_rot);

        for chunk in 1_u32..16 {
            let (rx_cur, ry_cur) = next8(chunk < 15);
            let rot_cur = _mm256_permutevar8x32_epi32(ry_cur, v_rot);
            let ry_pair = _mm256_blend_epi32::<0x80>(rot_prev, rot_cur);
            let h8 = unsafe { avx2_lookup_8(rx_prev, ry_pair, v_cols_lo, v_cols_hi, wide8) };
            let shift = ((chunk - 1) & 7) * 8;
            if chunk <= 8 {
                hit_lo |= u64::from(h8) << shift;
            } else {
                hit_hi |= u64::from(h8) << shift;
            }
            if p.check_valid {
                let v8 = unsafe { avx2_lookup_8(rx_prev, ry_pair, v_valid_lo, v_valid_hi, wide8) };
                if chunk <= 8 {
                    val_lo |= u64::from(v8) << shift;
                } else {
                    val_hi |= u64::from(v8) << shift;
                }
            }
            rx_prev = rx_cur;
            rot_prev = rot_cur;
        }

        let h4 = unsafe { avx2_lookup_8(rx_prev, rot_prev, v_cols_lo, v_cols_hi, wide8) } & 0x0F;
        hit_hi |= u64::from(h4) << 56;
        if p.check_valid {
            let v4 =
                unsafe { avx2_lookup_8(rx_prev, rot_prev, v_valid_lo, v_valid_hi, wide8) } & 0x0F;
            val_hi |= u64::from(v4) << 56;
        }

        if _mm256_movemask_epi8(_mm256_cmpgt_epi32(v_max, v_limit_m1)) != 0 {
            let (found, rem, next_state) = step_block_slow(
                cols,
                valid_cols,
                x_bound,
                y_bound,
                remaining,
                p.check_valid,
                state,
                generator,
            );
            remaining = rem;
            state = next_state;
            if let Some((x, y)) = found {
                return Some((x, y, remaining));
            }
            continue;
        }

        let hit_bits = u128::from(hit_lo) | (u128::from(hit_hi) << 64);
        let valid_bits = u128::from(val_lo) | (u128::from(val_hi) << 64);
        if let Some(found) = advance_block_lut(
            hit_bits,
            valid_bits,
            &mut remaining,
            &mut state,
            p,
            generator,
        ) {
            return Some(found);
        }
    }

    generator.set_state(state);
    None
}
