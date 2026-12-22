//! Multi-Flip Lane Reuse AVX-512 (8-try) fill-rate correction with branchless
//! `tzcnt` candidate bitmask extraction for `patch_fill::correct_fill_bits`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::x86_64::{
    __m128i, __m256i, __m512i, _mm_cvtsi32_si128, _mm256_abs_epi32, _mm256_and_si256,
    _mm256_castsi256_ps, _mm256_cmpgt_epi32, _mm256_movemask_ps, _mm256_set1_epi32,
    _mm256_storeu_si256, _mm256_sub_epi32, _mm512_add_epi64, _mm512_and_si512,
    _mm512_cmpge_epu64_mask, _mm512_cvtepi64_epi32, _mm512_load_si512, _mm512_mul_epu32,
    _mm512_mullo_epi64, _mm512_set1_epi64, _mm512_setzero_si512, _mm512_srl_epi32,
    _mm512_srl_epi64, _mm512_srli_epi64, _mm512_storeu_si512, _mm512_sub_epi32,
};

use crate::patch_fill::{apply_flip_3x3, pick_cell_slow_bounds};
use crate::rng::{FastRem31, JavaRandom, LCG_MASK, SmallBound31, lcg_jump_params};

#[repr(C, align(64))]
struct Align64<T>(T);

#[derive(Clone, Copy)]
pub(crate) struct PatchFillParams {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) x_pow2: bool,
    pub(crate) y_pow2: bool,
    pub(crate) x_shift: u32,
    pub(crate) y_shift: u32,
    pub(crate) x_limit: u32,
    pub(crate) y_limit: u32,
    pub(crate) x_rem: FastRem31,
    pub(crate) y_rem: FastRem31,
}

impl PatchFillParams {
    #[inline]
    #[allow(clippy::cast_sign_loss)]
    pub(crate) fn new(width: i32, height: i32) -> Self {
        let (w, h) = ((width - 2) as u32, (height - 2) as u32);
        let xb = SmallBound31::new(w);
        let yb = SmallBound31::new(h);
        Self {
            width,
            height,
            x_pow2: w.is_power_of_two(),
            y_pow2: h.is_power_of_two(),
            x_shift: xb.pow2_shift,
            y_shift: yb.pow2_shift,
            x_limit: xb.limit,
            y_limit: yb.limit,
            x_rem: xb.rem,
            y_rem: yb.rem,
        }
    }
}

const fn make_jump_tables(start: u64) -> ([u64; 8], [u64; 8]) {
    let (mut ms, mut as_, mut i) = ([0_u64; 8], [0_u64; 8], 0);
    while i < 8 {
        (ms[i], as_[i]) = lcg_jump_params(start + (i as u64) * 2);
        i += 1;
    }
    (ms, as_)
}

const ODD_TABLES: ([u64; 8], [u64; 8]) = make_jump_tables(1);
const EVEN_TABLES: ([u64; 8], [u64; 8]) = make_jump_tables(2);
static ODD_M: Align64<[u64; 8]> = Align64(ODD_TABLES.0);
static ODD_A: Align64<[u64; 8]> = Align64(ODD_TABLES.1);
static EVEN_M: Align64<[u64; 8]> = Align64(EVEN_TABLES.0);
static EVEN_A: Align64<[u64; 8]> = Align64(EVEN_TABLES.1);
const JUMP_16: (u64, u64) = lcg_jump_params(16);

pub(crate) fn try_correct_fill_x86(
    rows: &mut [u64],
    p: PatchFillParams,
    fill_difference: i32,
    generator: &mut JavaRandom,
) -> bool {
    #[cfg(all(target_feature = "avx512f", target_feature = "avx512dq"))]
    {
        unsafe { correct_fill_avx512(rows, p, fill_difference, generator) };
        true
    }
    #[cfg(not(all(target_feature = "avx512f", target_feature = "avx512dq")))]
    {
        if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512dq") {
            unsafe { correct_fill_avx512(rows, p, fill_difference, generator) };
            return true;
        }
        if cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2") {
            unsafe {
                crate::patch_fill_avx2::correct_fill_avx2(rows, p, fill_difference, generator);
            }
            return true;
        }
        false
    }
}

