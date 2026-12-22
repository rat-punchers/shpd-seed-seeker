//! Exact-order `aarch64` NEON `Builder.findNeighbours` and
//! `find_neighbours_flat`.
//!
//! Uses an 8-wide `int16x8_t` fast path whenever all coordinates lie in
//! `[-16384, 16383]` (true for every real dungeon level, where differences fit
//! in `i16` without overflow and a single `vmovn_u16` + `vget_lane_u64`
//! extracts all 8 hit lanes with zero cross-lane reductions), falling back to
//! an exact 4-wide `int32x4_t` NEON scan for extreme 32-bit coordinates.

#![allow(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use std::arch::aarch64::{
    vandq_u16, vandq_u32, vceqq_s16, vceqq_s32, vcgeq_s16, vcgeq_s32, vcleq_s32, vdupq_n_s16,
    vdupq_n_s32, vget_lane_u64, vld1q_s16, vld1q_s32, vmaxq_s16, vmaxq_s32, vminq_s16, vminq_s32,
    vmovn_u16, vorrq_u16, vorrq_u32, vreinterpret_u64_u8, vreinterpretq_u16_u32, vsubq_s16,
    vsubq_s32, vuzp1q_u16,
};
use std::mem::MaybeUninit;

use crate::builder::flat_graph::add_neighbour_flat;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_ROOMS};
use crate::room::{Room, RoomId, add_neighbour};

/// Up to 64 live rooms plus 7 sentinel padding lanes for unmasked 8-wide loads.
const BUF_LEN: usize = 72;

struct BoundsI16 {
    ls: [MaybeUninit<i16>; BUF_LEN],
    ts: [MaybeUninit<i16>; BUF_LEN],
    rs: [MaybeUninit<i16>; BUF_LEN],
    bs: [MaybeUninit<i16>; BUF_LEN],
}

impl BoundsI16 {
    #[inline]
    fn uninit() -> Self {
        Self {
            ls: [MaybeUninit::uninit(); BUF_LEN],
            ts: [MaybeUninit::uninit(); BUF_LEN],
            rs: [MaybeUninit::uninit(); BUF_LEN],
            bs: [MaybeUninit::uninit(); BUF_LEN],
        }
    }

    /// Packs `iter` into `i16` `SoA` with 7 sentinel lanes; returns `true` iff
    /// every coordinate lies in `[-16384, 16383]`.
    #[inline]
    fn try_pack(&mut self, iter: impl ExactSizeIterator<Item = [i32; 4]>) -> bool {
        let n = iter.len();
        debug_assert!((2..=64).contains(&n));
        let mut oob = 0_u32;
        for (idx, b) in iter.enumerate() {
            oob |= (b[0].wrapping_add(16384) as u32)
                | (b[1].wrapping_add(16384) as u32)
                | (b[2].wrapping_add(16384) as u32)
                | (b[3].wrapping_add(16384) as u32);
            // SAFETY: `idx < n <= 64 < BUF_LEN`.
            unsafe {
                self.ls.get_unchecked_mut(idx).write(b[0] as i16);
                self.ts.get_unchecked_mut(idx).write(b[1] as i16);
                self.rs.get_unchecked_mut(idx).write(b[2] as i16);
                self.bs.get_unchecked_mut(idx).write(b[3] as i16);
            }
        }
        if (oob & !0x7FFF_u32) != 0 {
            return false;
        }
        // Sentinel `(i16::MAX, i16::MAX, i16::MIN, i16::MIN)` makes `il == ir`
        // and `it == ib` unconditionally false against any coordinate.
        for pad in n..n + 7 {
            // SAFETY: `pad < n + 7 <= 71 < BUF_LEN`.
            unsafe {
                self.ls.get_unchecked_mut(pad).write(i16::MAX);
                self.ts.get_unchecked_mut(pad).write(i16::MAX);
                self.rs.get_unchecked_mut(pad).write(i16::MIN);
                self.bs.get_unchecked_mut(pad).write(i16::MIN);
            }
        }
        true
    }
}

struct BoundsI32 {
    ls: [MaybeUninit<i32>; BUF_LEN],
    ts: [MaybeUninit<i32>; BUF_LEN],
    rs: [MaybeUninit<i32>; BUF_LEN],
    bs: [MaybeUninit<i32>; BUF_LEN],
}

