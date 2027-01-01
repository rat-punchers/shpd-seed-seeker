//! Scan 16 or 32 regular-floor room bounds at a time. Saturating coordinates
//! into bytes preserves comparisons against any interior point of this range.
//! Distances and tie ordering still use the original rectangles.

#![allow(unsafe_code, clippy::cast_possible_truncation)]

use crate::geometry::{Point, Rect};
use crate::room::Direction;

use super::CollisionSoa;

const CAP: usize = 48;

pub(crate) struct PackedBounds {
    pub(crate) retry: super::retry::Spaces,
    left: [i8; CAP],
    top: [i8; CAP],
    right: [i8; CAP],
    bottom: [i8; CAP],
}

impl PackedBounds {
    pub(super) const fn new() -> Self {
        Self {
            retry: super::retry::Spaces::new(),
            left: [i8::MAX; CAP],
            top: [0; CAP],
            right: [0; CAP],
            bottom: [0; CAP],
        }
    }

    #[inline]
    pub(super) fn clear(&mut self) {
        // One impossible edge per lane suffices to suppress hits and touches.
        self.retry.invalidate();
        self.left.fill(i8::MAX);
    }

    #[inline]
    pub(super) fn set(&mut self, i: usize, rect: Rect) {
        if i < CAP {
            self.retry.invalidate();
            let byte = |v: i32| v.clamp(-128, 127) as i8;
            self.left[i] = byte(rect.left);
            self.top[i] = byte(rect.top);
            self.right[i] = byte(rect.right);
            self.bottom[i] = byte(rect.bottom);
        }
    }

    #[inline]
    pub(super) fn remove(&mut self, i: usize) {
        if i < CAP {
            self.retry.invalidate();
            self.left[i] = i8::MAX;
        }
    }
}

impl Default for PackedBounds {
    fn default() -> Self {
        Self::new()
    }
}

// A wall touching the start from behind clips space to the requested half.
// Two opposite walls collapse it altogether. A corner needs normal clipping
// because it can consume a tie-breaking RNG draw before either wall.
const BACK: u8 = 1;
const FRONT: u8 = 2;
const CORNER: u8 = 4;
const INSIDE: u8 = 8;

#[derive(Default)]
struct Scan {
    full: u64,
    half: u64,
    contacts: u8,
}

#[cfg(target_arch = "aarch64")]
#[inline]
fn scan(soa: &CollisionSoa, start: Point, radius: i8, dir: Direction) -> Scan {
    use std::arch::aarch64::{
        vandq_u8, vbslq_s8, vbslq_u8, vceqzq_s8, vcltq_s8, vcltzq_s8, vdupq_n_s8, vdupq_n_u8,
        vgetq_lane_u32, vgetq_lane_u64, vld1q_s8, vld1q_u8, vmaxq_s8, vorrq_u8, vpaddq_u8,
        vqsubq_s8, vreinterpretq_u32_u8, vreinterpretq_u64_u8,
    };
    let bounds = &soa.packed;
    let mut result = Scan::default();
    // SAFETY: NEON is baseline on aarch64. CAP is a multiple of 16, so even
    // the last partial block has 16 readable lanes in every bounds array.
    assert!(soa.len() <= CAP);
    unsafe {
        let weights = vld1q_u8([1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128].as_ptr());
        let sx = vdupq_n_s8(start.x as i8);
        let sy = vdupq_n_s8(start.y as i8);
        let mut flags = vdupq_n_u8(0);
        let horizontal = vdupq_n_u8(if matches!(dir, Direction::Left | Direction::Right) {
            255
        } else {
            0
        });
        let low = vdupq_n_u8(if matches!(dir, Direction::Left | Direction::Top) {
            255
        } else {
            0
        });
        for i in (0..soa.len()).step_by(16) {
            let left = vqsubq_s8(vld1q_s8(bounds.left.as_ptr().add(i)), sx);
            let right = vqsubq_s8(sx, vld1q_s8(bounds.right.as_ptr().add(i)));
            let top = vqsubq_s8(vld1q_s8(bounds.top.as_ptr().add(i)), sy);
            let bottom = vqsubq_s8(sy, vld1q_s8(bounds.bottom.as_ptr().add(i)));
            let dx = vmaxq_s8(left, right);
            let dy = vmaxq_s8(top, bottom);
            let distance = vmaxq_s8(dx, dy);
            let hit = vcltq_s8(distance, vdupq_n_s8(radius));
            let perp = vbslq_s8(horizontal, dy, dx);
            let along = vbslq_s8(
                horizontal,
                vbslq_s8(low, left, right),
                vbslq_s8(low, top, bottom),
            );
            let ahead = vcltzq_s8(along);
            let touch = vceqzq_s8(distance);
            let face = vbslq_u8(ahead, vdupq_n_u8(FRONT), vdupq_n_u8(BACK));
            let corner = vandq_u8(vceqzq_s8(perp), vdupq_n_u8(CORNER));
            let inside = vandq_u8(vcltzq_s8(distance), vdupq_n_u8(INSIDE));
            flags = vorrq_u8(
                flags,
                vorrq_u8(inside, vandq_u8(touch, vorrq_u8(face, corner))),
            );
            // Reduce both 16-bit masks together, moving one word to the CPU.
            let full = vandq_u8(weights, hit);
            let pairs = vpaddq_u8(full, vandq_u8(full, ahead));
            let quads = vpaddq_u8(pairs, pairs);
            let masks = vgetq_lane_u32::<0>(vreinterpretq_u32_u8(vpaddq_u8(quads, quads)));
            result.full |= u64::from(masks & 0xffff) << i;
            result.half |= u64::from(masks >> 16) << i;
        }
        let pairs = vreinterpretq_u64_u8(flags);
        let both = vgetq_lane_u64::<0>(pairs) | vgetq_lane_u64::<1>(pairs);
        let words = both | (both >> 32);
        let shorts = words | (words >> 16);
        result.contacts = (shorts | (shorts >> 8)) as u8;
    }
    result
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[path = "builder_compact_x86.rs"]
mod x86;
#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
use x86::scan;

#[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
#[inline]
#[allow(clippy::cast_sign_loss)]
fn scan(soa: &CollisionSoa, start: Point, radius: i8, dir: Direction) -> Scan {
    use std::arch::x86_64::{
        _mm_and_si128, _mm_cmpgt_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
        _mm_set1_epi8, _mm_setzero_si128, _mm_subs_epi8,
    };
    let bounds = &soa.packed;
    let mut result = Scan::default();
    // SAFETY: SSE2 is baseline on x86-64. CAP is a multiple of 16, so even
    // the last partial block has 16 readable lanes in every bounds array.
    assert!(soa.len() <= CAP);
    unsafe {
        let sx = _mm_set1_epi8(start.x as i8);
        let sy = _mm_set1_epi8(start.y as i8);
        let limit = _mm_set1_epi8(radius);
        let zero = _mm_setzero_si128();
        let mut contacts = 0;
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
            // Movemask only needs the sign of each signed difference.
            let inside_x = _mm_and_si128(left, right);
            let inside_y = _mm_and_si128(top, bottom);
            let (along, perp) = match dir {
                Direction::Left => (left, inside_y),
                Direction::Right => (right, inside_y),
                Direction::Top => (top, inside_x),
                _ => (bottom, inside_x),
            };
            let forward = _mm_movemask_epi8(along);
            let full = _mm_movemask_epi8(hit);
            let touch = 0xFFFF ^ _mm_movemask_epi8(outside);
            result.full |= (full as u64) << i;
            result.half |= ((full & forward) as u64) << i;
            contacts |= u8::from(touch & !forward != 0) * BACK;
            contacts |= u8::from(touch & forward != 0) * FRONT;
            contacts |= u8::from(touch & !_mm_movemask_epi8(perp) != 0) * CORNER;
            contacts |=
                u8::from(_mm_movemask_epi8(_mm_and_si128(inside_x, inside_y)) != 0) * INSIDE;
        }
        result.contacts = contacts;
    }
    result
}

