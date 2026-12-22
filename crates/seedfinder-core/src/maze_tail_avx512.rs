//! Single non-monomorphized AVX-512 (`vpmullq` + `vpmuludq` + `vpermt2d`)
//! 128-state block stepper for `maze::grow_maze`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::x86_64::{
    __m128i, __m512i, _mm_cvtsi32_si128, _mm512_add_epi64, _mm512_alignr_epi32, _mm512_and_si512,
    _mm512_cmpge_epu32_mask, _mm512_load_si512, _mm512_loadu_si512, _mm512_max_epu32,
    _mm512_mul_epu32, _mm512_mullo_epi64, _mm512_permutex2var_epi32, _mm512_set1_epi32,
    _mm512_set1_epi64, _mm512_setzero_si512, _mm512_srl_epi32, _mm512_srl_epi64, _mm512_srli_epi64,
    _mm512_srlv_epi32, _mm512_sub_epi32, _mm512_test_epi32_mask,
};

use crate::maze_tail::step_block_slow;
use crate::maze_tail_x86::{
    INIT_A0, INIT_A1, INIT_M0, INIT_M1, JUMP_16, MazeStepParams, PACK_EVEN_IDX, advance_block_lut,
    load_cols_u32_32,
};
use crate::rng::{FastBound, JavaRandom};

#[inline]
#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn avx512_rem_8(
    b: __m512i,
    pow2: bool,
    v_pow2_shift: __m128i,
    v_recip: __m512i,
    v_bshift: __m128i,
    v_div: __m512i,
) -> __m512i {
    if pow2 {
        _mm512_srl_epi32(b, v_pow2_shift)
    } else {
        let q = _mm512_srl_epi64(_mm512_mul_epu32(b, v_recip), v_bshift);
        _mm512_sub_epi32(b, _mm512_mul_epu32(q, v_div))
    }
}

#[inline]
#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn avx512_lookup_16(
    rx: __m512i,
    ry: __m512i,
    v_lo: __m512i,
    v_hi: __m512i,
    v_ones: __m512i,
) -> u16 {
    let col = _mm512_permutex2var_epi32(v_lo, rx, v_hi);
    let shifted = _mm512_srlv_epi32(col, ry);
    _mm512_test_epi32_mask(shifted, v_ones)
}

