//! 16-row-parallel 8-connected bitboard wavefront in one `__m256i` (`16x u16`)
//! for `PathFinder::all_open_rows_connected` (paired with shared O(1) fast-rejects
//! in `patch_connect`).

#![allow(unsafe_code)]

use std::arch::x86_64::{
    __m256i, _mm256_and_si256, _mm256_loadu_si256, _mm256_or_si256, _mm256_slli_epi16,
    _mm256_srli_epi16, _mm256_testc_si256,
};

use crate::patch_cluster_x86::{shift_u16_rows_down_1, shift_u16_rows_up_1};

/// 16-row-parallel AVX2 8-connected wavefront on a pre-masked `[u16; 16]`
/// open-cell bitboard (`start_x < 16`, `start_y < 16`).
pub(crate) fn try_wavefront_16x16_x86(
    open_buf: &[u16; 16],
    start_x: usize,
    start_y: usize,
) -> Option<bool> {
    if cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 verified above; `start_x < 16` and `start_y < 16`.
        return Some(unsafe { wavefront_16x16_avx2(open_buf, start_x, start_y) });
    }
    None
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
unsafe fn wavefront_16x16_avx2(open_buf: &[u16; 16], start_x: usize, start_y: usize) -> bool {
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