#[inline]
pub(crate) fn can_scan(soa: &CollisionSoa, start: Point, radius: i32) -> bool {
    // Saturating a coordinate to +/-127 cannot change hit, half, or contact
    // when the search box lies inside those limits. Saturating subtraction
    // preserves comparisons with zero and strict comparisons with radius.
    soa.len() <= CAP
        && (1..=127).contains(&radius)
        && start.x.unsigned_abs().max(start.y.unsigned_abs()) <= (127 - radius).cast_unsigned()
}

#[inline]
pub(crate) fn filter(
    soa: &CollisionSoa,
    start: Point,
    radius: i32,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    debug_assert!(can_scan(soa, start, radius));
    let result = scan(soa, start, radius as i8, dir);
    if result.contacts & INSIDE != 0 {
        return None;
    }
    let (mut mask, effective) = match result.contacts {
        BACK => (
            result.half,
            crate::builder_simd::half_space_for_dir(space, start, dir as u8),
        ),
        both if both == BACK | FRONT => {
            let sliver = if matches!(dir, Direction::Left | Direction::Right) {
                Rect::new(start.x, space.top, start.x, space.bottom)
            } else {
                Rect::new(space.left, start.y, space.right, start.y)
            };
            return Some((0, sliver));
        }
        _ => (result.full, space),
    };
    let mut kept = 0;
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let b = soa.rects[i];
        // All live SoA rectangles have positive spans.
        let dx = start.x.max(b.left).min(b.right) - start.x;
        let dy = start.y.max(b.top).min(b.bottom) - start.y;
        out[kept] =
            (u64::from((dx * dx + dy * dy).cast_unsigned()) << 32) | u64::from(soa.key_lo[i]);
        kept += 1;
    }
    Some((kept, effective))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder_simd::{FILTER_OUT_SLACK, filter_and_distance_keys_scalar};

    #[test]
    fn saturation_and_swapping_across_the_capacity_boundary_preserve_keys() {
        let mut soa = CollisionSoa::new();
        let start = Point::new(111, -111);
        let space = Rect::new(95, -127, 127, -95);
        let filler = Rect::new(127, -250, 300, -90);
        soa.fill_from_iter(std::iter::repeat_n(filler, CAP + 1));
        soa.set(15, Rect::new(-250, -300, 101, -102));
        soa.set(31, Rect::new(113, -125, 300, -88));
        soa.set(47, Rect::new(107, -102, 120, 200));
        soa.set(48, Rect::new(105, -180, 114, -122));
        assert!(!can_scan(&soa, start, 16));
        soa.set(0, Rect::default());
        assert!(can_scan(&soa, start, 16));
        assert!(!can_scan(&soa, start, 17));
        for len in [CAP + 1, 48, 33, 32, 18, 17, 16, 2] {
            soa.truncate(len);
            let mut expected = [0; CAP + FILTER_OUT_SLACK];
            let mut actual = [0; CAP + FILTER_OUT_SLACK];
            let count = filter_and_distance_keys_scalar(&soa, start, space, &mut expected).unwrap();
            let result = filter(&soa, start, 16, space, Direction::Left, &mut actual);
            assert_eq!(result, Some((count, space)));
            assert_eq!(&actual[..count], &expected[..count]);
        }
    }
}