#[inline]
#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn avx512_rem_8(
    b: __m512i,
    pow2: bool,
    v_p2: __m128i,
    v_recip: __m512i,
    v_bshift: __m128i,
    v_div: __m512i,
) -> __m512i {
    if pow2 {
        _mm512_srl_epi32(b, v_p2)
    } else {
        let q = _mm512_srl_epi64(_mm512_mul_epu32(b, v_recip), v_bshift);
        _mm512_sub_epi32(b, _mm512_mul_epu32(q, v_div))
    }
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
unsafe fn build_match_mask_8(rows: &[u64], xs: &[u32; 8], ys: &[u32; 8], xor_mask: u32) -> u32 {
    // SAFETY: caller guarantees every `ys[k] in 1..=height-2` and `rows.len() == height`.
    let raw = unsafe {
        (((*rows.get_unchecked(ys[0] as usize) >> xs[0]) & 1) as u32)
            | ((((*rows.get_unchecked(ys[1] as usize) >> xs[1]) & 1) as u32) << 1)
            | ((((*rows.get_unchecked(ys[2] as usize) >> xs[2]) & 1) as u32) << 2)
            | ((((*rows.get_unchecked(ys[3] as usize) >> xs[3]) & 1) as u32) << 3)
            | ((((*rows.get_unchecked(ys[4] as usize) >> xs[4]) & 1) as u32) << 4)
            | ((((*rows.get_unchecked(ys[5] as usize) >> xs[5]) & 1) as u32) << 5)
            | ((((*rows.get_unchecked(ys[6] as usize) >> xs[6]) & 1) as u32) << 6)
            | ((((*rows.get_unchecked(ys[7] as usize) >> xs[7]) & 1) as u32) << 7)
    };
    raw ^ xor_mask
}

#[target_feature(enable = "avx512f,avx512dq")]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::manual_div_ceil,
    clippy::too_many_lines
)]
pub(crate) unsafe fn correct_fill_avx512(
    rows: &mut [u64],
    p: PatchFillParams,
    mut fill_difference: i32,
    generator: &mut JavaRandom,
) {
    let max_tries = (p.width.wrapping_mul(p.height) + 9) / 10;
    let growing = fill_difference < 0;
    let target_bit = u64::from(growing);
    let xor_mask = if growing { 0_u32 } else { 0xFF_u32 };

    let v_m16 = _mm512_set1_epi64(JUMP_16.0 as i64);
    let v_a16 = _mm512_set1_epi64(JUMP_16.1 as i64);
    let v_mask31 = _mm512_set1_epi64(0x7FFF_FFFF);
    let v_one64 = _mm512_set1_epi64(1);
    let v_two32 = _mm256_set1_epi32(2);
    let v_x_p2 = _mm_cvtsi32_si128(p.x_shift as i32);
    let v_x_recip = _mm512_set1_epi64(i64::from(p.x_rem.recip));
    let v_x_bshift = _mm_cvtsi32_si128(p.x_rem.shift as i32);
    let v_x_div = _mm512_set1_epi64(i64::from(p.x_rem.divisor));
    let v_x_limit = _mm512_set1_epi64(i64::from(p.x_limit));
    let v_y_p2 = _mm_cvtsi32_si128(p.y_shift as i32);
    let v_y_recip = _mm512_set1_epi64(i64::from(p.y_rem.recip));
    let v_y_bshift = _mm_cvtsi32_si128(p.y_rem.shift as i32);
    let v_y_div = _mm512_set1_epi64(i64::from(p.y_rem.divisor));
    let v_y_limit = _mm512_set1_epi64(i64::from(p.y_limit));

    let (mut xs, mut ys) = ([0_u32; 8], [0_u32; 8]);
    let (mut init_state, mut tries, mut need_seed, mut batch_idx) =
        (generator.state(), 0_i32, true, 0_usize);
    let zero512 = _mm512_setzero_si512();
    let (mut prev_sy, mut sx, mut sy) = (zero512, zero512, zero512);

    while fill_difference != 0 {
        if need_seed {
            let v_s = _mm512_set1_epi64(init_state as i64);
            sx = _mm512_add_epi64(
                _mm512_mullo_epi64(v_s, unsafe { _mm512_load_si512(ODD_M.0.as_ptr().cast()) }),
                unsafe { _mm512_load_si512(ODD_A.0.as_ptr().cast()) },
            );
            sy = _mm512_add_epi64(
                _mm512_mullo_epi64(v_s, unsafe { _mm512_load_si512(EVEN_M.0.as_ptr().cast()) }),
                unsafe { _mm512_load_si512(EVEN_A.0.as_ptr().cast()) },
            );
            (batch_idx, need_seed) = (0, false);
        } else {
            prev_sy = sy;
            sx = _mm512_add_epi64(_mm512_mullo_epi64(sx, v_m16), v_a16);
            sy = _mm512_add_epi64(_mm512_mullo_epi64(sy, v_m16), v_a16);
            batch_idx += 1;
        }

        let bx = _mm512_and_si512(_mm512_srli_epi64::<17>(sx), v_mask31);
        let by = _mm512_and_si512(_mm512_srli_epi64::<17>(sy), v_mask31);
        let rej_mask =
            _mm512_cmpge_epu64_mask(bx, v_x_limit) | _mm512_cmpge_epu64_mask(by, v_y_limit);

        let rx = _mm512_add_epi64(
            unsafe { avx512_rem_8(bx, p.x_pow2, v_x_p2, v_x_recip, v_x_bshift, v_x_div) },
            v_one64,
        );
        let ry = _mm512_add_epi64(
            unsafe { avx512_rem_8(by, p.y_pow2, v_y_p2, v_y_recip, v_y_bshift, v_y_div) },
            v_one64,
        );
        let rx32: __m256i = _mm512_cvtepi64_epi32(rx);
        let ry32: __m256i = _mm512_cvtepi64_epi32(ry);
        unsafe {
            _mm256_storeu_si256(xs.as_mut_ptr().cast(), rx32);
            _mm256_storeu_si256(ys.as_mut_ptr().cast(), ry32);
        }

        let limit_lanes = rej_mask.trailing_zeros() as usize;
        let valid_all = (1_u32 << limit_lanes) - 1;
        let mut lane = 0_usize;

        if limit_lanes > 0 {
            let mut match_mask = unsafe { build_match_mask_8(rows, &xs, &ys, xor_mask) };
            loop {
                let valid_window = valid_all & !((1_u32 << lane) - 1);
                let forced = lane + (max_tries - tries - 1).max(0) as usize;
                let forced_bit = u32::from(forced < limit_lanes) << (forced & 7);
                let next_mask = (match_mask & valid_window) | forced_bit;
                if next_mask == 0 {
                    tries = tries.wrapping_add((limit_lanes - lane) as i32);
                    lane = limit_lanes;
                    break;
                }
                let hit_lane = next_mask.trailing_zeros() as usize;
                let (hx, hy) = (xs[hit_lane], ys[hit_lane]);
                fill_difference =
                    apply_flip_3x3(rows, hx as usize, hy as usize, fill_difference, growing);
                (tries, lane) = (0, hit_lane + 1);
                if fill_difference == 0 {
                    generator.set_state(unsafe { lane_state_512(sy, hit_lane) });
                    return;
                }
                if lane >= limit_lanes {
                    break;
                }
                // `fill_difference != 0` sets all 9 cells in the 3x3 box to `target_bit`.
                let in_x = _mm256_cmpgt_epi32(
                    v_two32,
                    _mm256_abs_epi32(_mm256_sub_epi32(rx32, _mm256_set1_epi32(hx as i32))),
                );
                let in_y = _mm256_cmpgt_epi32(
                    v_two32,
                    _mm256_abs_epi32(_mm256_sub_epi32(ry32, _mm256_set1_epi32(hy as i32))),
                );
                match_mask |=
                    _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_and_si256(in_x, in_y))) as u32;
            }
        }

        if limit_lanes < 8 {
            let cur_state = if lane > 0 {
                unsafe { lane_state_512(sy, lane - 1) }
            } else if batch_idx == 0 {
                init_state
            } else {
                unsafe { lane_state_512(prev_sy, 7) }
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
            if fill_difference == 0 {
                generator.set_state(next_state);
                return;
            }
            (init_state, need_seed) = (next_state, true);
        }
    }
}

#[inline]
#[target_feature(enable = "avx512f")]
unsafe fn lane_state_512(v: __m512i, lane: usize) -> u64 {
    let mut arr = [0_u64; 8];
    unsafe { _mm512_storeu_si512(arr.as_mut_ptr().cast(), v) };
    arr[lane] & LCG_MASK
}