impl BoundsI32 {
    #[cold]
    fn pack(iter: impl ExactSizeIterator<Item = [i32; 4]>) -> Self {
        let n = iter.len();
        debug_assert!((2..=64).contains(&n));
        let mut ls = [MaybeUninit::uninit(); BUF_LEN];
        let mut ts = [MaybeUninit::uninit(); BUF_LEN];
        let mut rs = [MaybeUninit::uninit(); BUF_LEN];
        let mut bs = [MaybeUninit::uninit(); BUF_LEN];
        for (idx, b) in iter.enumerate() {
            unsafe {
                ls.get_unchecked_mut(idx).write(b[0]);
                ts.get_unchecked_mut(idx).write(b[1]);
                rs.get_unchecked_mut(idx).write(b[2]);
                bs.get_unchecked_mut(idx).write(b[3]);
            }
        }
        for pad in n..n + 3 {
            unsafe {
                ls.get_unchecked_mut(pad).write(i32::MAX);
                ts.get_unchecked_mut(pad).write(i32::MAX);
                rs.get_unchecked_mut(pad).write(i32::MIN);
                bs.get_unchecked_mut(pad).write(i32::MIN);
            }
        }
        Self { ls, ts, rs, bs }
    }
}

/// Exact-order NEON `Builder.findNeighbours` for `2 <= order.len() <= 64`.
#[inline]
pub(crate) fn try_find_neighbours_neon(rooms: &mut [Room], order: &[RoomId]) -> bool {
    let n = order.len();
    if !(2..=64).contains(&n) {
        return false;
    }
    let mut b16 = BoundsI16::uninit();
    if b16.try_pack(order.iter().map(|&id| {
        let r = rooms[id].bounds;
        [r.left, r.top, r.right, r.bottom]
    })) {
        // SAFETY: NEON is baseline on `aarch64`; `b16` is packed with sentinels.
        let _ = unsafe {
            scan_neighbours_i16_neon(&b16, n, |i, j| {
                add_neighbour(rooms, order[i], order[j]);
                Ok::<(), ()>(())
            })
        };
    } else {
        let b32 = BoundsI32::pack(order.iter().map(|&id| {
            let r = rooms[id].bounds;
            [r.left, r.top, r.right, r.bottom]
        }));
        let _ = unsafe {
            scan_neighbours_i32_neon(&b32, n, |i, j| {
                add_neighbour(rooms, order[i], order[j]);
                Ok::<(), ()>(())
            })
        };
    }
    true
}

/// Exact-order NEON `find_neighbours_flat` for
/// `2 <= active.len() <= MAX_FLAT_ROOMS`.
#[inline]
pub(crate) fn try_find_neighbours_flat_neon(
    s: &mut BuilderGraphScratch,
    active: &[u8],
) -> Option<Result<(), FlatFallback>> {
    let n = active.len();
    if !(2..=MAX_FLAT_ROOMS).contains(&n) {
        return None;
    }
    let mut b16 = BoundsI16::uninit();
    if b16.try_pack(active.iter().map(|&id| s.rooms[usize::from(id)].bounds)) {
        // SAFETY: NEON is baseline on `aarch64`; `b16` is packed with sentinels.
        Some(unsafe {
            scan_neighbours_i16_neon(&b16, n, |i, j| {
                let _ = add_neighbour_flat(s, usize::from(active[i]), usize::from(active[j]))?;
                Ok(())
            })
        })
    } else {
        let b32 = BoundsI32::pack(active.iter().map(|&id| s.rooms[usize::from(id)].bounds));
        Some(unsafe {
            scan_neighbours_i32_neon(&b32, n, |i, j| {
                let _ = add_neighbour_flat(s, usize::from(active[i]), usize::from(active[j]))?;
                Ok(())
            })
        })
    }
}

