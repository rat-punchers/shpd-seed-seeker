//! 4-wide NEON (with scalar fallback) wall/valid bitmask builder for
//! `maze_tail::step_impl`.

#![allow(unsafe_code)]

use crate::rng::FastRem31;

pub(crate) const BLOCK_STATES: usize = 128;

#[cfg(target_arch = "aarch64")]
#[inline]
#[allow(clippy::inline_always)]
unsafe fn neon_mod_or_shift<const POW2: bool>(
    v: std::arch::aarch64::uint32x4_t,
    neg_shift: std::arch::aarch64::int32x4_t,
    recip: std::arch::aarch64::uint32x2_t,
    rshift: std::arch::aarch64::int64x2_t,
    div: std::arch::aarch64::uint32x4_t,
) -> std::arch::aarch64::uint32x4_t {
    use std::arch::aarch64::{
        vget_high_u32, vget_low_u32, vmlsq_u32, vmull_u32, vreinterpretq_u32_u64, vshlq_u32,
        vshlq_u64, vuzp1q_u32,
    };
    if POW2 {
        unsafe { vshlq_u32(v, neg_shift) }
    } else {
        unsafe {
            let lo = vshlq_u64(vmull_u32(vget_low_u32(v), recip), rshift);
            let hi = vshlq_u64(vmull_u32(vget_high_u32(v), recip), rshift);
            let q = vuzp1q_u32(vreinterpretq_u32_u64(lo), vreinterpretq_u32_u64(hi));
            vmlsq_u32(v, q, div)
        }
    }
}

#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn pack4_bits(cols: &[u64], x: [usize; 4], y: [u32; 4]) -> u64 {
    unsafe {
        ((*cols.get_unchecked(x[0]) >> y[0]) & 1)
            | (((*cols.get_unchecked(x[1]) >> y[1]) & 1) << 1)
            | (((*cols.get_unchecked(x[2]) >> y[2]) & 1) << 2)
            | (((*cols.get_unchecked(x[3]) >> y[3]) & 1) << 3)
    }
}

#[cfg(target_arch = "aarch64")]
#[inline]
#[allow(
    clippy::cast_possible_wrap,
    clippy::similar_names,
    clippy::too_many_arguments
)]
pub(crate) fn build_hit_masks<const X_POW2: bool, const Y_POW2: bool, const CHECK_VALID: bool>(
    cols: &[u64],
    valid_cols: &[u64],
    bits: &[u32; BLOCK_STATES],
    x_shift: u32,
    y_shift: u32,
    x_rem: FastRem31,
    y_rem: FastRem31,
) -> (u128, u128, u32) {
    let (mut hit_lo, mut hit_hi, mut val_lo, mut val_hi) = (0_u64, 0_u64, 0_u64, 0_u64);
    // SAFETY: `aarch64` guarantees NEON; `bits` has 128 elems, and `FastRem31`/shift
    // yields coordinates strictly `< cols.len() == valid_cols.len()`.
    let max_b = unsafe {
        use std::arch::aarch64::{
            vdup_n_u32, vdupq_n_s32, vdupq_n_s64, vdupq_n_u32, vgetq_lane_u32, vld1q_u32,
            vmaxq_u32, vmaxvq_u32,
        };
        let src = bits.as_ptr();
        let (x_neg, y_neg) = (
            vdupq_n_s32(-(x_shift as i32)),
            vdupq_n_s32(-(y_shift as i32)),
        );
        let (x_recip, y_recip) = (vdup_n_u32(x_rem.recip), vdup_n_u32(y_rem.recip));
        let (x_rshift, y_rshift) = (
            vdupq_n_s64(-i64::from(x_rem.shift)),
            vdupq_n_s64(-i64::from(y_rem.shift)),
        );
        let (x_div, y_div) = (vdupq_n_u32(x_rem.divisor), vdupq_n_u32(y_rem.divisor));
        let mut v_max = vld1q_u32(src.add(124));
        for k in (0..124).step_by(4) {
            let (vx, vy) = (vld1q_u32(src.add(k)), vld1q_u32(src.add(k + 1)));
            v_max = vmaxq_u32(v_max, vx);
            let rx = neon_mod_or_shift::<X_POW2>(vx, x_neg, x_recip, x_rshift, x_div);
            let ry = neon_mod_or_shift::<Y_POW2>(vy, y_neg, y_recip, y_rshift, y_div);
            let xs = [
                vgetq_lane_u32::<0>(rx) as usize,
                vgetq_lane_u32::<1>(rx) as usize,
                vgetq_lane_u32::<2>(rx) as usize,
                vgetq_lane_u32::<3>(rx) as usize,
            ];
            let ys = [
                vgetq_lane_u32::<0>(ry),
                vgetq_lane_u32::<1>(ry),
                vgetq_lane_u32::<2>(ry),
                vgetq_lane_u32::<3>(ry),
            ];
            let hn = pack4_bits(cols, xs, ys);
            if k < 64 {
                hit_lo |= hn << k;
            } else {
                hit_hi |= hn << (k - 64);
            }
            if CHECK_VALID {
                let vn = pack4_bits(valid_cols, xs, ys);
                if k < 64 {
                    val_lo |= vn << k;
                } else {
                    val_hi |= vn << (k - 64);
                }
            }
        }
        vmaxvq_u32(v_max)
    };
    (
        u128::from(hit_lo) | (u128::from(hit_hi) << 64),
        u128::from(val_lo) | (u128::from(val_hi) << 64),
        max_b,
    )
}

#[cfg(not(target_arch = "aarch64"))]
#[inline]
#[allow(clippy::similar_names, clippy::too_many_arguments)]
pub(crate) fn build_hit_masks_scalar(
    cols: &[u64],
    valid_cols: &[u64],
    bits: &[u32; BLOCK_STATES],
    x_pow2: bool,
    y_pow2: bool,
    check_valid: bool,
    x_shift: u32,
    y_shift: u32,
    x_rem: FastRem31,
    y_rem: FastRem31,
) -> (u128, u128, u32) {
    let (mut hit_lo, mut hit_hi, mut val_lo, mut val_hi) = (0_u64, 0_u64, 0_u64, 0_u64);
    let mut max_bits = bits[124].max(bits[125]).max(bits[126]).max(bits[127]);
    for idx in 0..124 {
        let (bx, by) = (bits[idx], bits[idx + 1]);
        max_bits = max_bits.max(bx);
        let x = (if x_pow2 { bx >> x_shift } else { x_rem.rem(bx) }) as usize;
        let y = if y_pow2 { by >> y_shift } else { y_rem.rem(by) };
        let (hit, valid) = ((cols[x] >> y) & 1, (valid_cols[x] >> y) & 1);
        if idx < 64 {
            hit_lo |= hit << idx;
            if check_valid {
                val_lo |= valid << idx;
            }
        } else {
            hit_hi |= hit << (idx - 64);
            if check_valid {
                val_hi |= valid << (idx - 64);
            }
        }
    }
    (
        u128::from(hit_lo) | (u128::from(hit_hi) << 64),
        u128::from(val_lo) | (u128::from(val_hi) << 64),
        max_bits,
    )
}
