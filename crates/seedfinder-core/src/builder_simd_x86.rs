//! x86-64 AVX-512 dispatch and kernels for `builder`:
//! - Single-pass 16-wide AVX-512 (`vpcompressq`) `filter_and_distance_keys`
//!   with Half-Space Pre-Clipping and zero double-scan fallback;
//! - 5-lane branchless `random_angle_from_target`.

#![allow(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_lines
)]

use std::arch::x86_64::{
    __m512i, _mm512_add_epi32, _mm512_castsi512_si256, _mm512_cmplt_epi32_mask,
    _mm512_cvtepu32_epi64, _mm512_extracti64x4_epi64, _mm512_loadu_si512,
    _mm512_mask_cmpeq_epi32_mask, _mm512_mask_cmpge_epi32_mask, _mm512_mask_cmpgt_epi32_mask,
    _mm512_mask_cmple_epi32_mask, _mm512_mask_cmplt_epi32_mask, _mm512_maskz_compress_epi64,
    _mm512_max_epi32, _mm512_mullo_epi32, _mm512_or_si512, _mm512_set1_epi32, _mm512_setzero_si512,
    _mm512_slli_epi64, _mm512_storeu_si512, _mm512_sub_epi32,
};

pub(crate) use crate::builder_neighbours_x86::{
    random_angle_from_target_x86, try_find_neighbours_x86,
};
use crate::builder_soa::CollisionSoa;
use crate::geometry::{Point, Rect};
use crate::room::Direction;

const MAX_OTHER_CHUNKS_16: usize = 8;

#[inline]
pub(crate) const fn dir_code(dir: Direction) -> u8 {
    match dir {
        Direction::All => 0,
        Direction::Left => 1,
        Direction::Top => 2,
        Direction::Right => 3,
        Direction::Bottom => 4,
    }
}

#[inline]
pub(crate) const fn half_space_for_dir(space: Rect, start: Point, dir: u8) -> Rect {
    match dir {
        1 => Rect::new(space.left, space.top, start.x, space.bottom),
        2 => Rect::new(space.left, space.top, space.right, start.y),
        3 => Rect::new(start.x, space.top, space.right, space.bottom),
        _ => Rect::new(space.left, start.y, space.right, space.bottom),
    }
}

#[inline]
pub(crate) fn filter_and_distance_keys_x86(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    out: &mut [u64],
) -> Option<usize> {
    #[cfg(target_feature = "avx512f")]
    {
        unsafe { filter_avx512(soa, start, space, 0, out) }.map(|(kept, _)| kept)
    }
    #[cfg(not(target_feature = "avx512f"))]
    {
        if std::is_x86_feature_detected!("avx512f") {
            return unsafe { filter_avx512(soa, start, space, 0, out) }.map(|(kept, _)| kept);
        }
        if std::is_x86_feature_detected!("avx2") {
            return unsafe { crate::builder_simd_avx2::filter_avx2(soa, start, space, 0, out) }
                .map(|(kept, _)| kept);
        }
        crate::builder_simd::filter_and_distance_keys_scalar(soa, start, space, out)
    }
}

#[inline]
pub(crate) fn filter_and_distance_keys_half_space_x86(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    let code = dir_code(dir);
    #[cfg(target_feature = "avx512f")]
    {
        unsafe { filter_avx512(soa, start, space, code, out) }
    }
    #[cfg(not(target_feature = "avx512f"))]
    {
        if std::is_x86_feature_detected!("avx512f") {
            return unsafe { filter_avx512(soa, start, space, code, out) };
        }
        if std::is_x86_feature_detected!("avx2") {
            return unsafe { crate::builder_simd_avx2::filter_avx2(soa, start, space, code, out) };
        }
        crate::builder_simd::filter_and_distance_keys_scalar(soa, start, space, out)
            .map(|kept| (kept, space))
    }
}

