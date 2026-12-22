//! 16-row-parallel 8-connected bitboard connectivity check in one `__m256i`
//! (`16x u16`) with O(1) row/column gap & start-isolation fast-rejects and a
//! 2x-unrolled 8-connected wavefront for `PathFinder::all_open_rows_connected`.

#![allow(unsafe_code)]

use std::arch::x86_64::{
    __m256i, _mm256_and_si256, _mm256_loadu_si256, _mm256_or_si256, _mm256_slli_epi16,
    _mm256_srli_epi16, _mm256_testc_si256,
};

use crate::patch_cluster_x86::{shift_u16_rows_down_1, shift_u16_rows_up_1};

/// 16-row-parallel 8-connected connectivity check covering 100% of SHPD room
/// patches (`width <= 16, height <= 16`).
pub(crate) fn try_all_open_rows_connected_16x16_x86(
    open_rows: &[u64],
    width: usize,
    start_x: usize,
    start_y: usize,
) -> Option<bool> {
    let height = open_rows.len();
    if width == 0 || width > 16 || height == 0 || height > 16 {
        return None;
    }
    if cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 verified above; bounds `1..=16` checked above.
        return Some(unsafe {
            all_open_rows_connected_16x16_avx2(open_rows, width, start_x, start_y)
        });
    }
    None
}

#[inline]
const fn is_single_contiguous_run(mask: u32) -> bool {
    let shifted = mask.wrapping_add(mask & mask.wrapping_neg());
    (shifted & shifted.wrapping_sub(1)) == 0
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn step_wavefront_8_avx2(reach: __m256i, open: __m256i) -> __m256i {
    let h = _mm256_or_si256(
        reach,
        _mm256_or_si256(_mm256_slli_epi16::<1>(reach), _mm256_srli_epi16::<1>(reach)),
    );
    let above = unsafe { shift_u16_rows_up_1(h) };
    let below = unsafe { shift_u16_rows_down_1(h) };
    let nb8 = _mm256_or_si256(h, _mm256_or_si256(above, below));
    _mm256_or_si256(reach, _mm256_and_si256(nb8, open))
}

#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation)]
unsafe fn all_open_rows_connected_16x16_avx2(
    open_rows: &[u64],
    width: usize,
    start_x: usize,
    start_y: usize,
) -> bool {
    let height = open_rows.len();
    let row_mask = if width == 16 {
        u16::MAX
    } else {
        (1_u16 << width) - 1
    };

    let mut open_buf = [0_u16; 16];
    let mut row_non_empty = 0_u32;
    let mut col_or = 0_u32;
    for (y, &src) in open_rows.iter().enumerate() {
        let bits = (src as u16) & row_mask;
        open_buf[y] = bits;
        row_non_empty |= u32::from(bits != 0) << y;
        col_or |= u32::from(bits);
    }
    if row_non_empty == 0 {
        return true;
    }

    // Any zero row or zero column separating non-empty open regions makes
    // 8-connected reachability impossible.
    if !is_single_contiguous_run(row_non_empty | (1_u32 << start_y))
        || !is_single_contiguous_run(col_or | (1_u32 << start_x))
    {
        return false;
    }

    // If no open cell lies in the 3x3 neighborhood of `start`, `start` cannot
    // reach any of the non-empty open cells.
    let nb3_x = ((7_u32 << start_x) >> 1) & 0xFFFF;
    let mut start_nb = u32::from(open_buf[start_y]);
    if start_y > 0 {
        start_nb |= u32::from(open_buf[start_y - 1]);
    }
    if start_y + 1 < height {
        start_nb |= u32::from(open_buf[start_y + 1]);
    }
    if (start_nb & nb3_x) == 0 {
        return false;
    }

    let mut seed_buf = [0_u16; 16];
    seed_buf[start_y] = 1_u16 << start_x;
    let open = unsafe { _mm256_loadu_si256(open_buf.as_ptr().cast()) };
    let mut reach = unsafe { _mm256_loadu_si256(seed_buf.as_ptr().cast()) };

    if _mm256_testc_si256(reach, open) != 0 {
        return true;
    }

    loop {
        let reach1 = unsafe { step_wavefront_8_avx2(reach, open) };
        let reach2 = unsafe { step_wavefront_8_avx2(reach1, open) };
        if _mm256_testc_si256(reach2, open) != 0 {
            return true;
        }
        if _mm256_testc_si256(reach1, reach2) != 0 {
            return false;
        }
        reach = reach2;
    }
}
