//! `x86_64` AVX-512 and AVX2 bit-fill kernels for
//! `RandomStack::fill_f32_below_bits` plus re-exports of the clustering and
//! 16x16 connectivity SIMD kernels.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::x86_64::{
    _mm256_castsi256_ps, _mm256_cmpgt_epi32, _mm256_movemask_ps, _mm256_set1_epi32,
    _mm256_srli_epi32, _mm256_storeu_si256, _mm512_add_epi64, _mm512_and_si512,
    _mm512_cmplt_epu64_mask, _mm512_load_si512, _mm512_mullo_epi64, _mm512_set1_epi64,
    _mm512_storeu_si512,
};

use crate::maze_tail_x86::{INIT_A0, INIT_A1, INIT_M0, INIT_M1, JUMP_16};
pub(crate) use crate::patch_cluster_x86::{clustering_interior_rows_x86, try_clustering_16x16_x86};
pub(crate) use crate::patch_connect_x86::try_wavefront_16x16_x86;
use crate::rng::LCG_MASK;
use crate::rng::lanes::{advance_lanes, initial_lanes};

/// Produce packed rows on CPUs with 16-lane or 8-lane fill support.
pub(crate) fn try_fill_f32_below_bits_x86<const COUNT: bool>(
    state: &mut u64,
    rows: &mut [u64],
    width: usize,
    threshold: u64,
) -> Option<i32> {
    if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512dq") {
        // SAFETY: AVX-512F + AVX-512DQ verified above.
        return Some(unsafe { fill_f32_below_bits_avx512(state, rows, width, threshold) });
    }
    if width >= 8 && is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 verified above.
        return Some(unsafe { fill_f32_below_bits_avx2::<COUNT>(state, rows, width, threshold) });
    }
    None
}

/// The upper 24 bits of each state hold the Java float sample. Both these
/// samples and the integer threshold fit in a signed AVX2 comparison.
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
fn fill_f32_below_bits_avx2<const COUNT: bool>(
    state: &mut u64,
    rows: &mut [u64],
    width: usize,
    threshold: u64,
) -> i32 {
    let mut remaining = rows.len() * width;
    if remaining == 0 {
        return 0;
    }
    let row_mask = u64::MAX >> (64 - width);
    let threshold = _mm256_set1_epi32(threshold as i32);
    let mask = |high| {
        let selected = _mm256_cmpgt_epi32(threshold, _mm256_srli_epi32::<8>(high));
        u64::from(_mm256_movemask_ps(_mm256_castsi256_ps(selected)).unsigned_abs())
    };
    let (mut low, mut high) = initial_lanes(*state);
    let (mut row_idx, mut col, mut cur_row) = (0, 0, 0);
    let mut filled = 0;
    while remaining > 8 {
        let byte = mask(high);
        advance_lanes(&mut low, &mut high);
        if COUNT {
            filled += byte.count_ones() as i32;
        }
        push_bits_wide(
            byte,
            8,
            width,
            row_mask,
            rows,
            &mut row_idx,
            &mut col,
            &mut cur_row,
        );
        remaining -= 8;
    }

    // At most eight bits remain, so they end exactly on the last row.
    let tail = mask(high) & ((1 << remaining) - 1);
    rows[row_idx] = cur_row | (tail << col);
    if COUNT {
        filled += tail.count_ones() as i32;
    }
    let (mut lows, mut highs) = ([0_u32; 8], [0_u32; 8]);
    // SAFETY: each output array holds eight u32 lanes.
    unsafe {
        _mm256_storeu_si256(lows.as_mut_ptr().cast(), low);
        _mm256_storeu_si256(highs.as_mut_ptr().cast(), high);
    }
    let last = remaining - 1;
    *state = (u64::from(highs[last]) << 16) | u64::from(lows[last]);
    filled
}

#[inline(always)]
#[allow(clippy::inline_always, clippy::too_many_arguments)]
fn push_bits_wide(
    bits: u64,
    nbits: usize,
    width: usize,
    row_mask: u64,
    rows: &mut [u64],
    row_idx: &mut usize,
    col: &mut usize,
    cur_row: &mut u64,
) {
    *cur_row |= bits << *col;
    *col += nbits;
    if *col >= width {
        rows[*row_idx] = *cur_row & row_mask;
        *row_idx += 1;
        *col -= width;
        *cur_row = if *col > 0 { bits >> (nbits - *col) } else { 0 };
    }
}

#[inline(always)]
#[allow(clippy::inline_always, clippy::too_many_arguments)]
fn push_bits_any(
    mut pending: u64,
    mut pending_bits: usize,
    width: usize,
    rows: &mut [u64],
    row_idx: &mut usize,
    col: &mut usize,
    cur_row: &mut u64,
) {
    while pending_bits > 0 {
        let take = (width - *col).min(pending_bits);
        let take_mask = if take == 64 {
            u64::MAX
        } else {
            (1_u64 << take) - 1
        };
        *cur_row |= (pending & take_mask) << *col;
        pending >>= take;
        pending_bits -= take;
        *col += take;
        if *col == width {
            rows[*row_idx] = *cur_row;
            *row_idx += 1;
            *cur_row = 0;
            *col = 0;
        }
    }
}