#[target_feature(enable = "avx512f,avx512dq")]
#[allow(clippy::cast_possible_wrap, clippy::too_many_lines)]
pub(crate) unsafe fn step_avx512(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    mut remaining: i32,
    p: MazeStepParams,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let (c_lo, c_hi) = load_cols_u32_32(cols);
    let v_cols_lo = unsafe { _mm512_loadu_si512(c_lo.as_ptr().cast()) };
    let v_cols_hi = unsafe { _mm512_loadu_si512(c_hi.as_ptr().cast()) };
    let (v_valid_lo, v_valid_hi) = if p.check_valid {
        let (vl, vh) = load_cols_u32_32(valid_cols);
        (unsafe { _mm512_loadu_si512(vl.as_ptr().cast()) }, unsafe {
            _mm512_loadu_si512(vh.as_ptr().cast())
        })
    } else {
        (_mm512_setzero_si512(), _mm512_setzero_si512())
    };

    let v_m16 = _mm512_set1_epi64(JUMP_16.0 as i64);
    let v_a16 = _mm512_set1_epi64(JUMP_16.1 as i64);
    let v_mask31 = _mm512_set1_epi64(0x7FFF_FFFF);
    let v_pack_idx = unsafe { _mm512_load_si512(PACK_EVEN_IDX.0.as_ptr().cast()) };
    let v_ones = _mm512_set1_epi32(1);

    let v_x_p2 = _mm_cvtsi32_si128(p.x_shift as i32);
    let v_x_recip = _mm512_set1_epi64(i64::from(p.x_rem.recip));
    let v_x_bshift = _mm_cvtsi32_si128(p.x_rem.shift as i32);
    let v_x_div = _mm512_set1_epi64(i64::from(p.x_rem.divisor));

    let v_y_p2 = _mm_cvtsi32_si128(p.y_shift as i32);
    let v_y_recip = _mm512_set1_epi64(i64::from(p.y_rem.recip));
    let v_y_bshift = _mm_cvtsi32_si128(p.y_rem.shift as i32);
    let v_y_div = _mm512_set1_epi64(i64::from(p.y_rem.divisor));

    let mut state = generator.state();

    while remaining > 0 {
        let v_s = _mm512_set1_epi64(state as i64);
        let mut s_lo = _mm512_add_epi64(
            _mm512_mullo_epi64(v_s, unsafe { _mm512_load_si512(INIT_M0.0.as_ptr().cast()) }),
            unsafe { _mm512_load_si512(INIT_A0.0.as_ptr().cast()) },
        );
        let mut s_hi = _mm512_add_epi64(
            _mm512_mullo_epi64(v_s, unsafe { _mm512_load_si512(INIT_M1.0.as_ptr().cast()) }),
            unsafe { _mm512_load_si512(INIT_A1.0.as_ptr().cast()) },
        );

        let (mut hit_lo, mut hit_hi, mut val_lo, mut val_hi) = (0_u64, 0_u64, 0_u64, 0_u64);

        let b_lo = _mm512_and_si512(_mm512_srli_epi64::<17>(s_lo), v_mask31);
        let b_hi = _mm512_and_si512(_mm512_srli_epi64::<17>(s_hi), v_mask31);
        let mut v_max = _mm512_max_epu32(b_lo, b_hi);
        s_lo = _mm512_add_epi64(_mm512_mullo_epi64(s_lo, v_m16), v_a16);
        s_hi = _mm512_add_epi64(_mm512_mullo_epi64(s_hi, v_m16), v_a16);

        let rx_lo = unsafe { avx512_rem_8(b_lo, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) };
        let rx_hi = unsafe { avx512_rem_8(b_hi, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) };
        let mut rx_prev = _mm512_permutex2var_epi32(rx_lo, v_pack_idx, rx_hi);
        let mut ry_prev = if p.same_dim {
            rx_prev
        } else {
            let ry_lo =
                unsafe { avx512_rem_8(b_lo, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) };
            let ry_hi =
                unsafe { avx512_rem_8(b_hi, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) };
            _mm512_permutex2var_epi32(ry_lo, v_pack_idx, ry_hi)
        };

        for chunk in 1_u32..8 {
            let b_lo = _mm512_and_si512(_mm512_srli_epi64::<17>(s_lo), v_mask31);
            let b_hi = _mm512_and_si512(_mm512_srli_epi64::<17>(s_hi), v_mask31);
            v_max = _mm512_max_epu32(v_max, _mm512_max_epu32(b_lo, b_hi));
            if chunk < 7 {
                s_lo = _mm512_add_epi64(_mm512_mullo_epi64(s_lo, v_m16), v_a16);
                s_hi = _mm512_add_epi64(_mm512_mullo_epi64(s_hi, v_m16), v_a16);
            }

            let rx_lo =
                unsafe { avx512_rem_8(b_lo, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) };
            let rx_hi =
                unsafe { avx512_rem_8(b_hi, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) };
            let rx_cur = _mm512_permutex2var_epi32(rx_lo, v_pack_idx, rx_hi);
            let ry_cur = if p.same_dim {
                rx_cur
            } else {
                let ry_lo =
                    unsafe { avx512_rem_8(b_lo, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) };
                let ry_hi =
                    unsafe { avx512_rem_8(b_hi, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) };
                _mm512_permutex2var_epi32(ry_lo, v_pack_idx, ry_hi)
            };

            let ry_pair = _mm512_alignr_epi32::<1>(ry_cur, ry_prev);
            let h16 = unsafe { avx512_lookup_16(rx_prev, ry_pair, v_cols_lo, v_cols_hi, v_ones) };
            let shift = ((chunk - 1) & 3) * 16;
            if chunk <= 4 {
                hit_lo |= u64::from(h16) << shift;
            } else {
                hit_hi |= u64::from(h16) << shift;
            }
            if p.check_valid {
                let v16 =
                    unsafe { avx512_lookup_16(rx_prev, ry_pair, v_valid_lo, v_valid_hi, v_ones) };
                if chunk <= 4 {
                    val_lo |= u64::from(v16) << shift;
                } else {
                    val_hi |= u64::from(v16) << shift;
                }
            }
            rx_prev = rx_cur;
            ry_prev = ry_cur;
        }

        let ry_tail = _mm512_alignr_epi32::<1>(ry_prev, ry_prev);
        let h12 =
            unsafe { avx512_lookup_16(rx_prev, ry_tail, v_cols_lo, v_cols_hi, v_ones) } & 0x0FFF;
        hit_hi |= u64::from(h12) << 48;
        if p.check_valid {
            let v12 = unsafe { avx512_lookup_16(rx_prev, ry_tail, v_valid_lo, v_valid_hi, v_ones) }
                & 0x0FFF;
            val_hi |= u64::from(v12) << 48;
        }

        if _mm512_cmpge_epu32_mask(v_max, _mm512_set1_epi32(p.min_limit as i32)) != 0 {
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
