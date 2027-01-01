//! `aarch64` 32-pair multi-flip fill-rate correction.
//!
//! Generates 32 candidate `(x, y)` pairs per batch using 4-wide independent
//! 64-bit LCG lanes + Lemire division-free remainders, packs cell matches into
//! a 32-bit `match_mask` to eliminate per-attempt hit/miss branch mispredicts,
//! and updates overlapping future lanes after each 3×3 flip with 4 parallel
//! pure-GPR 8-lane SWAR box checks (avoiding cross-domain GPR↔NEON latency).

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::similar_names,
    clippy::too_many_arguments
)]

use super::{flip, pick_cell_slow_bounds};
use crate::rng::{FastBound, JUMP_32, JavaRandom, LCG_MASK, fast_rem_u32, lcg_jump_params};

static PAIR_JUMP_32: [(u64, u64); 32] = {
    let mut t = [(0_u64, 0_u64); 32];
    let mut i = 0;
    while i < 32 {
        t[i] = lcg_jump_params((i as u64 + 1) * 2);
        i += 1;
    }
    t
};

const ONES: u64 = 0x0101_0101_0101_0101;
const HIGH: u64 = 0x8080_8080_8080_8080;

#[inline]
pub(super) fn try_correct_fill_neon(
    rows: &mut [u64],
    width: i32,
    height: i32,
    diff: i32,
    generator: &mut JavaRandom,
) -> bool {
    // SWAR 3×3 box check requires 1-based `x, y <= 125` (bit 7 clear -> `w <= 64, h <= 126`).
    if width > 64 || height > 126 || diff.unsigned_abs() < 16 {
        return false;
    }
    // SAFETY: caller asserted `width > 2 && height > 2 && rows.len() == height as usize`.
    unsafe { correct_fill_32(rows, width, height, diff, generator) };
    true
}

#[inline(always)]
#[allow(clippy::inline_always)]
fn init_4(state: u64) -> ([u64; 4], [u64; 4]) {
    let sx = std::array::from_fn(|i| {
        let (m, a) = JUMP_32[2 * i];
        state.wrapping_mul(m).wrapping_add(a)
    });
    let sy = std::array::from_fn(|i| {
        let (m, a) = JUMP_32[2 * i + 1];
        state.wrapping_mul(m).wrapping_add(a)
    });
    (sx, sy)
}

#[inline(always)]
#[allow(clippy::inline_always)]
unsafe fn flip_fast_0(
    rows: &mut [u64],
    x0: usize,
    y0: usize,
    goal: u64,
    remaining: u32,
    growing: bool,
) -> u32 {
    let ptr = rows.as_mut_ptr();
    let mask = 7_u64 << x0;
    // SAFETY: `y0 in 0..=height - 3` and `rows.len() == height`.
    let (r0, r1, r2) = unsafe { (*ptr.add(y0), *ptr.add(y0 + 1), *ptr.add(y0 + 2)) };
    let (a, c, b) = ((r0 ^ goal) & mask, (r1 ^ goal) & mask, (r2 ^ goal) & mask);
    let changes = (a | c.rotate_left(3) | b.rotate_left(6)).count_ones();
    if changes > remaining {
        return flip(rows, x0 + 1, y0 + 1, remaining, growing);
    }
    unsafe {
        *ptr.add(y0) = r0 ^ a;
        *ptr.add(y0 + 1) = r1 ^ c;
        *ptr.add(y0 + 2) = r2 ^ b;
    }
    remaining - changes
}

/// Branchless 8-lane SWAR 3×3 box check for 1-based bytes in `1..=125` (bit 7 clear).
#[inline(always)]
#[allow(clippy::inline_always)]
const fn dirty_8_swar(
    xs_p1: u64,
    ys_p1: u64,
    lo_x: u64,
    hi_x_h: u64,
    lo_y: u64,
    hi_y_h: u64,
) -> u64 {
    let in_x = ((xs_p1 | HIGH) - lo_x) & (hi_x_h - xs_p1);
    let in_y = ((ys_p1 | HIGH) - lo_y) & (hi_y_h - ys_p1);
    let in_xy = in_x & in_y & HIGH;
    (in_xy >> 7).wrapping_mul(0x0102_0408_1020_4080) >> 56
}

