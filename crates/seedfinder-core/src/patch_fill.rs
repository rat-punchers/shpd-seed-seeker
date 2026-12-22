//! Batched 4-try NEON fill-rate correction for `painter::generate_patch_bits_into`.
//!
//! Preserves Java's exact draw sequence: each try draws `(x, y)` via
//! `int_between(1, width - 1)` / `int_between(1, height - 1)` and stops at the
//! first cell matching `growing` or when `10 * tries >= width * height`.
//! Rejection fallback (`< 3e-7` per batch) is kept `#[cold] #[inline(never)]`
//! so the hot loop keeps all LCG/FastRem31 constants in registers.

#![allow(unsafe_code)]

use crate::rng::{FastBound, FastRem31, JUMP_32, JavaRandom, LCG_MASK, SmallBound31};

#[inline]
#[allow(clippy::cast_possible_truncation)]
const fn lcg_bits31(state: u64) -> u32 {
    ((state >> 17) as u32) & 0x7FFF_FFFF
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_sign_loss, clippy::too_many_arguments)]
pub(crate) fn pick_cell_slow_bounds(
    rows: &[u64],
    x_span: i32,
    y_span: i32,
    target_bit: u64,
    tries: i32,
    max_tries: i32,
    state: u64,
    generator: &mut JavaRandom,
) -> (usize, usize, u64) {
    let x_bound = FastBound::new(x_span);
    let y_bound = FastBound::new(y_span);
    pick_cell_slow(
        rows, &x_bound, &y_bound, target_bit, tries, max_tries, state, generator,
    )
}

#[inline]
#[allow(clippy::cast_possible_wrap)]
pub(crate) fn apply_flip_3x3(
    rows: &mut [u64],
    x: usize,
    y: usize,
    mut fill_difference: i32,
    growing: bool,
) -> i32 {
    let shift = x - 1;
    let mask = 0b111_u64 << shift;
    if fill_difference.unsigned_abs() >= 9 {
        let (r0, r1, r2) = (rows[y - 1], rows[y], rows[y + 1]);
        let (c0, c1, c2) = if growing {
            (!r0 & mask, !r1 & mask, !r2 & mask)
        } else {
            (r0 & mask, r1 & mask, r2 & mask)
        };
        (rows[y - 1], rows[y], rows[y + 1]) = (r0 ^ c0, r1 ^ c1, r2 ^ c2);
        #[allow(clippy::cast_possible_truncation)]
        let step = (((c0 >> shift) | ((c1 >> shift) << 3) | ((c2 >> shift) << 6)) as u32)
            .count_ones() as i32;
        fill_difference.wrapping_add(if growing { step } else { -step })
    } else {
        for row in &mut rows[y - 1..=y + 1] {
            if fill_difference == 0 {
                break;
            }
            let mut candidates = if growing { !*row & mask } else { *row & mask };
            let (flips, rem) = (candidates.count_ones(), fill_difference.unsigned_abs());
            if flips <= rem {
                *row ^= candidates;
                fill_difference = fill_difference.wrapping_add(if growing {
                    flips as i32
                } else {
                    -(flips as i32)
                });
            } else {
                for _ in 0..rem {
                    let bit = candidates & candidates.wrapping_neg();
                    *row ^= bit;
                    candidates ^= bit;
                }
                fill_difference = 0;
            }
        }
        fill_difference
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_sign_loss, clippy::too_many_arguments)]
fn pick_cell_slow(
    rows: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    target_bit: u64,
    mut tries: i32,
    max_tries: i32,
    state: u64,
    generator: &mut JavaRandom,
) -> (usize, usize, u64) {
    generator.set_state(state);
    loop {
        let x = generator.next_i32_fast_bound(x_bound).wrapping_add(1) as usize;
        let y = generator.next_i32_fast_bound(y_bound).wrapping_add(1) as usize;
        tries = tries.wrapping_add(1);
        if ((rows[y] >> x) & 1) == target_bit || tries >= max_tries {
            return (x, y, generator.state());
        }
    }
}

