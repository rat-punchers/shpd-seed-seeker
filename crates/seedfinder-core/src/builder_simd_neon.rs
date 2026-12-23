//! `aarch64` NEON 4-wide Half-Space Pre-Clipping + opposite-face zero-sliver
//! collapse kernel for `Builder.findFreeSpace`.

#![allow(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use std::arch::aarch64::{
    int32x4_t, uint8x16x2_t, uint32x4_t, vaddq_s32, vaddvq_u32, vandq_u32, vceqq_s32, vcgeq_s32,
    vcgtq_s32, vcleq_s32, vcltq_s32, vdupq_n_s32, vdupq_n_u32, vld1q_s32, vld1q_u8, vld1q_u32,
    vmaxq_s32, vmlaq_s32, vmulq_s32, vorrq_u32, vqtbl2q_u8, vreinterpretq_u8_u32,
    vreinterpretq_u32_s32, vshlq_n_u32, vst1q_u8, vsubq_s32, vzip1q_u32, vzip2q_u32,
};

use crate::builder_simd::filter_and_distance_keys_neon;
use crate::builder_soa::CollisionSoa;
use crate::builder_sort::COMPRESS_LUTS;
use crate::geometry::{Point, Rect};
use crate::room::Direction;

/// Up to 16 four-lane chunks (64 rooms) pack all 4-bit chunk masks into a
/// single `u64` register (`full_nibbles` / `half_nibbles`), avoiding any stack
/// array traffic; larger inputs fall back to `filter_and_distance_keys_neon`.
const MAX_SCAN_CHUNKS_4: usize = 16;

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
pub(crate) const fn sliver_for_axis(space: Rect, start: Point, horiz: bool) -> Rect {
    if horiz {
        Rect::new(start.x, space.top, start.x, space.bottom)
    } else {
        Rect::new(space.left, start.y, space.right, start.y)
    }
}