#[inline(always)]
#[allow(clippy::inline_always)]
unsafe fn fill_32(
    sx: &mut [u64; 4],
    sy: &mut [u64; 4],
    xb: &FastBound,
    yb: &FastBound,
    lxm1: u32,
    lym1: u32,
    rows: &[u64],
    x_arr: &mut [u8; 32],
    y_arr: &mut [u8; 32],
) -> (u32, u32) {
    let (m8, a8) = JUMP_32[7];
    let (mut m, mut rej) = (0_u32, 0_u32);
    for q in 0..8_usize {
        let base = q * 4;
        let mut nib = 0_u64;
        for i in 0..4_usize {
            let bx = ((sx[i] >> 17) as u32) & 0x7FFF_FFFF;
            let by = ((sy[i] >> 17) as u32) & 0x7FFF_FFFF;
            rej |= lxm1.wrapping_sub(bx) | lym1.wrapping_sub(by);
            let x0 = fast_rem_u32(bx, xb.bound as u32, xb.magic) as usize;
            let y0 = fast_rem_u32(by, yb.bound as u32, yb.magic) as usize;
            // SAFETY: `base + i < 32`; `y0 in 0..=height - 3` so `y0 + 1 < height <= rows.len()`.
            unsafe {
                *x_arr.get_unchecked_mut(base + i) = x0 as u8;
                *y_arr.get_unchecked_mut(base + i) = y0 as u8;
                nib |= ((*rows.get_unchecked(y0 + 1) >> x0) & 2) << i;
            }
        }
        m |= ((nib >> 1) as u32) << base;
        for l in sx.iter_mut() {
            *l = l.wrapping_mul(m8).wrapping_add(a8);
        }
        for l in sy.iter_mut() {
            *l = l.wrapping_mul(m8).wrapping_add(a8);
        }
    }
    (m, rej)
}