#[inline]
#[target_feature(enable = "avx512f")]
#[allow(clippy::too_many_arguments)]
unsafe fn emit_distance_keys_16(
    l: __m512i,
    t: __m512i,
    r: __m512i,
    b: __m512i,
    klo_v: __m512i,
    v_sx: __m512i,
    v_sy: __m512i,
    v_zero: __m512i,
    out_ptr: *mut u64,
    kept: &mut usize,
    mask: u16,
) {
    let dx = _mm512_add_epi32(
        _mm512_max_epi32(_mm512_sub_epi32(l, v_sx), v_zero),
        _mm512_max_epi32(_mm512_sub_epi32(v_sx, r), v_zero),
    );
    let dy = _mm512_add_epi32(
        _mm512_max_epi32(_mm512_sub_epi32(t, v_sy), v_zero),
        _mm512_max_epi32(_mm512_sub_epi32(v_sy, b), v_zero),
    );
    let dist = _mm512_add_epi32(_mm512_mullo_epi32(dx, dx), _mm512_mullo_epi32(dy, dy));
    let d_lo = _mm512_cvtepu32_epi64(_mm512_castsi512_si256(dist));
    let k_lo = _mm512_cvtepu32_epi64(_mm512_castsi512_si256(klo_v));
    let keys_lo = _mm512_or_si512(_mm512_slli_epi64::<32>(d_lo), k_lo);
    let m_lo = mask as u8;
    unsafe {
        _mm512_storeu_si512(
            out_ptr.add(*kept).cast(),
            _mm512_maskz_compress_epi64(m_lo, keys_lo),
        );
    }
    *kept += m_lo.count_ones() as usize;
    let d_hi = _mm512_cvtepu32_epi64(_mm512_extracti64x4_epi64::<1>(dist));
    let k_hi = _mm512_cvtepu32_epi64(_mm512_extracti64x4_epi64::<1>(klo_v));
    let keys_hi = _mm512_or_si512(_mm512_slli_epi64::<32>(d_hi), k_hi);
    let m_hi = (mask >> 8) as u8;
    unsafe {
        _mm512_storeu_si512(
            out_ptr.add(*kept).cast(),
            _mm512_maskz_compress_epi64(m_hi, keys_hi),
        );
    }
    *kept += m_hi.count_ones() as usize;
}