/// 8-wide `int16x8_t` NEON neighbour scan for coordinates in `[-16384, 16383]`.
#[inline]
#[target_feature(enable = "neon")]
unsafe fn scan_neighbours_i16_neon<E>(
    b: &BoundsI16,
    n: usize,
    mut on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Result<(), E> {
    let (l_ptr, t_ptr) = (b.ls.as_ptr().cast::<i16>(), b.ts.as_ptr().cast::<i16>());
    let (r_ptr, b_ptr) = (b.rs.as_ptr().cast::<i16>(), b.bs.as_ptr().cast::<i16>());
    let v_two = vdupq_n_s16(2);
    for i in 0..n - 1 {
        let (v_al, v_at) = unsafe { (vdupq_n_s16(*l_ptr.add(i)), vdupq_n_s16(*t_ptr.add(i))) };
        let (v_ar, v_ab) = unsafe { (vdupq_n_s16(*r_ptr.add(i)), vdupq_n_s16(*b_ptr.add(i))) };
        let mut j = i + 1;
        while j < n {
            let (bl, bt, br, bb) = unsafe {
                (
                    vld1q_s16(l_ptr.add(j)),
                    vld1q_s16(t_ptr.add(j)),
                    vld1q_s16(r_ptr.add(j)),
                    vld1q_s16(b_ptr.add(j)),
                )
            };
            let (il, ir) = (vmaxq_s16(v_al, bl), vminq_s16(v_ar, br));
            let (it, ib) = (vmaxq_s16(v_at, bt), vminq_s16(v_ab, bb));
            let kv = vandq_u16(vceqq_s16(il, ir), vcgeq_s16(vsubq_s16(ib, it), v_two));
            let kh = vandq_u16(vceqq_s16(it, ib), vcgeq_s16(vsubq_s16(ir, il), v_two));
            // Narrow 8 x u16 masks (0x0000 / 0xFFFF) to 8 x u8 (0x00 / 0xFF) in one GPR u64.
            let mut mask = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vorrq_u16(kv, kh))), 0);
            while mask != 0 {
                let lane = (mask.trailing_zeros() >> 3) as usize;
                mask ^= 0xFF_u64 << (lane << 3);
                on_hit(i, j + lane)?;
            }
            j += 8;
        }
    }
    Ok(())
}

/// Cold 4-wide `int32x4_t` NEON fallback for extreme coordinates outside `[-16384, 16383]`.
#[cold]
#[target_feature(enable = "neon")]
unsafe fn scan_neighbours_i32_neon<E>(
    b: &BoundsI32,
    n: usize,
    mut on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Result<(), E> {
    let (l_ptr, t_ptr) = (b.ls.as_ptr().cast::<i32>(), b.ts.as_ptr().cast::<i32>());
    let (r_ptr, b_ptr) = (b.rs.as_ptr().cast::<i32>(), b.bs.as_ptr().cast::<i32>());
    let v_two = vdupq_n_s32(2);
    for i in 0..n - 1 {
        let (v_al, v_at) = unsafe { (vdupq_n_s32(*l_ptr.add(i)), vdupq_n_s32(*t_ptr.add(i))) };
        let (v_ar, v_ab) = unsafe { (vdupq_n_s32(*r_ptr.add(i)), vdupq_n_s32(*b_ptr.add(i))) };
        let mut j = i + 1;
        while j < n {
            let (bl, bt, br, bb) = unsafe {
                (
                    vld1q_s32(l_ptr.add(j)),
                    vld1q_s32(t_ptr.add(j)),
                    vld1q_s32(r_ptr.add(j)),
                    vld1q_s32(b_ptr.add(j)),
                )
            };
            let ov = vandq_u32(
                vandq_u32(vcleq_s32(v_al, br), vcleq_s32(bl, v_ar)),
                vandq_u32(vcleq_s32(v_at, bb), vcleq_s32(bt, v_ab)),
            );
            let (il, ir) = (vmaxq_s32(v_al, bl), vminq_s32(v_ar, br));
            let (it, ib) = (vmaxq_s32(v_at, bt), vminq_s32(v_ab, bb));
            let kv = vandq_u32(vceqq_s32(il, ir), vcgeq_s32(vsubq_s32(ib, it), v_two));
            let kh = vandq_u32(vceqq_s32(it, ib), vcgeq_s32(vsubq_s32(ir, il), v_two));
            let h = vandq_u32(ov, vorrq_u32(kv, kh));
            let h16 = vreinterpretq_u16_u32(h);
            let mut mask = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vuzp1q_u16(h16, h16))), 0)
                & 0xFFFF_FFFF;
            while mask != 0 {
                let lane = (mask.trailing_zeros() >> 3) as usize;
                mask ^= 0xFF_u64 << (lane << 3);
                on_hit(i, j + lane)?;
            }
            j += 4;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "builder_neighbours_neon_tests.rs"]
mod tests;