#[inline(never)]
#[allow(clippy::too_many_lines)]
unsafe fn correct_fill_32(
    rows: &mut [u64],
    width: i32,
    height: i32,
    diff: i32,
    rng: &mut JavaRandom,
) {
    assert!(width > 2 && width <= 64 && height > 2 && rows.len() >= height as usize);
    let (xb, yb) = (FastBound::new(width - 2), FastBound::new(height - 2));
    let (lxm1, lym1) = (xb.limit.wrapping_sub(1), yb.limit.wrapping_sub(1));
    let (m64, a64) = PAIR_JUMP_32[31];
    let max_tries = (width.wrapping_mul(height) + 9) / 10;
    let growing = diff < 0;
    let goal = 0_u64.wrapping_sub(u64::from(growing));
    let xor_m = if growing { 0_u32 } else { u32::MAX };
    let mut remaining = diff.unsigned_abs();
    let (mut tries, mut state) = (0_i32, rng.state());
    let (mut sx, mut sy) = init_4(state);

    while remaining >= 16 {
        let (mut x_arr, mut y_arr) = ([0_u8; 32], [0_u8; 32]);
        let (m, rej) = unsafe {
            fill_32(
                &mut sx, &mut sy, &xb, &yb, lxm1, lym1, rows, &mut x_arr, &mut y_arr,
            )
        };
        if (rej as i32) < 0 {
            let (px, py, next) = pick_cell_slow_bounds(
                rows,
                width - 2,
                height - 2,
                u64::from(growing),
                tries,
                max_tries,
                state,
                rng,
            );
            (state, tries) = (next, 0);
            remaining = unsafe { flip_fast_0(rows, px - 1, py - 1, goal, remaining, growing) };
            if remaining == 0 {
                rng.set_state(state);
                return;
            }
            (sx, sy) = init_4(state);
            continue;
        }
        let mut match_mask = m ^ xor_m;
        let forced0 = (max_tries - tries - 1).max(0) as usize;
        if match_mask == 0 && forced0 >= 32 {
            tries = tries.wrapping_add(32);
            state = state.wrapping_mul(m64).wrapping_add(a64);
            continue;
        }
        let load4 = |a: &[u8; 32]| -> [u64; 4] {
            std::array::from_fn(|k| {
                let mut b = [0_u8; 8];
                b.copy_from_slice(&a[k * 8..k * 8 + 8]);
                u64::from_le_bytes(b).wrapping_add(ONES)
            })
        };
        let (px, py) = (load4(&x_arr), load4(&y_arr));
        let mut lane = 0_usize;
        loop {
            let valid = u32::MAX << lane;
            let forced = lane + (max_tries - tries - 1).max(0) as usize;
            let fbit = if forced < 32 { 1_u32 << forced } else { 0 };
            let next_mask = (match_mask & valid) | fbit;
            if next_mask == 0 {
                tries = tries.wrapping_add((32 - lane) as i32);
                break;
            }
            let hit = next_mask.trailing_zeros() as usize;
            let (hx0, hy0) = (usize::from(x_arr[hit]), usize::from(y_arr[hit]));
            remaining = unsafe { flip_fast_0(rows, hx0, hy0, goal, remaining, growing) };
            (tries, lane) = (0, hit + 1);
            if remaining == 0 {
                let (mul, add) = PAIR_JUMP_32[hit];
                rng.set_state(state.wrapping_mul(mul).wrapping_add(add) & LCG_MASK);
                return;
            }
            if lane >= 32 {
                break;
            }
            let (lo_x, hi_x_h) = (
                (hx0 as u64).wrapping_mul(ONES),
                ((hx0 as u64 + 2).wrapping_mul(ONES)) | HIGH,
            );
            let (lo_y, hi_y_h) = (
                (hy0 as u64).wrapping_mul(ONES),
                ((hy0 as u64 + 2).wrapping_mul(ONES)) | HIGH,
            );
            let d0 = dirty_8_swar(px[0], py[0], lo_x, hi_x_h, lo_y, hi_y_h);
            let d1 = dirty_8_swar(px[1], py[1], lo_x, hi_x_h, lo_y, hi_y_h);
            let d2 = dirty_8_swar(px[2], py[2], lo_x, hi_x_h, lo_y, hi_y_h);
            let d3 = dirty_8_swar(px[3], py[3], lo_x, hi_x_h, lo_y, hi_y_h);
            match_mask |= (d0 | (d1 << 8) | (d2 << 16) | (d3 << 24)) as u32;
        }
        state = state.wrapping_mul(m64).wrapping_add(a64);
    }

    let target2 = u64::from(growing) << 1;
    let [(m1, a1), (m2, a2), ..] = JUMP_32;
    while remaining != 0 {
        let s1 = state.wrapping_mul(m1).wrapping_add(a1);
        let s2 = state.wrapping_mul(m2).wrapping_add(a2);
        let (bx, by) = (
            ((s1 >> 17) as u32) & 0x7FFF_FFFF,
            ((s2 >> 17) as u32) & 0x7FFF_FFFF,
        );
        let (x0, y0);
        if ((lxm1.wrapping_sub(bx) | lym1.wrapping_sub(by)) as i32) < 0 {
            let (px, py, next) = pick_cell_slow_bounds(
                rows,
                width - 2,
                height - 2,
                u64::from(growing),
                tries,
                max_tries,
                state,
                rng,
            );
            (x0, y0, state) = (px - 1, py - 1, next);
        } else {
            x0 = fast_rem_u32(bx, xb.bound as u32, xb.magic) as usize;
            y0 = fast_rem_u32(by, yb.bound as u32, yb.magic) as usize;
            state = s2;
            tries += 1;
            // SAFETY: `y0 < height - 2`, so `y0 + 1 < height <= rows.len()`.
            if ((unsafe { *rows.get_unchecked(y0 + 1) } >> x0) & 2) != target2 && tries < max_tries
            {
                continue;
            }
        }
        tries = 0;
        remaining = unsafe { flip_fast_0(rows, x0, y0, goal, remaining, growing) };
    }
    rng.set_state(state);
}

#[cfg(test)]
#[path = "patch_fill_neon_tests.rs"]
mod tests;