#[inline]
#[allow(clippy::cast_possible_wrap)]
fn map_4_coords<const POW2: bool>(
    bits: [u32; 4],
    limit: u32,
    shift: u32,
    rem: FastRem31,
) -> Option<[u32; 4]> {
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `aarch64` guarantees NEON (`asimd`).
    unsafe {
        use std::arch::aarch64::{
            vaddq_u32, vdup_n_u32, vdupq_n_s32, vdupq_n_s64, vdupq_n_u32, vget_high_u32,
            vget_low_u32, vld1q_u32, vmaxvq_u32, vmlsq_u32, vmull_u32, vreinterpretq_u32_u64,
            vshlq_u32, vshlq_u64, vst1q_u32, vuzp1q_u32,
        };
        let v = vld1q_u32(bits.as_ptr());
        if !POW2 && vmaxvq_u32(v) >= limit {
            return None;
        }
        let coords = if POW2 {
            vshlq_u32(v, vdupq_n_s32(-(shift as i32)))
        } else {
            let recip = vdup_n_u32(rem.recip);
            let neg_shift = vdupq_n_s64(-i64::from(rem.shift));
            let lo = vshlq_u64(vmull_u32(vget_low_u32(v), recip), neg_shift);
            let hi = vshlq_u64(vmull_u32(vget_high_u32(v), recip), neg_shift);
            let q = vuzp1q_u32(vreinterpretq_u32_u64(lo), vreinterpretq_u32_u64(hi));
            vmlsq_u32(v, q, vdupq_n_u32(rem.divisor))
        };
        let mut out = [0_u32; 4];
        vst1q_u32(out.as_mut_ptr(), vaddq_u32(coords, vdupq_n_u32(1)));
        Some(out)
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        if !POW2 && bits.iter().any(|&b| b >= limit) {
            return None;
        }
        let mut out = [0_u32; 4];
        for i in 0..4 {
            out[i] = if POW2 {
                bits[i] >> shift
            } else {
                rem.rem(bits[i])
            } + 1;
        }
        Some(out)
    }
}