#[target_feature(enable = "avx512f,avx512dq")]
#[allow(clippy::cast_possible_wrap, clippy::too_many_lines)]
unsafe fn fill_f32_below_bits_avx512(
    state: &mut u64,
    rows: &mut [u64],
    width: usize,
    threshold: u64,
) -> i32 {
    let total = rows.len() * width;
    if total == 0 {
        return 0;
    }
    let row_mask = if width == 64 {
        u64::MAX
    } else {
        (1_u64 << width) - 1
    };

    let v_init_m0 = unsafe { _mm512_load_si512(INIT_M0.0.as_ptr().cast()) };
    let v_init_a0 = unsafe { _mm512_load_si512(INIT_A0.0.as_ptr().cast()) };
    let v_init_m1 = unsafe { _mm512_load_si512(INIT_M1.0.as_ptr().cast()) };
    let v_init_a1 = unsafe { _mm512_load_si512(INIT_A1.0.as_ptr().cast()) };
    let v_m16 = _mm512_set1_epi64(JUMP_16.0 as i64);
    let v_a16 = _mm512_set1_epi64(JUMP_16.1 as i64);
    let v_mask48 = _mm512_set1_epi64(LCG_MASK as i64);
    let v_thresh = _mm512_set1_epi64((threshold << 24) as i64);

    let v_s = _mm512_set1_epi64(*state as i64);
    let mut s_lo = _mm512_add_epi64(_mm512_mullo_epi64(v_s, v_init_m0), v_init_a0);
    let mut s_hi = _mm512_add_epi64(_mm512_mullo_epi64(v_s, v_init_m1), v_init_a1);
    let mut last_hi = s_hi;

    let chunks16 = total / 16;
    let rem = total % 16;
    let mut filled = 0_i32;
    let mut row_idx = 0_usize;
    let mut col = 0_usize;
    let mut cur_row = 0_u64;

    for _ in 0..chunks16 {
        let m_lo = _mm512_cmplt_epu64_mask(_mm512_and_si512(s_lo, v_mask48), v_thresh);
        let m_hi = _mm512_cmplt_epu64_mask(_mm512_and_si512(s_hi, v_mask48), v_thresh);
        last_hi = s_hi;
        s_lo = _mm512_add_epi64(_mm512_mullo_epi64(s_lo, v_m16), v_a16);
        s_hi = _mm512_add_epi64(_mm512_mullo_epi64(s_hi, v_m16), v_a16);

        let w16 = u64::from(m_lo) | (u64::from(m_hi) << 8);
        filled += w16.count_ones() as i32;
        if width >= 16 {
            push_bits_wide(
                w16,
                16,
                width,
                row_mask,
                rows,
                &mut row_idx,
                &mut col,
                &mut cur_row,
            );
        } else if width >= 8 {
            push_bits_wide(
                u64::from(m_lo),
                8,
                width,
                row_mask,
                rows,
                &mut row_idx,
                &mut col,
                &mut cur_row,
            );
            push_bits_wide(
                u64::from(m_hi),
                8,
                width,
                row_mask,
                rows,
                &mut row_idx,
                &mut col,
                &mut cur_row,
            );
        } else {
            push_bits_any(w16, 16, width, rows, &mut row_idx, &mut col, &mut cur_row);
        }
    }

    let mut tmp = [0_u64; 8];
    if rem > 0 {
        let m_lo = _mm512_cmplt_epu64_mask(_mm512_and_si512(s_lo, v_mask48), v_thresh);
        let m_hi = if rem > 8 {
            _mm512_cmplt_epu64_mask(_mm512_and_si512(s_hi, v_mask48), v_thresh)
        } else {
            0
        };
        let tail_bits = (u64::from(m_lo) | (u64::from(m_hi) << 8)) & ((1_u64 << rem) - 1);
        filled += tail_bits.count_ones() as i32;
        push_bits_any(
            tail_bits,
            rem,
            width,
            rows,
            &mut row_idx,
            &mut col,
            &mut cur_row,
        );
        if rem <= 8 {
            unsafe { _mm512_storeu_si512(tmp.as_mut_ptr().cast(), s_lo) };
            *state = tmp[rem - 1] & LCG_MASK;
        } else {
            unsafe { _mm512_storeu_si512(tmp.as_mut_ptr().cast(), s_hi) };
            *state = tmp[rem - 9] & LCG_MASK;
        }
    } else {
        unsafe { _mm512_storeu_si512(tmp.as_mut_ptr().cast(), last_hi) };
        *state = tmp[7] & LCG_MASK;
    }

    debug_assert_eq!(row_idx, rows.len());
    debug_assert_eq!(col, 0);
    filled
}
