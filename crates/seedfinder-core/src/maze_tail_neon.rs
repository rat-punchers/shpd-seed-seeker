//! `aarch64` NEON 128-state block stepper for `maze::grow_maze` up to 32×32.

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::similar_names
)]

use std::arch::aarch64::{
    uint8x16_t, uint8x16x4_t, uint32x4_t, vaddq_u32, vandq_u8, vcombine_u64, vcreate_u64,
    vdupq_n_s32, vdupq_n_u8, vdupq_n_u32, veorq_u8, vextq_u8, vgetq_lane_u64, vld1q_u8,
    vld1q_u8_x4, vmaxq_u32, vmaxvq_u32, vmlaq_u8, vmlsq_u32, vpaddq_u8, vqdmulhq_s32, vqtbl4q_u8,
    vqtbx4q_u8, vreinterpretq_s8_u8, vreinterpretq_s32_u32, vreinterpretq_u8_u16,
    vreinterpretq_u16_u32, vreinterpretq_u32_s32, vreinterpretq_u32_u64, vreinterpretq_u64_u8,
    vshlq_u8, vshlq_u32, vshrq_n_u8, vshrq_n_u32, vsliq_n_u8, vtstq_u8, vuzp1q_u8, vuzp1q_u16,
    vuzp2q_u32,
};

use crate::maze_tail::{
    JUMP_128, LUT_MASK, LUT_MAX_HITS, LUT_MAX_POS, MAX_STEP_POS, MAZE_DIR3_LIMIT, STEP_LUT,
    SaturatedCursor, step_block_slow, walk_failures,
};
use crate::rng::{FastBound, JUMP_32, JavaRandom, LCG_MASK, SmallBound31};

const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];

pub(crate) type MazeGrid<'a> = (&'a [u64], &'a [u64], &'a FastBound, &'a FastBound);

#[derive(Clone, Copy)]
struct WallTable {
    lo: uint8x16x4_t,
    hi: uint8x16x4_t,
    mode: u8, // 0: 4B single (w<=16), 1: 3B single (w<=21, h<=24), 2: 4B dual (w<=32, h<=32)
}

#[target_feature(enable = "neon")]
unsafe fn load_table(cols: &[u64], mask: Option<&[u64]>, mode: u8) -> WallTable {
    let (mut lo_buf, mut hi_buf) = ([0_u8; 64], [0_u8; 64]);
    for (i, &c) in cols.iter().enumerate() {
        let b = (mask.map_or(c, |m| c & m[i])).to_le_bytes();
        if mode == 1 {
            lo_buf[i * 3..i * 3 + 3].copy_from_slice(&b[..3]);
        } else if i < 16 {
            lo_buf[i * 4..i * 4 + 4].copy_from_slice(&b[..4]);
        } else {
            hi_buf[(i - 16) * 4..(i - 15) * 4].copy_from_slice(&b[..4]);
        }
    }
    // SAFETY: `lo_buf` and `hi_buf` are 64 bytes (`uint8x16x4_t`).
    let (lo, hi) = unsafe { (vld1q_u8_x4(lo_buf.as_ptr()), vld1q_u8_x4(hi_buf.as_ptr())) };
    WallTable { lo, hi, mode }
}

pub(crate) fn skip_saturated(
    g: MazeGrid<'_>,
    rem: i32,
    active: bool,
    rng: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let run = [dispatch::<false>, dispatch::<true>][usize::from(active)];
    // SAFETY: NEON is baseline on AArch64; caller guarantees `w <= 32 && h <= 32`.
    unsafe { run(g, rem, rng) }
}

#[target_feature(enable = "neon")]
unsafe fn dispatch<const ACTIVE: bool>(
    g: MazeGrid<'_>,
    rem: i32,
    rng: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let (w, h) = (g.2.bound as u32, g.3.bound as u32);
    let bounds = (SmallBound31::new(w), SmallBound31::new(h));
    let mode = u8::from(w > 16) * (1 + u8::from(w > 21 || h > 24));
    let walls = unsafe { load_table(g.0, None, mode) };
    let mut valid = walls;
    if ACTIVE {
        valid = unsafe { load_table(g.0, Some(g.1), mode) };
    }
    let t = (&walls, &valid);
    match (w.is_power_of_two(), h.is_power_of_two(), w == h) {
        (false, false, true) => step::<ACTIVE, false, false, true>(g, t, bounds, rem, rng),
        (false, false, false) => step::<ACTIVE, false, false, false>(g, t, bounds, rem, rng),
        (false, true, _) => step::<ACTIVE, false, true, false>(g, t, bounds, rem, rng),
        (true, false, _) => step::<ACTIVE, true, false, false>(g, t, bounds, rem, rng),
        (true, true, true) => step::<ACTIVE, true, true, true>(g, t, bounds, rem, rng),
        (true, true, false) => step::<ACTIVE, true, true, false>(g, t, bounds, rem, rng),
    }
}

