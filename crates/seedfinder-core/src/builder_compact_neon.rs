//! Specialized `aarch64` NEON compact room-bound scan and distance-key emit.

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_arguments
)]

use std::arch::aarch64::{
    int8x16_t, uint8x16_t, vandq_u8, vceqzq_s8, vcltq_s8, vcltzq_s8, vdupq_n_s8, vdupq_n_u8,
    vget_high_u8, vget_lane_u64, vget_low_u8, vgetq_lane_u64, vld1q_s8, vld1q_u8, vmaxq_s8,
    vmlal_u8, vmull_u8, vorr_u8, vorrq_u8, vpaddq_u8, vqsubq_s8, vreinterpret_u64_u8,
    vreinterpretq_u8_s8, vreinterpretq_u64_u8, vst1q_u16, vsubq_u8,
};

use super::{BACK, CAP, CORNER, CollisionSoa, Direction, FRONT, INSIDE, PackedBounds, Point, Rect};
use crate::builder_simd::half_space_for_dir;

#[inline]
pub(crate) fn filter(
    soa: &CollisionSoa,
    start: Point,
    radius: i32,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    debug_assert!(super::can_scan(soa, start, radius));
    assert!(soa.len() <= CAP);
    if soa.len() == 0 {
        return Some((0, space));
    }
    // SAFETY: NEON is baseline on aarch64; `soa.len() <= CAP == 48`.
    unsafe {
        match dir {
            Direction::Left => filter_dir::<1>(soa, start, radius as i8, space, out),
            Direction::Top => filter_dir::<2>(soa, start, radius as i8, space, out),
            Direction::Right => filter_dir::<3>(soa, start, radius as i8, space, out),
            _ => filter_dir::<4>(soa, start, radius as i8, space, out),
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn scan_chunk<const DIR: u8>(
    bounds: &PackedBounds,
    offset: usize,
    sx: int8x16_t,
    sy: int8x16_t,
    v_rad: int8x16_t,
    weights: uint8x16_t,
) -> (int8x16_t, int8x16_t, uint8x16_t, uint8x16_t, uint8x16_t) {
    // SAFETY: `offset` is 0, 16, or 32 and `CAP == 48`.
    let (left, right, top, bottom) = unsafe {
        (
            vqsubq_s8(vld1q_s8(bounds.left.as_ptr().add(offset)), sx),
            vqsubq_s8(sx, vld1q_s8(bounds.right.as_ptr().add(offset))),
            vqsubq_s8(vld1q_s8(bounds.top.as_ptr().add(offset)), sy),
            vqsubq_s8(sy, vld1q_s8(bounds.bottom.as_ptr().add(offset))),
        )
    };
    let (dx, dy) = (vmaxq_s8(left, right), vmaxq_s8(top, bottom));
    let distance = vmaxq_s8(dx, dy);
    let hit = vcltq_s8(distance, v_rad);
    let (along, perp) = match DIR {
        1 => (left, dy),
        2 => (top, dx),
        3 => (right, dy),
        _ => (bottom, dx),
    };
    let ahead = vcltzq_s8(along);
    let touch = vceqzq_s8(distance);
    // `ahead` is 0xFF (front -> 2) or 0x00 (back -> 1): `1 - ahead` computes both in 1 op.
    let face = vsubq_u8(vdupq_n_u8(1), ahead);
    let corner = vandq_u8(vceqzq_s8(perp), vdupq_n_u8(CORNER));
    let inside = vandq_u8(vcltzq_s8(distance), vdupq_n_u8(INSIDE));
    let flags = vorrq_u8(inside, vandq_u8(touch, vorrq_u8(face, corner)));
    let full = vandq_u8(weights, hit);
    (dx, dy, full, vandq_u8(full, ahead), flags)
}

#[inline]
#[target_feature(enable = "neon")]
fn reduce_flags(flags: uint8x16_t) -> u8 {
    let f8 = vorr_u8(vget_low_u8(flags), vget_high_u8(flags));
    let w = vget_lane_u64::<0>(vreinterpret_u64_u8(f8));
    let w = (w | (w >> 32)) as u32;
    let w = w | (w >> 16);
    (w | (w >> 8)) as u8
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn emit_chunk(
    dx: int8x16_t,
    dy: int8x16_t,
    mut mask: u32,
    keys: &[u32],
    out: &mut [u64],
    kept: &mut usize,
) {
    if mask == 0 {
        return;
    }
    let zero = vdupq_n_s8(0);
    let ax = vreinterpretq_u8_s8(vmaxq_s8(dx, zero));
    let ay = vreinterpretq_u8_s8(vmaxq_s8(dy, zero));
    let sq = |a, b| vmlal_u8(vmull_u8(a, a), b, b);
    let mut dist2 = [0_u16; 16];
    // SAFETY: `dist2` holds 16 `u16` lanes (two 128-bit stores).
    unsafe {
        vst1q_u16(dist2.as_mut_ptr(), sq(vget_low_u8(ax), vget_low_u8(ay)));
        vst1q_u16(
            dist2.as_mut_ptr().add(8),
            sq(vget_high_u8(ax), vget_high_u8(ay)),
        );
    }
    let mut k = *kept;
    while mask != 0 {
        let j = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        // SAFETY: `j < 16`; `out` and `keys` bounds asserted by caller.
        let (d, kl) = unsafe { (*dist2.get_unchecked(j), *keys.get_unchecked(j)) };
        unsafe { *out.get_unchecked_mut(k) = (u64::from(d) << 32) | u64::from(kl) };
        k += 1;
    }
    *kept = k;
}

#[inline]
const fn select_mask<const DIR: u8>(
    contacts: u8,
    full: u64,
    half: u64,
    start: Point,
    space: Rect,
) -> Option<(u64, Rect, bool)> {
    if contacts & INSIDE != 0 {
        return None;
    }
    match contacts {
        BACK => Some((half, half_space_for_dir(space, start, DIR), false)),
        both if both == BACK | FRONT => {
            let sliver = if DIR & 1 != 0 {
                Rect::new(start.x, space.top, start.x, space.bottom)
            } else {
                Rect::new(space.left, start.y, space.right, start.y)
            };
            Some((0, sliver, true))
        }
        _ => Some((full, space, false)),
    }
}

#[target_feature(enable = "neon")]
unsafe fn filter_dir<const DIR: u8>(
    soa: &CollisionSoa,
    start: Point,
    radius: i8,
    space: Rect,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    const W: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    let (bounds, len) = (&soa.packed, soa.len());
    // SAFETY: `W` has 16 bytes.
    let weights = unsafe { vld1q_u8(W.as_ptr()) };
    let (sx, sy, v_rad) = (
        vdupq_n_s8(start.x as i8),
        vdupq_n_s8(start.y as i8),
        vdupq_n_s8(radius),
    );
    let valid = (!0_u64) >> (64 - len);
    let (dx0, dy0, f0, h0, fl0) = unsafe { scan_chunk::<DIR>(bounds, 0, sx, sy, v_rad, weights) };
    if len <= 16 {
        let q = vpaddq_u8(vpaddq_u8(f0, h0), vpaddq_u8(f0, h0));
        let m = vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(q, q)));
        let (mask, eff, sl) = select_mask::<DIR>(
            reduce_flags(fl0),
            m & valid,
            (m >> 16) & valid,
            start,
            space,
        )?;
        if sl || mask == 0 {
            return Some((0, eff));
        }
        assert!(out.len() >= mask.count_ones() as usize && soa.key_lo.len() >= len);
        let mut kept = 0;
        unsafe { emit_chunk(dx0, dy0, mask as u32, &soa.key_lo, out, &mut kept) };
        return Some((kept, eff));
    }
    let (dx1, dy1, f1, h1, fl1) = unsafe { scan_chunk::<DIR>(bounds, 16, sx, sy, v_rad, weights) };
    let (mut dx2, mut dy2) = (dx0, dy0);
    let (contacts, full, half) = if len <= 32 {
        let q = vpaddq_u8(vpaddq_u8(f0, f1), vpaddq_u8(h0, h1));
        let m = vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(q, q)));
        (
            reduce_flags(vorrq_u8(fl0, fl1)),
            m & valid,
            (m >> 32) & valid,
        )
    } else {
        let (x2, y2, f2, h2, fl2) =
            unsafe { scan_chunk::<DIR>(bounds, 32, sx, sy, v_rad, weights) };
        (dx2, dy2) = (x2, y2);
        let qa = vpaddq_u8(vpaddq_u8(f0, f1), vpaddq_u8(f2, h0));
        let ph12 = vpaddq_u8(h1, h2);
        let r64 = vreinterpretq_u64_u8(vpaddq_u8(qa, vpaddq_u8(ph12, ph12)));
        let (lo, hi) = (vgetq_lane_u64::<0>(r64), vgetq_lane_u64::<1>(r64));
        let c = reduce_flags(vorrq_u8(vorrq_u8(fl0, fl1), fl2));
        (
            c,
            lo & valid,
            ((lo >> 48) | ((hi & 0xFFFF_FFFF) << 16)) & valid,
        )
    };
    let (mask, eff, sliver) = select_mask::<DIR>(contacts, full, half, start, space)?;
    if sliver || mask == 0 {
        return Some((0, eff));
    }
    assert!(out.len() >= mask.count_ones() as usize && soa.key_lo.len() >= len);
    let mut kept = 0;
    unsafe {
        emit_chunk(
            dx0,
            dy0,
            (mask & 0xFFFF) as u32,
            &soa.key_lo,
            out,
            &mut kept,
        );
        emit_chunk(
            dx1,
            dy1,
            ((mask >> 16) & 0xFFFF) as u32,
            &soa.key_lo[16..],
            out,
            &mut kept,
        );
        if len > 32 {
            emit_chunk(
                dx2,
                dy2,
                (mask >> 32) as u32,
                &soa.key_lo[32..],
                out,
                &mut kept,
            );
        }
    }
    Some((kept, eff))
}

#[cfg(test)]
#[path = "builder_compact_neon_tests.rs"]
mod tests;
