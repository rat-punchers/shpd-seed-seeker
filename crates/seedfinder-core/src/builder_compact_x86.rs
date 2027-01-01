//! Runtime-dispatched AVX2+BMI1+BMI2 and SSE2 scan+filter for packed room bounds.

#![allow(clippy::cast_sign_loss, clippy::similar_names)]

use std::arch::x86_64::{
    __m256i, _mm256_cmpeq_epi8, _mm256_cmpgt_epi8, _mm256_loadu_si256, _mm256_max_epi8,
    _mm256_movemask_epi8, _mm256_set1_epi8, _mm256_setzero_si256, _mm256_storeu_si256,
    _mm256_subs_epi8,
};

use super::{BACK, CAP, CORNER, CollisionSoa, Direction, FRONT, PackedBounds, Point, Rect};

#[inline]
pub(super) fn filter(
    soa: &CollisionSoa,
    start: Point,
    radius: i8,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    #[cfg(all(
        target_feature = "avx2",
        target_feature = "bmi1",
        target_feature = "bmi2"
    ))]
    // SAFETY: AVX2, BMI1, and BMI2 are statically enabled.
    return unsafe { filter_avx2_bmi(soa, start, radius, space, dir, out) };

    #[cfg(not(all(
        target_feature = "avx2",
        target_feature = "bmi1",
        target_feature = "bmi2"
    )))]
    {
        if std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("bmi1")
            && std::is_x86_feature_detected!("bmi2")
        {
            // SAFETY: AVX2, BMI1, and BMI2 were verified at runtime.
            return unsafe { filter_avx2_bmi(soa, start, radius, space, dir, out) };
        }
        #[cfg(target_feature = "avx2")]
        // SAFETY: AVX2 is statically enabled.
        return unsafe { filter_avx2(soa, start, radius, space, dir, out) };

        #[cfg(not(target_feature = "avx2"))]
        {
            if std::is_x86_feature_detected!("avx2") {
                // SAFETY: AVX2 was verified at runtime.
                return unsafe { filter_avx2(soa, start, radius, space, dir, out) };
            }
            filter_sse2(soa, start, radius, space, dir, out)
        }
    }
}

#[inline]
fn resolve_contacts(
    contacts: u8,
    full: u64,
    half: u64,
    space: Rect,
    start: Point,
    dir: Direction,
) -> (u64, Rect) {
    match contacts {
        BACK => (
            half,
            crate::builder_simd::half_space_for_dir(space, start, dir as u8),
        ),
        both if both == BACK | FRONT => (
            0,
            if matches!(dir, Direction::Left | Direction::Right) {
                Rect::new(start.x, space.top, start.x, space.bottom)
            } else {
                Rect::new(space.left, start.y, space.right, start.y)
            },
        ),
        _ => (full, space),
    }
}

struct Block32(__m256i, __m256i, u32, u32, u8);

#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
unsafe fn scan_block_32(
    bounds: &PackedBounds,
    offset: usize,
    sx: __m256i,
    sy: __m256i,
    limit: __m256i,
    zero: __m256i,
    dir: Direction,
) -> Option<Block32> {
    // SAFETY: callers pass offset 0 or 16 with CAP == 48 (32 readable bytes).
    let load = |array: &[i8; CAP]| unsafe { _mm256_loadu_si256(array.as_ptr().add(offset).cast()) };
    let left = _mm256_subs_epi8(load(&bounds.left), sx);
    let right = _mm256_subs_epi8(sx, load(&bounds.right));
    let top = _mm256_subs_epi8(load(&bounds.top), sy);
    let bottom = _mm256_subs_epi8(sy, load(&bounds.bottom));
    let dx = _mm256_max_epi8(left, right);
    let dy = _mm256_max_epi8(top, bottom);
    let dist = _mm256_max_epi8(dx, dy);
    if _mm256_movemask_epi8(dist) != 0 {
        return None;
    }
    let (along, perp) = match dir {
        Direction::Left => (left, dy),
        Direction::Right => (right, dy),
        Direction::Top => (top, dx),
        _ => (bottom, dx),
    };
    let forward = _mm256_movemask_epi8(along);
    let full = _mm256_movemask_epi8(_mm256_cmpgt_epi8(limit, dist));
    let touch = _mm256_movemask_epi8(_mm256_cmpeq_epi8(dist, zero));
    let contacts = (u8::from(touch & !forward != 0) * BACK)
        | (u8::from(touch & forward != 0) * FRONT)
        | (u8::from(touch & !_mm256_movemask_epi8(perp) != 0) * CORNER);
    Some(Block32(
        dx,
        dy,
        full.cast_unsigned(),
        (full & forward).cast_unsigned(),
        contacts,
    ))
}