#[inline]
fn init_aligned(state: u64) -> [u64; 8] {
    let sh = state << 16;
    std::array::from_fn(|i| {
        sh.wrapping_mul(JUMP_32[i].0)
            .wrapping_add(JUMP_32[i].1 << 16)
    })
}

#[inline]
#[target_feature(enable = "neon")]
fn pack4(l: &[u64; 8], o: usize) -> uint32x4_t {
    let p0 = vreinterpretq_u32_u64(vcombine_u64(vcreate_u64(l[o]), vcreate_u64(l[o + 1])));
    let p1 = vreinterpretq_u32_u64(vcombine_u64(vcreate_u64(l[o + 2]), vcreate_u64(l[o + 3])));
    vshrq_n_u32::<1>(vuzp2q_u32(p0, p1))
}

#[inline]
#[target_feature(enable = "neon")]
fn next_16<const ADVANCE: bool>(lanes: &mut [u64; 8]) -> [uint32x4_t; 4] {
    let (m8, a8_sh) = (JUMP_32[7].0, JUMP_32[7].1 << 16);
    let adv = |ls: &mut [u64; 8]| {
        for l in ls {
            *l = l.wrapping_mul(m8).wrapping_add(a8_sh);
        }
    };
    let (s0, s1) = (pack4(lanes, 0), pack4(lanes, 4));
    adv(lanes);
    let (s2, s3) = (pack4(lanes, 0), pack4(lanes, 4));
    if ADVANCE {
        adv(lanes);
    }
    [s0, s1, s2, s3]
}

#[inline]
#[target_feature(enable = "neon")]
fn coords<const POW2: bool>(states: [uint32x4_t; 4], bound: SmallBound31) -> uint8x16_t {
    let rem = bound.rem;
    let [a, b, c, d] = states.map(|bits| {
        let v = if POW2 {
            vshlq_u32(bits, vdupq_n_s32(-(bound.pow2_shift as i32)))
        } else {
            let mul = vdupq_n_s32((rem.recip - (1 << 31)) as i32);
            let p = vreinterpretq_u32_s32(vqdmulhq_s32(vreinterpretq_s32_u32(bits), mul));
            let q = vshlq_u32(vaddq_u32(bits, p), vdupq_n_s32(31 - rem.shift as i32));
            vmlsq_u32(bits, q, vdupq_n_u32(rem.divisor))
        };
        vreinterpretq_u16_u32(v)
    });
    let (lo, hi) = (
        vreinterpretq_u8_u16(vuzp1q_u16(a, b)),
        vreinterpretq_u8_u16(vuzp1q_u16(c, d)),
    );
    vuzp1q_u8(lo, hi)
}

#[inline]
#[target_feature(enable = "neon")]
fn eval_chunk<const ACTIVE: bool>(
    (walls, valid): (&WallTable, &WallTable),
    x: uint8x16_t,
    y: uint8x16_t,
    weights: uint8x16_t,
) -> (uint8x16_t, uint8x16_t) {
    let yb = vshrq_n_u8::<3>(y);
    let idx = if walls.mode == 1 {
        vmlaq_u8(yb, x, vdupq_n_u8(3))
    } else {
        vsliq_n_u8::<2>(yb, x)
    };
    let one = vdupq_n_u8(1);
    let bit = vshlq_u8(one, vreinterpretq_s8_u8(vandq_u8(y, vdupq_n_u8(7))));
    let lookup = |t: &WallTable| {
        let b0 = vqtbl4q_u8(t.lo, idx);
        let b = if t.mode == 2 {
            vqtbx4q_u8(b0, t.hi, veorq_u8(idx, vdupq_n_u8(64)))
        } else {
            b0
        };
        vandq_u8(vtstq_u8(b, bit), weights)
    };
    let hw = lookup(walls);
    (hw, if ACTIVE { lookup(valid) } else { hw })
}

#[inline]
#[target_feature(enable = "neon")]
fn pack_128(w: [uint8x16_t; 8]) -> u128 {
    let q0 = vpaddq_u8(vpaddq_u8(w[0], w[1]), vpaddq_u8(w[2], w[3]));
    let q1 = vpaddq_u8(vpaddq_u8(w[4], w[5]), vpaddq_u8(w[6], w[7]));
    let r = vreinterpretq_u64_u8(vpaddq_u8(q0, q1));
    u128::from(vgetq_lane_u64::<0>(r)) | (u128::from(vgetq_lane_u64::<1>(r)) << 64)
}