/// 16-wide AVX-512 filter with branchless half-space pre-clipping and deferred
/// 16-byte `other_masks` fallback (zero wasted `vpcompressq` on the ~90% fast
/// path and zero full-`SoA` rescan on fallback).
#[target_feature(enable = "avx512f")]
pub(crate) unsafe fn filter_avx512(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    dir: u8,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    let padded = soa.left.len();
    debug_assert_eq!(padded & 15, 0);
    let chunks = padded >> 4;
    let use_half = dir != 0 && chunks <= MAX_OTHER_CHUNKS_16;
    let (l_ptr, t_ptr, r_ptr, b_ptr) = (
        soa.left.as_ptr(),
        soa.top.as_ptr(),
        soa.right.as_ptr(),
        soa.bottom.as_ptr(),
    );
    let (key_lo_ptr, out_ptr) = (soa.key_lo.as_ptr(), out.as_mut_ptr());
    let (v_sl, v_st, v_sr, v_sb) = (
        _mm512_set1_epi32(space.left),
        _mm512_set1_epi32(space.top),
        _mm512_set1_epi32(space.right),
        _mm512_set1_epi32(space.bottom),
    );
    let (v_sx, v_sy, v_zero) = (
        _mm512_set1_epi32(start.x),
        _mm512_set1_epi32(start.y),
        _mm512_setzero_si512(),
    );
    let eq_ptr = match dir {
        1 => l_ptr,
        2 => t_ptr,
        3 => r_ptr,
        _ => b_ptr,
    };
    let v_eq_coord = if (dir & 1) != 0 { v_sx } else { v_sy };
    let half_shift = u32::from(dir.saturating_sub(1)) * 16;
    let perp_shift = u32::from((dir & 1) == 0) * 16;

    let mut other_masks = [0_u16; MAX_OTHER_CHUNKS_16];
    let (mut any_other, mut kept, mut touch_count, mut exact_count) =
        (0_u16, 0_usize, 0_u32, 0_u32);

    for chunk in 0..chunks {
        let i = chunk << 4;
        let (l, t, r, b) = unsafe {
            (
                _mm512_loadu_si512(l_ptr.add(i).cast()),
                _mm512_loadu_si512(t_ptr.add(i).cast()),
                _mm512_loadu_si512(r_ptr.add(i).cast()),
                _mm512_loadu_si512(b_ptr.add(i).cast()),
            )
        };
        let k0 = _mm512_cmplt_epi32_mask(l, v_sr);
        let k1 = _mm512_mask_cmpgt_epi32_mask(k0, r, v_sl);
        let k2 = _mm512_mask_cmplt_epi32_mask(k1, t, v_sb);
        let k_full = _mm512_mask_cmpgt_epi32_mask(k2, b, v_st);
        if k_full == 0 {
            continue;
        }
        let k_lt_sx = _mm512_mask_cmplt_epi32_mask(k_full, l, v_sx);
        let k_gt_sx = _mm512_mask_cmpgt_epi32_mask(k_full, r, v_sx);
        let k_lt_sy = _mm512_mask_cmplt_epi32_mask(k_full, t, v_sy);
        let k_gt_sy = _mm512_mask_cmpgt_epi32_mask(k_full, b, v_sy);
        if (k_lt_sx & k_gt_sx & k_lt_sy & k_gt_sy) != 0 {
            return None;
        }

        let k_emit = if use_half {
            let kt0 = _mm512_mask_cmple_epi32_mask(k_full, l, v_sx);
            let kt1 = _mm512_mask_cmpge_epi32_mask(kt0, r, v_sx);
            let kt2 = _mm512_mask_cmple_epi32_mask(kt1, t, v_sy);
            let k_touch = _mm512_mask_cmpge_epi32_mask(kt2, b, v_sy);
            touch_count += k_touch.count_ones();
            let packed_half = u64::from(k_lt_sx)
                | (u64::from(k_lt_sy) << 16)
                | (u64::from(k_gt_sx) << 32)
                | (u64::from(k_gt_sy) << 48);
            let k_half = ((packed_half >> half_shift) & 0xFFFF) as u16;
            let packed_perp = u32::from(k_lt_sy & k_gt_sy) | (u32::from(k_lt_sx & k_gt_sx) << 16);
            let perp = ((packed_perp >> perp_shift) & 0xFFFF) as u16;
            let eq_v = unsafe { _mm512_loadu_si512(eq_ptr.add(i).cast()) };
            exact_count += _mm512_mask_cmpeq_epi32_mask(perp, eq_v, v_eq_coord).count_ones();
            let k_other = k_full & !k_half;
            // SAFETY: `use_half` requires `chunks <= MAX_OTHER_CHUNKS_16`.
            unsafe { *other_masks.get_unchecked_mut(chunk) = k_other };
            any_other |= k_other;
            if k_half == 0 {
                continue;
            }
            k_half
        } else {
            k_full
        };

        let klo_v = unsafe { _mm512_loadu_si512(key_lo_ptr.add(i).cast()) };
        unsafe {
            emit_distance_keys_16(
                l, t, r, b, klo_v, v_sx, v_sy, v_zero, out_ptr, &mut kept, k_emit,
            );
        }
    }

    if !use_half {
        Some((kept, space))
    } else if touch_count == 1 && exact_count == 1 {
        Some((kept, half_space_for_dir(space, start, dir)))
    } else {
        if any_other != 0 {
            for (chunk, &m) in other_masks.iter().enumerate().take(chunks) {
                if m == 0 {
                    continue;
                }
                let i = chunk << 4;
                unsafe {
                    emit_distance_keys_16(
                        _mm512_loadu_si512(l_ptr.add(i).cast()),
                        _mm512_loadu_si512(t_ptr.add(i).cast()),
                        _mm512_loadu_si512(r_ptr.add(i).cast()),
                        _mm512_loadu_si512(b_ptr.add(i).cast()),
                        _mm512_loadu_si512(key_lo_ptr.add(i).cast()),
                        v_sx,
                        v_sy,
                        v_zero,
                        out_ptr,
                        &mut kept,
                        m,
                    );
                }
            }
        }
        Some((kept, space))
    }
}

#[cfg(test)]
#[path = "builder_simd_x86_tests.rs"]
mod tests;