#[target_feature(enable = "avx2,bmi1,bmi2")]
unsafe fn filter_avx2_bmi(
    soa: &CollisionSoa,
    start: Point,
    radius: i8,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    // SAFETY: AVX2 is enabled by this function's target_feature.
    unsafe { filter_avx2_body(soa, start, radius, space, dir, out) }
}

#[cfg(not(all(
    target_feature = "avx2",
    target_feature = "bmi1",
    target_feature = "bmi2"
)))]
#[target_feature(enable = "avx2")]
unsafe fn filter_avx2(
    soa: &CollisionSoa,
    start: Point,
    radius: i8,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    // SAFETY: AVX2 is enabled by this function's target_feature.
    unsafe { filter_avx2_body(soa, start, radius, space, dir, out) }
}

/// Fused AVX2 scan + direct `i8` distances: under `can_scan`, `max(0, left, right)`
/// and `max(0, top, bottom)` are exact unsigned distances in `0..radius`.
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn filter_avx2_body(
    soa: &CollisionSoa,
    start: Point,
    radius: i8,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    const { assert!(CAP == 48) }
    let len = soa.len();
    if len == 0 {
        return Some((0, space));
    }
    assert!(len <= CAP && soa.key_lo.len() >= len && out.len() >= len);
    let (sx, sy) = (
        _mm256_set1_epi8(start.x as i8),
        _mm256_set1_epi8(start.y as i8),
    );
    let (limit, zero) = (_mm256_set1_epi8(radius), _mm256_setzero_si256());
    let b0 = unsafe { scan_block_32(&soa.packed, 0, sx, sy, limit, zero, dir) }?;
    let (mut full, mut half, mut contacts) = (u64::from(b0.2), u64::from(b0.3), b0.4);
    let b1 = if len > 32 {
        let b1 = unsafe { scan_block_32(&soa.packed, 16, sx, sy, limit, zero, dir) }?;
        full |= u64::from(b1.2) << 16;
        half |= u64::from(b1.3) << 16;
        contacts |= b1.4;
        Some((b1.0, b1.1))
    } else {
        None
    };

    let valid = (!0_u64) >> (64 - len);
    let (mut mask, effective) =
        resolve_contacts(contacts, full & valid, half & valid, space, start, dir);
    if mask == 0 {
        return Some((0, effective));
    }
    let (mut dist_x, mut dist_y) = ([0_u8; CAP], [0_u8; CAP]);
    unsafe {
        let (xp, yp) = (dist_x.as_mut_ptr(), dist_y.as_mut_ptr());
        _mm256_storeu_si256(xp.cast(), _mm256_max_epi8(b0.0, zero));
        _mm256_storeu_si256(yp.cast(), _mm256_max_epi8(b0.1, zero));
        if let Some((dx1, dy1)) = b1 {
            _mm256_storeu_si256(xp.add(16).cast(), _mm256_max_epi8(dx1, zero));
            _mm256_storeu_si256(yp.add(16).cast(), _mm256_max_epi8(dy1, zero));
        }
    }
    let (key_lo, out_ptr) = (soa.key_lo.as_ptr(), out.as_mut_ptr());
    let mut kept = 0_usize;
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        // SAFETY: `i < len <= CAP` and `kept < len <= out.len()`.
        unsafe {
            let dx = u32::from(*dist_x.get_unchecked(i));
            let dy = u32::from(*dist_y.get_unchecked(i));
            *out_ptr.add(kept) = (u64::from(dx * dx + dy * dy) << 32) | u64::from(*key_lo.add(i));
        }
        kept += 1;
    }
    Some((kept, effective))
}