#[allow(clippy::cast_sign_loss)]
pub(crate) fn correct_fill_bits(
    rows: &mut [u64],
    width: i32,
    height: i32,
    fill_difference: i32,
    generator: &mut JavaRandom,
) {
    if fill_difference == 0 {
        return;
    }
    assert!(width > 2 && height > 2 && rows.len() == height as usize);
    let (w, h) = ((width - 2) as u32, (height - 2) as u32);
    let xp = w.is_power_of_two();
    let yp = h.is_power_of_two();
    #[cfg(target_arch = "x86_64")]
    if crate::patch_fill_x86::try_correct_fill_x86(
        rows,
        crate::patch_fill_x86::PatchFillParams::new(width, height),
        fill_difference,
        generator,
    ) {
        return;
    }
    let f = match (xp, yp) {
        (true, true) => correct_impl::<true, true>,
        (true, false) => correct_impl::<true, false>,
        (false, true) => correct_impl::<false, true>,
        (false, false) => correct_impl::<false, false>,
    };
    f(rows, width, height, fill_difference, w, h, generator);
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::manual_div_ceil,
    clippy::needless_bitwise_bool,
    clippy::too_many_lines
)]
fn correct_impl<const X_POW2: bool, const Y_POW2: bool>(
    rows: &mut [u64],
    width: i32,
    height: i32,
    mut fill_difference: i32,
    w: u32,
    h: u32,
    generator: &mut JavaRandom,
) {
    let xb31 = SmallBound31::new(w);
    let yb31 = SmallBound31::new(h);
    let (x_shift, y_shift) = (xb31.pow2_shift, yb31.pow2_shift);
    let (x_limit, y_limit) = (xb31.limit, yb31.limit);
    let (x_rem, y_rem) = (xb31.rem, yb31.rem);

    let max_tries = (width.wrapping_mul(height) + 9) / 10;
    let growing = fill_difference < 0;
    let target_bit = u64::from(growing);
    let flip_mask = target_bit ^ 1;
    let ((m1, a1), (m2, a2), (m3, a3), (m4, a4)) = (JUMP_32[0], JUMP_32[1], JUMP_32[2], JUMP_32[3]);
    let mut state = generator.state();

    while fill_difference != 0 {
        let (mut x, mut y): (usize, usize);
        let s1 = state.wrapping_mul(m1).wrapping_add(a1);
        let s2 = state.wrapping_mul(m2).wrapping_add(a2);
        let (bx, by) = (lcg_bits31(s1), lcg_bits31(s2));
        let mut done = false;
        if (!X_POW2 && bx >= x_limit) | (!Y_POW2 && by >= y_limit) {
            (x, y, state) = pick_cell_slow_bounds(
                rows,
                width - 2,
                height - 2,
                target_bit,
                0,
                max_tries,
                state,
                generator,
            );
            done = true;
        } else {
            x = (if X_POW2 { bx >> x_shift } else { x_rem.rem(bx) } + 1) as usize;
            y = (if Y_POW2 { by >> y_shift } else { y_rem.rem(by) } + 1) as usize;
            state = s2 & LCG_MASK;
            // SAFETY: `y in 1..=height-2` and `rows.len() == height`.
            if ((unsafe { *rows.get_unchecked(y) } >> x) & 1) == target_bit || max_tries <= 1 {
                done = true;
            }
        }

        if !done {
            let mut tries = 1_i32;
            loop {
                let s1 = state.wrapping_mul(m1).wrapping_add(a1);
                let s2 = state.wrapping_mul(m2).wrapping_add(a2);
                let s3 = state.wrapping_mul(m3).wrapping_add(a3);
                let s4 = state.wrapping_mul(m4).wrapping_add(a4);
                let s5 = s4.wrapping_mul(m1).wrapping_add(a1);
                let s6 = s4.wrapping_mul(m2).wrapping_add(a2);
                let s7 = s4.wrapping_mul(m3).wrapping_add(a3);
                let s8 = s4.wrapping_mul(m4).wrapping_add(a4);
                let bxs = [
                    lcg_bits31(s1),
                    lcg_bits31(s3),
                    lcg_bits31(s5),
                    lcg_bits31(s7),
                ];
                let bys = [
                    lcg_bits31(s2),
                    lcg_bits31(s4),
                    lcg_bits31(s6),
                    lcg_bits31(s8),
                ];
                let (Some(xs), Some(ys)) = (
                    map_4_coords::<X_POW2>(bxs, x_limit, x_shift, x_rem),
                    map_4_coords::<Y_POW2>(bys, y_limit, y_shift, y_rem),
                ) else {
                    (x, y, state) = pick_cell_slow_bounds(
                        rows,
                        width - 2,
                        height - 2,
                        target_bit,
                        tries,
                        max_tries,
                        state,
                        generator,
                    );
                    break;
                };
                // SAFETY: every `ys[k] in 1..=height-2` and `rows.len() == height`.
                let (h0, h1, h2, h3) = unsafe {
                    (
                        ((*rows.get_unchecked(ys[0] as usize) >> xs[0]) & 1) ^ flip_mask,
                        ((*rows.get_unchecked(ys[1] as usize) >> xs[1]) & 1) ^ flip_mask,
                        ((*rows.get_unchecked(ys[2] as usize) >> xs[2]) & 1) ^ flip_mask,
                        ((*rows.get_unchecked(ys[3] as usize) >> xs[3]) & 1) ^ flip_mask,
                    )
                };
                let mut hit_mask = h0 | (h1 << 1) | (h2 << 2) | (h3 << 3);
                let next_tries = tries.wrapping_add(4);
                if hit_mask == 0 && next_tries < max_tries {
                    tries = next_tries;
                    state = s8 & LCG_MASK;
                    continue;
                }
                if next_tries >= max_tries {
                    hit_mask |= 1_u64 << ((max_tries - tries - 1) as u32);
                }
                let lane = hit_mask.trailing_zeros() as usize;
                (x, y) = (xs[lane] as usize, ys[lane] as usize);
                state = [s2, s4, s6, s8][lane] & LCG_MASK;
                break;
            }
        }

        fill_difference = apply_flip_3x3(rows, x, y, fill_difference, growing);
    }
    generator.set_state(state);
}

#[cfg(test)]
#[path = "patch_fill_tests.rs"]
mod tests;
