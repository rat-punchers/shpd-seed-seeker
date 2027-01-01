//! Saturated mazes up to 21×24 fit a single NEON four-register byte table.
//! Test sixteen candidate starts together without extracting coordinates or
//! performing an indexed scalar load for each lane.

#![allow(unsafe_code)]

use std::arch::aarch64::{
    uint8x16_t, uint8x16x4_t, uint32x4_t, vaddq_u32, vaddvq_u16, vandq_u8, vdupq_n_s32, vdupq_n_u8,
    vdupq_n_u32, vextq_u8, vld1q_u8, vld1q_u8_x4, vld1q_u32, vmaxq_u32, vmaxvq_u32, vmlaq_u8,
    vmlsq_u32, vqdmulhq_s32, vqtbl4q_u8, vreinterpretq_s8_u8, vreinterpretq_s32_u32,
    vreinterpretq_u8_u16, vreinterpretq_u16_u8, vreinterpretq_u16_u32, vreinterpretq_u32_s32,
    vshlq_u8, vshlq_u32, vshrq_n_u8, vtstq_u8, vuzp1q_u8, vuzp1q_u16, vzip1q_u8,
};

use super::BLOCK_STATES;
use crate::maze_tail::{
    MAZE_DIR3_LIMIT, SaturatedCursor, fill_block_bits, initial_lanes, step_block_slow,
};
use crate::rng::{FastBound, JavaRandom, SmallBound31};

#[allow(clippy::cast_sign_loss)]
pub(crate) fn skip_saturated(
    cols: &[u64],
    xb: &FastBound,
    yb: &FastBound,
    remaining: i32,
    generator: &mut JavaRandom,
) {
    let mut table = [0_u8; 64];
    for (dst, col) in table.as_chunks_mut::<3>().0.iter_mut().zip(cols) {
        dst.copy_from_slice(&col.to_le_bytes()[..3]);
    }
    // SAFETY: NEON is baseline on AArch64. The lookup table contains 64 bytes.
    unsafe {
        let packed = vld1q_u8_x4(table.as_ptr());
        let step = match (
            (xb.bound as u32).is_power_of_two(),
            (yb.bound as u32).is_power_of_two(),
        ) {
            (false, false) if xb.bound == yb.bound => step::<false, false, true>,
            (false, false) => step::<false, false, false>,
            (false, true) => step::<false, true, false>,
            (true, false) => step::<true, false, false>,
            (true, true) => step::<true, true, false>,
        };
        step(cols, packed, xb, yb, remaining, generator);
    }
}

#[target_feature(enable = "neon")]
#[inline]
#[allow(clippy::cast_possible_wrap)]
fn coordinate<const POW2: bool>(bits: uint32x4_t, bound: SmallBound31) -> uint32x4_t {
    if POW2 {
        return vshlq_u32(bits, vdupq_n_s32(-(bound.pow2_shift as i32)));
    }
    // FastRem31's reciprocal is in [2^31, 2^32). SQDMULH computes
    // floor(bits * (recip - 2^31) / 2^31) in four lanes. Adding bits
    // restores the high reciprocal bit. This sum fits u32 for 31-bit inputs.
    let rem = bound.rem;
    let partial = vqdmulhq_s32(
        vreinterpretq_s32_u32(bits),
        vdupq_n_s32((rem.recip - (1 << 31)) as i32),
    );
    let high = vaddq_u32(bits, vreinterpretq_u32_s32(partial));
    let quotient = vshlq_u32(high, vdupq_n_s32(31 - rem.shift as i32));
    vmlsq_u32(bits, quotient, vdupq_n_u32(rem.divisor))
}

#[target_feature(enable = "neon")]
#[inline]
fn coordinates<const POW2: bool>(states: [uint32x4_t; 4], bound: SmallBound31) -> uint8x16_t {
    let [a, b, c, d] = states.map(|v| vreinterpretq_u16_u32(coordinate::<POW2>(v, bound)));
    vuzp1q_u8(
        vreinterpretq_u8_u16(vuzp1q_u16(a, b)),
        vreinterpretq_u8_u16(vuzp1q_u16(c, d)),
    )
}

#[target_feature(enable = "neon")]
#[inline]
fn wall_bits(cols: uint8x16x4_t, x: uint8x16_t, y: uint8x16_t) -> u16 {
    const WEIGHTS: [u8; 16] = [1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 32, 32, 64, 64, 128, 128];
    let index = vmlaq_u8(vshrq_n_u8::<3>(y), x, vdupq_n_u8(3));
    let byte = vqtbl4q_u8(cols, index);
    let shift = vreinterpretq_s8_u8(vandq_u8(y, vdupq_n_u8(7)));
    let hits = vtstq_u8(byte, vshlq_u8(vdupq_n_u8(1), shift));
    // Interleave the low and high halves so a single horizontal add packs
    // the first eight results into the low byte and the rest into the high.
    let paired = vzip1q_u8(hits, vextq_u8::<8>(hits, hits));
    // SAFETY: WEIGHTS contains 16 bytes.
    let weighted = vandq_u8(paired, unsafe { vld1q_u8(WEIGHTS.as_ptr()) });
    vaddvq_u16(vreinterpretq_u16_u8(weighted))
}

#[target_feature(enable = "neon")]
#[allow(clippy::cast_sign_loss)]
unsafe fn step<const XP: bool, const YP: bool, const SQUARE: bool>(
    cols: &[u64],
    table: uint8x16x4_t,
    xb: &FastBound,
    yb: &FastBound,
    mut remaining: i32,
    generator: &mut JavaRandom,
) {
    let bx = SmallBound31::new(xb.bound as u32);
    let by = SmallBound31::new(yb.bound as u32);
    let limit = bx.limit.min(by.limit).min(MAZE_DIR3_LIMIT);
    let mut cursor = SaturatedCursor::new(generator.state());
    let mut lanes = initial_lanes(generator.state());
    let mut bits = [0_u32; BLOCK_STATES];
    while remaining > 0 {
        fill_block_bits(&mut lanes, &mut bits);
        let mut hit_bits = 0_u128;
        let mut max = vdupq_n_u32(0);
        let mut next_y = vdupq_n_u8(0);
        for chunk in bits.as_chunks::<16>().0.iter().rev() {
            let values = chunk.as_chunks::<4>().0;
            let states = std::array::from_fn(|i| {
                // SAFETY: each chunk contains four complete groups of four states.
                unsafe { vld1q_u32(values[i].as_ptr()) }
            });
            let first = vmaxq_u32(states[0], states[1]);
            let second = vmaxq_u32(states[2], states[3]);
            max = vmaxq_u32(max, vmaxq_u32(first, second));
            let x = coordinates::<XP>(states, bx);
            let y = if SQUARE {
                x
            } else {
                coordinates::<YP>(states, by)
            };
            // Start i uses states i and i+1. The last four possible starts
            // are never read, so zero is a safe sentinel for the last group.
            let hit = wall_bits(table, x, vextq_u8::<1>(y, next_y));
            next_y = y;
            hit_bits = (hit_bits << 16) | u128::from(hit);
        }
        if vmaxvq_u32(max) >= limit {
            let (_, rem, state) = step_block_slow(
                cols,
                cols,
                xb,
                yb,
                remaining,
                false,
                cursor.state(),
                generator,
            );
            remaining = rem;
            cursor = SaturatedCursor::new(state);
            lanes = initial_lanes(state);
        } else {
            cursor.advance(hit_bits, &mut remaining);
        }
    }
    generator.set_state(cursor.state());
}