#[cfg(any(test, not(target_feature = "avx2")))]
pub(super) fn filter_sse2(
    soa: &CollisionSoa,
    start: Point,
    radius: i8,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    use std::arch::x86_64::{
        _mm_and_si128, _mm_cmpgt_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
        _mm_set1_epi8, _mm_setzero_si128, _mm_subs_epi8,
    };
    let bounds = &soa.packed;
    let (mut full_mask, mut half_mask, mut contacts) = (0_u64, 0_u64, 0_u8);
    assert!(soa.len() <= CAP);
    unsafe {
        let (sx, sy) = (_mm_set1_epi8(start.x as i8), _mm_set1_epi8(start.y as i8));
        let (limit, zero) = (_mm_set1_epi8(radius), _mm_setzero_si128());
        for i in (0..soa.len()).step_by(16) {
            let left = _mm_subs_epi8(_mm_loadu_si128(bounds.left.as_ptr().add(i).cast()), sx);
            let right = _mm_subs_epi8(sx, _mm_loadu_si128(bounds.right.as_ptr().add(i).cast()));
            let top = _mm_subs_epi8(_mm_loadu_si128(bounds.top.as_ptr().add(i).cast()), sy);
            let bottom = _mm_subs_epi8(sy, _mm_loadu_si128(bounds.bottom.as_ptr().add(i).cast()));
            let hit = _mm_and_si128(
                _mm_and_si128(_mm_cmpgt_epi8(limit, left), _mm_cmpgt_epi8(limit, right)),
                _mm_and_si128(_mm_cmpgt_epi8(limit, top), _mm_cmpgt_epi8(limit, bottom)),
            );
            let outside = _mm_or_si128(
                _mm_or_si128(_mm_cmpgt_epi8(left, zero), _mm_cmpgt_epi8(right, zero)),
                _mm_or_si128(_mm_cmpgt_epi8(top, zero), _mm_cmpgt_epi8(bottom, zero)),
            );
            let (inside_x, inside_y) = (_mm_and_si128(left, right), _mm_and_si128(top, bottom));
            let (along, perp) = match dir {
                Direction::Left => (left, inside_y),
                Direction::Right => (right, inside_y),
                Direction::Top => (top, inside_x),
                _ => (bottom, inside_x),
            };
            let forward = _mm_movemask_epi8(along);
            let full = _mm_movemask_epi8(hit);
            let touch = 0xFFFF ^ _mm_movemask_epi8(outside);
            full_mask |= (full as u64) << i;
            half_mask |= ((full & forward) as u64) << i;
            contacts |= (u8::from(touch & !forward != 0) * BACK)
                | (u8::from(touch & forward != 0) * FRONT)
                | (u8::from(touch & !_mm_movemask_epi8(perp) != 0) * CORNER)
                | (u8::from(_mm_movemask_epi8(_mm_and_si128(inside_x, inside_y)) != 0)
                    * super::INSIDE);
        }
    }
    if contacts & super::INSIDE != 0 {
        return None;
    }
    let (mut mask, effective) = resolve_contacts(contacts, full_mask, half_mask, space, start, dir);
    let mut kept = 0;
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let b = soa.rects[i];
        let dx = start.x.max(b.left).min(b.right) - start.x;
        let dy = start.y.max(b.top).min(b.bottom) - start.y;
        out[kept] =
            (u64::from((dx * dx + dy * dy).cast_unsigned()) << 32) | u64::from(soa.key_lo[i]);
        kept += 1;
    }
    Some((kept, effective))
}
