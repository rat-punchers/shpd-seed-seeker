//! Single-pass 8-wide AVX2 (`vpermd`) `filter_and_distance_keys` kernel for
//! `builder` with Half-Space Pre-Clipping and zero double-scan fallback.

#![allow(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_lines
)]

#[cfg(any(test, not(target_feature = "avx512f")))]
use crate::builder_simd_x86::half_space_for_dir;
#[cfg(any(test, not(target_feature = "avx512f")))]
use crate::builder_soa::CollisionSoa;
#[cfg(any(test, not(target_feature = "avx512f")))]
use crate::geometry::{Point, Rect};
#[cfg(any(test, not(target_feature = "avx512f")))]
use std::arch::x86_64::{
    __m256i, _mm_unpackhi_epi32, _mm_unpacklo_epi32, _mm256_add_epi32, _mm256_and_si256,
    _mm256_castsi256_ps, _mm256_castsi256_si128, _mm256_cmpeq_epi32, _mm256_cmpgt_epi32,
    _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_max_epi32, _mm256_movemask_ps,
    _mm256_mullo_epi32, _mm256_or_si256, _mm256_permutevar8x32_epi32, _mm256_set_m128i,
    _mm256_set1_epi32, _mm256_setzero_si256, _mm256_storeu_si256, _mm256_sub_epi32,
};

#[cfg(any(test, not(target_feature = "avx512f")))]
const MAX_OTHER_CHUNKS_8: usize = 16;

#[cfg(any(test, not(target_feature = "avx512f")))]
const fn make_compress4_perm32() -> [[i32; 8]; 16] {
    let mut table = [[0_i32; 8]; 16];
    let mut mask = 0_usize;
    while mask < 16 {
        let mut out = 0_usize;
        let mut lane = 0_i32;
        while lane < 4 {
            if (mask & (1 << (lane as usize))) != 0 {
                table[mask][out * 2] = lane * 2;
                table[mask][out * 2 + 1] = lane * 2 + 1;
                out += 1;
            }
            lane += 1;
        }
        mask += 1;
    }
    table
}

#[cfg(any(test, not(target_feature = "avx512f")))]
static COMPRESS4_PERM32: [[i32; 8]; 16] = make_compress4_perm32();

#[cfg(any(test, not(target_feature = "avx512f")))]
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn store_compressed_8(
    dst: *mut u64,
    kept: &mut usize,
    keys0: __m256i,
    keys1: __m256i,
    mask: u32,
) {
    let m0 = (mask & 0xF) as usize;
    let p0 = unsafe { _mm256_loadu_si256(COMPRESS4_PERM32[m0].as_ptr().cast()) };
    unsafe {
        _mm256_storeu_si256(
            dst.add(*kept).cast(),
            _mm256_permutevar8x32_epi32(keys0, p0),
        );
    }
    *kept += m0.count_ones() as usize;

    let m1 = ((mask >> 4) & 0xF) as usize;
    let p1 = unsafe { _mm256_loadu_si256(COMPRESS4_PERM32[m1].as_ptr().cast()) };
    unsafe {
        _mm256_storeu_si256(
            dst.add(*kept).cast(),
            _mm256_permutevar8x32_epi32(keys1, p1),
        );
    }
    *kept += m1.count_ones() as usize;
}

#[cfg(any(test, not(target_feature = "avx512f")))]
#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
unsafe fn emit_distance_keys_8(
    l: __m256i,
    t: __m256i,
    r: __m256i,
    b: __m256i,
    klo_v: __m256i,
    v_sx: __m256i,
    v_sy: __m256i,
    v_zero: __m256i,
    out_ptr: *mut u64,
    kept: &mut usize,
    mask: u32,
) {
    let dx = _mm256_add_epi32(
        _mm256_max_epi32(_mm256_sub_epi32(l, v_sx), v_zero),
        _mm256_max_epi32(_mm256_sub_epi32(v_sx, r), v_zero),
    );
    let dy = _mm256_add_epi32(
        _mm256_max_epi32(_mm256_sub_epi32(t, v_sy), v_zero),
        _mm256_max_epi32(_mm256_sub_epi32(v_sy, b), v_zero),
    );
    let dist = _mm256_add_epi32(_mm256_mullo_epi32(dx, dx), _mm256_mullo_epi32(dy, dy));
    let d0 = _mm256_castsi256_si128(dist);
    let k0 = _mm256_castsi256_si128(klo_v);
    let keys0 = _mm256_set_m128i(_mm_unpackhi_epi32(k0, d0), _mm_unpacklo_epi32(k0, d0));
    let d1 = _mm256_extracti128_si256::<1>(dist);
    let k1 = _mm256_extracti128_si256::<1>(klo_v);
    let keys1 = _mm256_set_m128i(_mm_unpackhi_epi32(k1, d1), _mm_unpacklo_epi32(k1, d1));
    unsafe { store_compressed_8(out_ptr, kept, keys0, keys1, mask) };
}

