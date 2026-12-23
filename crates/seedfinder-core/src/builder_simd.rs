//! 4-wide SIMD filter/distance kernel for `Builder.findFreeSpace`.
//!
//! Consumes [`CollisionSoa`] and emits packed keys
//! `((distance as u32 as u64) << 32) | (active_idx << 16) | soa_pos` so sorting
//! preserves exact `(distance, active_idx)` tie order while indexing the
//! contiguous `rects` slice directly.

#![allow(unsafe_code)]

pub(crate) use crate::builder_soa::CollisionSoa;
#[cfg(target_arch = "aarch64")]
use crate::builder_sort::COMPRESS_LUTS;
pub(crate) use crate::builder_sort::sort_collision_keys;
use crate::geometry::{Point, Rect};

/// Above this square, `f32(sqrt(n))` stops being strictly increasing in `n`.
pub(crate) const MAX_EXACTLY_ORDERED_SQUARE: i32 = 1 << 22;

/// Extra slack slots required in `out` so branchless SIMD compress
/// stores (up to 8 `u64` lanes in AVX-512, 4 in AVX2, 2 in NEON) can write
/// unconditionally past `kept`.
pub(crate) const FILTER_OUT_SLACK: usize = 15;

/// The half of `space` on the `dir` side of `start`; `dir` is 1 for left, 2 for
/// top, 3 for right and 4 for bottom.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline]
pub(crate) const fn half_space_for_dir(space: Rect, start: Point, dir: u8) -> Rect {
    match dir {
        1 => Rect::new(space.left, space.top, start.x, space.bottom),
        2 => Rect::new(space.left, space.top, space.right, start.y),
        3 => Rect::new(start.x, space.top, space.right, space.bottom),
        _ => Rect::new(space.left, start.y, space.right, space.bottom),
    }
}