#[inline]
fn advance_active(
    grid: MazeGrid<'_>,
    hb: u128,
    vb: u128,
    rem: &mut i32,
    state: &mut u64,
    rng: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let end = if vb == 0 {
        walk_failures(hb, rem)
    } else {
        let (mut pos, mask) = (0_usize, LUT_MASK);
        while *rem > 0 && pos <= MAX_STEP_POS {
            if *rem >= LUT_MAX_HITS && pos <= LUT_MAX_POS && (((vb >> pos) as usize) & mask) == 0 {
                let entry = STEP_LUT[((hb >> pos) as usize) & mask];
                pos += usize::from(entry >> 3);
                *rem -= i32::from(entry & 7);
                continue;
            }
            if ((vb >> pos) & 1) != 0 {
                let (mul, add) = JUMP_128[pos];
                rng.set_state(state.wrapping_mul(mul).wrapping_add(add) & LCG_MASK);
                let cx = rng.next_i32_fast_bound(grid.2);
                return Some((cx, rng.next_i32_fast_bound(grid.3), *rem));
            }
            let hit = (hb >> pos) & 1;
            pos += 2 + (hit as usize) * 3;
            *rem -= hit as i32;
        }
        pos
    };
    let (mul, add) = JUMP_128[end];
    *state = state.wrapping_mul(mul).wrapping_add(add) & LCG_MASK;
    None
}

#[inline]
#[target_feature(enable = "neon")]
fn max4(s: [uint32x4_t; 4]) -> uint32x4_t {
    vmaxq_u32(vmaxq_u32(s[0], s[1]), vmaxq_u32(s[2], s[3]))
}

#[target_feature(enable = "neon")]
fn step<const ACTIVE: bool, const XP: bool, const YP: bool, const SQUARE: bool>(
    g: MazeGrid<'_>,
    tables: (&WallTable, &WallTable),
    (bx, by): (SmallBound31, SmallBound31),
    mut rem: i32,
    rng: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let limit = bx.limit.min(by.limit).min(MAZE_DIR3_LIMIT);
    // SAFETY: `WEIGHTS` has 16 bytes.
    let weights = unsafe { vld1q_u8(WEIGHTS.as_ptr()) };
    let (mut state, mut cursor) = (rng.state(), SaturatedCursor::new(rng.state()));
    let mut lanes = init_aligned(state);
    while rem > 0 {
        let s0 = next_16::<true>(&mut lanes);
        let mut v_max = max4(s0);
        let mut x_prev = coords::<XP>(s0, bx);
        let mut y_prev = if SQUARE { x_prev } else { coords::<YP>(s0, by) };
        let (mut hw, mut vw) = ([vdupq_n_u8(0); 8], [vdupq_n_u8(0); 8]);
        for c in 1..7_usize {
            let sc = next_16::<true>(&mut lanes);
            v_max = vmaxq_u32(v_max, max4(sc));
            let x = coords::<XP>(sc, bx);
            let y = if SQUARE { x } else { coords::<YP>(sc, by) };
            (hw[c - 1], vw[c - 1]) =
                eval_chunk::<ACTIVE>(tables, x_prev, vextq_u8::<1>(y_prev, y), weights);
            (x_prev, y_prev) = (x, y);
        }
        let s7 = next_16::<false>(&mut lanes);
        v_max = vmaxq_u32(v_max, max4(s7));
        let x7 = coords::<XP>(s7, bx);
        let y7 = if SQUARE { x7 } else { coords::<YP>(s7, by) };
        (hw[6], vw[6]) = eval_chunk::<ACTIVE>(tables, x_prev, vextq_u8::<1>(y_prev, y7), weights);
        (hw[7], vw[7]) =
            eval_chunk::<ACTIVE>(tables, x7, vextq_u8::<1>(y7, vdupq_n_u8(0)), weights);

        if vmaxvq_u32(v_max) >= limit {
            let cur = if ACTIVE { state } else { cursor.state() };
            let (found, r, next) = step_block_slow(g.0, g.1, g.2, g.3, rem, ACTIVE, cur, rng);
            (rem, state, cursor, lanes) = (r, next, SaturatedCursor::new(next), init_aligned(next));
            if let Some((x, y)) = found {
                return Some((x, y, rem));
            }
            continue;
        }
        let hit_bits = pack_128(hw);
        if !ACTIVE {
            cursor.advance(hit_bits, &mut rem);
            continue;
        }
        let valid_bits = pack_128(vw) & ((1_u128 << 124) - 1);
        if let Some(hit) = advance_active(g, hit_bits, valid_bits, &mut rem, &mut state, rng) {
            return Some(hit);
        }
        lanes = init_aligned(state);
    }
    rng.set_state(if ACTIVE { state } else { cursor.state() });
    None
}

#[cfg(test)]
#[path = "maze_tail_neon_tests.rs"]
mod tests;