#[cfg(any(test, not(target_feature = "avx512f")))]
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn filter_avx2(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    dir: u8,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    let padded = soa.left.len();
    debug_assert_eq!(padded & 7, 0);
    let chunks = padded >> 3;
    let use_half = dir != 0 && chunks <= MAX_OTHER_CHUNKS_8;
    let (l_ptr, t_ptr, r_ptr, b_ptr) = (
        soa.left.as_ptr(),
        soa.top.as_ptr(),
        soa.right.as_ptr(),
        soa.bottom.as_ptr(),
    );
    let (key_lo_ptr, out_ptr) = (soa.key_lo.as_ptr(), out.as_mut_ptr());
    let (v_sl, v_st, v_sr, v_sb) = (
        _mm256_set1_epi32(space.left),
        _mm256_set1_epi32(space.top),
        _mm256_set1_epi32(space.right),
        _mm256_set1_epi32(space.bottom),
    );
    let (v_sx, v_sy, v_zero) = (
        _mm256_set1_epi32(start.x),
        _mm256_set1_epi32(start.y),
        _mm256_setzero_si256(),
    );
    let eq_ptr = match dir {
        1 => l_ptr,
        2 => t_ptr,
        3 => r_ptr,
        _ => b_ptr,
    };
    let v_eq_coord = if (dir & 1) != 0 { v_sx } else { v_sy };
    let half_shift = u32::from(dir.saturating_sub(1)) * 8;
    let perp_shift = u32::from((dir & 1) == 0) * 8;

    let mut other_masks = [0_u8; MAX_OTHER_CHUNKS_8];
    let (mut any_other, mut kept, mut touch_count, mut exact_count) = (0_u8, 0_usize, 0_u32, 0_u32);

    for chunk in 0..chunks {
        let i = chunk << 3;
        let (l, t, r, b) = unsafe {
            (
                _mm256_loadu_si256(l_ptr.add(i).cast()),
                _mm256_loadu_si256(t_ptr.add(i).cast()),
                _mm256_loadu_si256(r_ptr.add(i).cast()),
                _mm256_loadu_si256(b_ptr.add(i).cast()),
            )
        };
        let hit = _mm256_and_si256(
            _mm256_and_si256(_mm256_cmpgt_epi32(v_sr, l), _mm256_cmpgt_epi32(r, v_sl)),
            _mm256_and_si256(_mm256_cmpgt_epi32(v_sb, t), _mm256_cmpgt_epi32(b, v_st)),
        );
        let m_full = _mm256_movemask_ps(_mm256_castsi256_ps(hit)) as u32;
        if m_full == 0 {
            continue;
        }
        let lt_sx = _mm256_cmpgt_epi32(v_sx, l);
        let gt_sx = _mm256_cmpgt_epi32(r, v_sx);
        let lt_sy = _mm256_cmpgt_epi32(v_sy, t);
        let gt_sy = _mm256_cmpgt_epi32(b, v_sy);
        let m_lt_sx = m_full & (_mm256_movemask_ps(_mm256_castsi256_ps(lt_sx)) as u32);
        let m_gt_sx = m_full & (_mm256_movemask_ps(_mm256_castsi256_ps(gt_sx)) as u32);
        let m_lt_sy = m_full & (_mm256_movemask_ps(_mm256_castsi256_ps(lt_sy)) as u32);
        let m_gt_sy = m_full & (_mm256_movemask_ps(_mm256_castsi256_ps(gt_sy)) as u32);
        if (m_lt_sx & m_gt_sx & m_lt_sy & m_gt_sy) != 0 {
            return None;
        }

        let m_emit = if use_half {
            let le_sx = _mm256_or_si256(lt_sx, _mm256_cmpeq_epi32(l, v_sx));
            let ge_sx = _mm256_or_si256(gt_sx, _mm256_cmpeq_epi32(r, v_sx));
            let le_sy = _mm256_or_si256(lt_sy, _mm256_cmpeq_epi32(t, v_sy));
            let ge_sy = _mm256_or_si256(gt_sy, _mm256_cmpeq_epi32(b, v_sy));
            let touch = _mm256_and_si256(
                hit,
                _mm256_and_si256(
                    _mm256_and_si256(le_sx, ge_sx),
                    _mm256_and_si256(le_sy, ge_sy),
                ),
            );
            touch_count += (_mm256_movemask_ps(_mm256_castsi256_ps(touch)) as u32).count_ones();
            let packed_half = m_lt_sx | (m_lt_sy << 8) | (m_gt_sx << 16) | (m_gt_sy << 24);
            let m_half = (packed_half >> half_shift) & 0xFF;
            let packed_perp = (m_lt_sy & m_gt_sy) | ((m_lt_sx & m_gt_sx) << 8);
            let perp = (packed_perp >> perp_shift) & 0xFF;
            let eq_v = unsafe { _mm256_loadu_si256(eq_ptr.add(i).cast()) };
            let m_eq = _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpeq_epi32(eq_v, v_eq_coord)))
                as u32;
            exact_count += (perp & m_eq).count_ones();
            let m_other = (m_full & !m_half) as u8;
            // SAFETY: `use_half` requires `chunks <= MAX_OTHER_CHUNKS_8`.
            unsafe { *other_masks.get_unchecked_mut(chunk) = m_other };
            any_other |= m_other;
            if m_half == 0 {
                continue;
            }
            m_half
        } else {
            m_full
        };

        let klo_v = unsafe { _mm256_loadu_si256(key_lo_ptr.add(i).cast()) };
        unsafe {
            emit_distance_keys_8(
                l, t, r, b, klo_v, v_sx, v_sy, v_zero, out_ptr, &mut kept, m_emit,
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
                let i = chunk << 3;
                unsafe {
                    emit_distance_keys_8(
                        _mm256_loadu_si256(l_ptr.add(i).cast()),
                        _mm256_loadu_si256(t_ptr.add(i).cast()),
                        _mm256_loadu_si256(r_ptr.add(i).cast()),
                        _mm256_loadu_si256(b_ptr.add(i).cast()),
                        _mm256_loadu_si256(key_lo_ptr.add(i).cast()),
                        v_sx,
                        v_sy,
                        v_zero,
                        out_ptr,
                        &mut kept,
                        u32::from(m),
                    );
                }
            }
        }
        Some((kept, space))
    }
}