/// Fused filter + containment check + packed
/// `(distance << 32) | (active_idx << 16) | soa_pos` keys. Returns `None` if
/// any intersecting rectangle strictly contains `start`.
pub(crate) fn filter_and_distance_keys_soa(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    out: &mut [u64],
) -> Option<usize> {
    assert!(out.len() >= soa.rects.len() + FILTER_OUT_SLACK);
    if space.is_empty() || soa.rects.is_empty() {
        return Some(0);
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: NEON is baseline on aarch64; SoA arrays are 16-lane padded and
    // `out.len() >= soa.rects.len() + FILTER_OUT_SLACK` keeps stores in bounds.
    unsafe {
        filter_and_distance_keys_neon(soa, start, space, out)
    }
    #[cfg(target_arch = "x86_64")]
    {
        crate::builder_simd_x86::filter_and_distance_keys_x86(soa, start, space, out)
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    filter_and_distance_keys_scalar(soa, start, space, out)
}

/// Fused filter + half-space pre-clipping for `place_room_core`.
/// When a unique `dist == 0` rectangle strictly straddles `start` along the
/// axis perpendicular to `dir`, returns `Some((kept, half_space))` containing
/// only rectangles still intersecting `half_space`. When opposite faces
/// sandwich `start` along the `dir` axis with no other touching rooms,
/// collapses directly to the zero-width/height sliver. Otherwise falls back to
/// `Some((kept, space))`. Returns `None` if any intersecting rectangle in
/// `space` strictly contains `start`.
#[inline]
pub(crate) fn filter_and_distance_keys_half_space_soa(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    dir: crate::room::Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    assert!(out.len() >= soa.rects.len() + FILTER_OUT_SLACK);
    if space.is_empty() || soa.rects.is_empty() {
        return Some((0, space));
    }
    #[cfg(target_arch = "aarch64")]
    {
        crate::builder_simd_neon::filter_and_distance_keys_half_space_neon(
            soa, start, space, dir, out,
        )
    }
    #[cfg(target_arch = "x86_64")]
    {
        crate::builder_simd_x86::filter_and_distance_keys_half_space_x86(
            soa, start, space, dir, out,
        )
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        let _ = dir;
        filter_and_distance_keys_soa(soa, start, space, out).map(|kept| (kept, space))
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]
pub(crate) unsafe fn filter_and_distance_keys_neon(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    out: &mut [u64],
) -> Option<usize> {
    use std::arch::aarch64::{
        uint8x16x2_t, vaddq_s32, vaddvq_u32, vandq_u32, vcgtq_s32, vcltq_s32, vdupq_n_s32,
        vld1q_s32, vld1q_u8, vld1q_u32, vmaxq_s32, vmaxvq_u32, vmlaq_s32, vmulq_s32, vqtbl2q_u8,
        vreinterpretq_u8_u32, vreinterpretq_u32_s32, vst1q_u8, vsubq_s32, vzip1q_u32, vzip2q_u32,
    };
    let end = (soa.rects.len() + 3) & !3;
    let (l_ptr, t_ptr, r_ptr, b_ptr) = (
        soa.left.as_ptr(),
        soa.top.as_ptr(),
        soa.right.as_ptr(),
        soa.bottom.as_ptr(),
    );
    let (key_lo_ptr, out_ptr) = (soa.key_lo.as_ptr(), out.as_mut_ptr());
    let (v_sl, v_st, v_sr, v_sb) = (
        vdupq_n_s32(space.left),
        vdupq_n_s32(space.top),
        vdupq_n_s32(space.right),
        vdupq_n_s32(space.bottom),
    );
    let (v_sx, v_sy, v_zero) = (vdupq_n_s32(start.x), vdupq_n_s32(start.y), vdupq_n_s32(0));
    let lane_bits: [u32; 4] = [1, 2, 4, 8];
    let v_bits = unsafe { vld1q_u32(lane_bits.as_ptr()) };
    let (mut kept, mut i) = (0_usize, 0_usize);
    while i < end {
        let (l, t, r, b) = unsafe {
            (
                vld1q_s32(l_ptr.add(i)),
                vld1q_s32(t_ptr.add(i)),
                vld1q_s32(r_ptr.add(i)),
                vld1q_s32(b_ptr.add(i)),
            )
        };
        let hit = vandq_u32(
            vandq_u32(vcltq_s32(l, v_sr), vcgtq_s32(r, v_sl)),
            vandq_u32(vcltq_s32(t, v_sb), vcgtq_s32(b, v_st)),
        );
        let mask = vaddvq_u32(vandq_u32(hit, v_bits)) as usize;
        if mask == 0 {
            i += 4;
            continue;
        }
        let inside = vandq_u32(
            vandq_u32(vcgtq_s32(v_sx, l), vcltq_s32(v_sx, r)),
            vandq_u32(vcgtq_s32(v_sy, t), vcltq_s32(v_sy, b)),
        );
        if vmaxvq_u32(vandq_u32(hit, inside)) != 0 {
            return None;
        }
        let dx = vaddq_s32(
            vmaxq_s32(vsubq_s32(l, v_sx), v_zero),
            vmaxq_s32(vsubq_s32(v_sx, r), v_zero),
        );
        let dy = vaddq_s32(
            vmaxq_s32(vsubq_s32(t, v_sy), v_zero),
            vmaxq_s32(vsubq_s32(v_sy, b), v_zero),
        );
        let v_dist = vreinterpretq_u32_s32(vmlaq_s32(vmulq_s32(dx, dx), dy, dy));
        let v_key_lo = unsafe { vld1q_u32(key_lo_ptr.add(i)) };
        let tbl = uint8x16x2_t(
            vreinterpretq_u8_u32(vzip1q_u32(v_key_lo, v_dist)),
            vreinterpretq_u8_u32(vzip2q_u32(v_key_lo, v_dist)),
        );
        let (lo_tbl, hi_tbl, count_tbl) = &COMPRESS_LUTS;
        let lo = vqtbl2q_u8(tbl, unsafe {
            vld1q_u8(lo_tbl.get_unchecked(mask).as_ptr())
        });
        let hi = vqtbl2q_u8(tbl, unsafe {
            vld1q_u8(hi_tbl.get_unchecked(mask).as_ptr())
        });
        unsafe {
            vst1q_u8(out_ptr.add(kept).cast::<u8>(), lo);
            vst1q_u8(out_ptr.add(kept + 2).cast::<u8>(), hi);
        }
        kept += usize::from(unsafe { *count_tbl.get_unchecked(mask) });
        i += 4;
    }
    Some(kept)
}

#[cfg(any(test, not(target_arch = "aarch64")))]
#[allow(clippy::cast_sign_loss, clippy::many_single_char_names)]
pub(crate) fn filter_and_distance_keys_scalar(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    out: &mut [u64],
) -> Option<usize> {
    if space.is_empty() {
        return Some(0);
    }
    let mut kept = 0_usize;
    for (i, &rect) in soa.rects.iter().enumerate() {
        let (l, t, r, b) = (rect.left, rect.top, rect.right, rect.bottom);
        if l < space.right && r > space.left && t < space.bottom && b > space.top {
            if start.x > l && start.x < r && start.y > t && start.y < b {
                return None;
            }
            let x = l
                .wrapping_sub(start.x)
                .max(0)
                .wrapping_add(start.x.wrapping_sub(r).max(0));
            let y = t
                .wrapping_sub(start.y)
                .max(0)
                .wrapping_add(start.y.wrapping_sub(b).max(0));
            let distance = x.wrapping_mul(x).wrapping_add(y.wrapping_mul(y));
            debug_assert!((0..MAX_EXACTLY_ORDERED_SQUARE).contains(&distance));
            out[kept] = (u64::from(distance as u32) << 32) | u64::from(soa.key_lo[i]);
            kept += 1;
        }
    }
    Some(kept)
}