/// Fused 4-wide NEON filter + half-space pre-clipping and opposite-face
/// zero-sliver collapse for `place_room_core` / `place_room_flat`.
#[inline]
pub(crate) fn filter_and_distance_keys_half_space_neon(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    let chunks = (soa.rects.len() + 3) >> 2;
    let space_ok = space.left < start.x
        && start.x < space.right
        && space.top < start.y
        && start.y < space.bottom
        && (space.right.wrapping_sub(space.left) as u32) <= 4096
        && (space.bottom.wrapping_sub(space.top) as u32) <= 4096;
    if matches!(dir, Direction::All) || chunks > MAX_SCAN_CHUNKS_4 || !space_ok {
        // SAFETY: NEON is baseline on `aarch64`; SoA arrays are 16-lane padded.
        return unsafe { filter_and_distance_keys_neon(soa, start, space, out) }
            .map(|kept| (kept, space));
    }
    // SAFETY: NEON is baseline on `aarch64`; `chunks <= MAX_SCAN_CHUNKS_4` and `space_ok`.
    unsafe {
        match dir {
            Direction::Left => filter_axis_neon::<true>(soa, start, space, true, out),
            Direction::Right => filter_axis_neon::<true>(soa, start, space, false, out),
            Direction::Top => filter_axis_neon::<false>(soa, start, space, true, out),
            Direction::Bottom => filter_axis_neon::<false>(soa, start, space, false, out),
            Direction::All => unreachable!(),
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn emit_distance_keys_4_neon(
    l: int32x4_t,
    t: int32x4_t,
    r: int32x4_t,
    b: int32x4_t,
    v_key_lo: uint32x4_t,
    v_sx: int32x4_t,
    v_sy: int32x4_t,
    v_zero: int32x4_t,
    out_ptr: *mut u64,
    kept: &mut usize,
    mask: usize,
) {
    let dx = vaddq_s32(
        vmaxq_s32(vsubq_s32(l, v_sx), v_zero),
        vmaxq_s32(vsubq_s32(v_sx, r), v_zero),
    );
    let dy = vaddq_s32(
        vmaxq_s32(vsubq_s32(t, v_sy), v_zero),
        vmaxq_s32(vsubq_s32(v_sy, b), v_zero),
    );
    let v_dist = vreinterpretq_u32_s32(vmlaq_s32(vmulq_s32(dx, dx), dy, dy));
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
        vst1q_u8(out_ptr.add(*kept).cast::<u8>(), lo);
        vst1q_u8(out_ptr.add(*kept + 2).cast::<u8>(), hi);
        *kept += usize::from(*count_tbl.get_unchecked(mask));
    }
}

#[target_feature(enable = "neon")]
unsafe fn emit_selected_nibbles_neon(
    soa: &CollisionSoa,
    start: Point,
    out_ptr: *mut u64,
    mut nibbles: u64,
) -> usize {
    let (l_ptr, t_ptr, r_ptr, b_ptr) = (
        soa.left.as_ptr(),
        soa.top.as_ptr(),
        soa.right.as_ptr(),
        soa.bottom.as_ptr(),
    );
    let key_lo_ptr = soa.key_lo.as_ptr();
    let (v_sx, v_sy, v_zero) = (vdupq_n_s32(start.x), vdupq_n_s32(start.y), vdupq_n_s32(0));
    let mut kept = 0_usize;
    while nibbles != 0 {
        let shift = nibbles.trailing_zeros() & !3_u32;
        let m = ((nibbles >> shift) & 0xF) as usize;
        nibbles &= !(0xF_u64 << shift);
        let i = shift as usize;
        unsafe {
            emit_distance_keys_4_neon(
                vld1q_s32(l_ptr.add(i)),
                vld1q_s32(t_ptr.add(i)),
                vld1q_s32(r_ptr.add(i)),
                vld1q_s32(b_ptr.add(i)),
                vld1q_u32(key_lo_ptr.add(i)),
                v_sx,
                v_sy,
                v_zero,
                out_ptr,
                &mut kept,
                m,
            );
        }
    }
    kept
}

/// Branchless two-phase axis-specialized NEON scan (`HORIZ = true` for
/// Left/Right, `false` for Top/Bottom).
///
/// Phase 1 packs every chunk's 4-bit full/half masks directly into `u64`
/// nibble registers (zero stack traffic, zero inner branches). Every live `SoA`
/// lane is non-empty (`left < right && top < bottom`), padding lanes are
/// `(i32::MAX, i32::MAX, i32::MIN, i32::MIN)`, and `space_ok` guarantees
/// `space.left < start.x < space.right` and `space.top < start.y < space.bottom`,
/// so `touch`, `inside`, `w_lo`, and `w_hi` automatically imply `hit`.
///
/// Phase 2 dispatches to:
/// - zero-sliver collapse (`w_lo >= 1 && w_hi >= 1 && touch == w_lo + w_hi`,
///   ~51% of real calls): returns `Some((0, sliver))`, skipping emit/sort/clip;
/// - half-space split (`touch == 1 && exact == 1`, ~39%): emits half-space only;
/// - general fallback (~10%): emits full-space masks once.
#[target_feature(enable = "neon")]
unsafe fn filter_axis_neon<const HORIZ: bool>(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    is_lo: bool,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    let chunks = (soa.rects.len() + 3) >> 2;
    let (l_ptr, t_ptr, r_ptr, b_ptr) = (
        soa.left.as_ptr(),
        soa.top.as_ptr(),
        soa.right.as_ptr(),
        soa.bottom.as_ptr(),
    );
    let (v_sl, v_st, v_sr, v_sb) = (
        vdupq_n_s32(space.left),
        vdupq_n_s32(space.top),
        vdupq_n_s32(space.right),
        vdupq_n_s32(space.bottom),
    );
    let (v_sx, v_sy) = (vdupq_n_s32(start.x), vdupq_n_s32(start.y));
    let lane_bits0: [u32; 4] = [1, 2, 4, 8];
    let v_bits0 = unsafe { vld1q_u32(lane_bits0.as_ptr()) };
    let v_bits4 = vshlq_n_u32::<4>(v_bits0);
    let (v_bit_in, v_bit_t) = (vdupq_n_u32(1 << 8), vdupq_n_u32(1 << 12));
    let (v_bit_lo, v_bit_hi) = (vdupq_n_u32(1 << 16), vdupq_n_u32(1 << 20));

    let (mut full_nibbles, mut half_nibbles) = (0_u64, 0_u64);
    let (mut inside_or, mut touch_cnt, mut w_lo_cnt, mut w_hi_cnt) = (0_u32, 0_u32, 0_u32, 0_u32);

    for chunk in 0..chunks {
        let i = chunk << 2;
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
        let (ax_lo, ax_hi, v_ax, p_lo, p_hi, v_p) = if HORIZ {
            (l, r, v_sx, t, b, v_sy)
        } else {
            (t, b, v_sy, l, r, v_sx)
        };
        let (lt_ax, gt_ax) = (vcltq_s32(ax_lo, v_ax), vcgtq_s32(ax_hi, v_ax));
        let (eq_lo, eq_hi) = (vceqq_s32(ax_lo, v_ax), vceqq_s32(ax_hi, v_ax));
        let perp = vandq_u32(vcltq_s32(p_lo, v_p), vcgtq_s32(p_hi, v_p));
        let inside = vandq_u32(perp, vandq_u32(lt_ax, gt_ax));
        let touch = vandq_u32(
            vandq_u32(vcleq_s32(ax_lo, v_ax), vcgeq_s32(ax_hi, v_ax)),
            vandq_u32(vcleq_s32(p_lo, v_p), vcgeq_s32(p_hi, v_p)),
        );
        let half_v = vandq_u32(hit, if is_lo { lt_ax } else { gt_ax });
        let w_lo = vandq_u32(perp, eq_lo);
        let w_hi = vandq_u32(perp, eq_hi);
        let packed = vaddvq_u32(vorrq_u32(
            vorrq_u32(
                vorrq_u32(vandq_u32(half_v, v_bits0), vandq_u32(hit, v_bits4)),
                vorrq_u32(vandq_u32(inside, v_bit_in), vandq_u32(touch, v_bit_t)),
            ),
            vorrq_u32(vandq_u32(w_lo, v_bit_lo), vandq_u32(w_hi, v_bit_hi)),
        ));
        let shift = i as u32;
        half_nibbles |= u64::from(packed & 0xF) << shift;
        full_nibbles |= u64::from((packed >> 4) & 0xF) << shift;
        inside_or |= packed & 0x700;
        touch_cnt += (packed >> 12) & 0x7;
        w_lo_cnt += (packed >> 16) & 0x7;
        w_hi_cnt += (packed >> 20) & 0x7;
    }

    if inside_or != 0 {
        return None;
    }
    if w_lo_cnt >= 1 && w_hi_cnt >= 1 && touch_cnt == w_lo_cnt + w_hi_cnt {
        return Some((0, sliver_for_axis(space, start, HORIZ)));
    }
    let exact_cnt = if is_lo { w_lo_cnt } else { w_hi_cnt };
    let out_ptr = out.as_mut_ptr();
    if touch_cnt == 1 && exact_cnt == 1 {
        let dir = match (HORIZ, is_lo) {
            (true, true) => 1,
            (false, true) => 2,
            (true, false) => 3,
            (false, false) => 4,
        };
        let kept = unsafe { emit_selected_nibbles_neon(soa, start, out_ptr, half_nibbles) };
        Some((kept, half_space_for_dir(space, start, dir)))
    } else {
        let kept = unsafe { emit_selected_nibbles_neon(soa, start, out_ptr, full_nibbles) };
        Some((kept, space))
    }
}

#[cfg(test)]
#[path = "builder_simd_neon_tests.rs"]
mod tests;
