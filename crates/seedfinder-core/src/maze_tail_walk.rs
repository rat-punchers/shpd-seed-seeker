//! Walk a block of failed attempts. A miss uses two draws and a hit uses five.
//! Each 10-bit window can therefore start at offsets 0..=4 and contain at
//! most two hits. Packing all five transitions in a word makes the table
//! loads independent. Only selecting the byte needs the preceding result.

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
use super::JUMP_128;
use super::{LUT_BITS, LUT_MASK, LUT_MAX_HITS, LUT_MAX_POS, LUT_SIZE, MAX_STEP_POS};
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
use crate::rng::LCG_MASK;

const WINDOW: usize = 10;
const WINDOWS: usize = 12;
const SIZE: usize = 1 << WINDOW;
static TRANSITIONS: [u64; SIZE] = {
    let mut entries = [0; SIZE];
    let mut bits = 0;
    while bits < SIZE {
        let mut start = 0;
        while start <= 4 {
            let mut pos = start;
            let mut hits = 0;
            while pos < WINDOW {
                let hit = (bits >> pos) & 1;
                hits += hit;
                pos += 2 + 3 * hit;
            }
            // Store the next offset already scaled to a shift count.
            let transition = ((pos - WINDOW) << 3) | hits;
            entries[bits] |= (transition as u64) << (8 * start);
            start += 1;
        }
        bits += 1;
    }
    entries
};

/// SIMD kernels draw 128 states at once but keep the final eight for the
/// next block. Because each attempt ends at most four states past its
/// window, a fixed stride of 120 can advance the generator independently
/// of the wall walk. Only the start offset depends on the previous walk.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[derive(Clone, Copy)]
pub(crate) struct SaturatedCursor {
    base: u64,
    start: usize,
}

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
impl SaturatedCursor {
    #[inline]
    pub(crate) const fn new(base: u64) -> Self {
        Self { base, start: 0 }
    }

    /// Reconstruct the precise RNG state only on exit or a Java rejection.
    #[inline]
    pub(crate) fn state(self) -> u64 {
        let (m, a) = JUMP_128[self.start];
        self.base.wrapping_mul(m).wrapping_add(a) & LCG_MASK
    }

    #[inline(always)]
    #[allow(clippy::inline_always)]
    pub(crate) fn advance(&mut self, bits: u128, remaining: &mut i32) {
        const STRIDE: usize = WINDOW * WINDOWS;
        let pos = walk_from(bits, self.start, remaining);
        if *remaining == 0 {
            self.start = pos;
        } else {
            let (m, a) = JUMP_128[STRIDE];
            self.base = self.base.wrapping_mul(m).wrapping_add(a) & LCG_MASK;
            self.start = pos - STRIDE;
        }
    }
}

#[inline]
pub(crate) fn walk_failures(bits: u128, remaining: &mut i32) -> usize {
    walk_from(bits, 0, remaining)
}

#[inline(always)]
#[allow(clippy::cast_possible_truncation, clippy::inline_always)]
fn walk_from(bits: u128, start: usize, remaining: &mut i32) -> usize {
    // 24 hits require at least 120 states, so we cannot finish before
    // crossing the last window. Leave 4 extra states for the last hit.
    if *remaining >= 24 {
        debug_assert!(start <= 4);
        let mut next = (start as u64) << 3;
        let mut hits = 0;
        for i in 0..WINDOWS {
            let entry = TRANSITIONS[((bits >> (i * WINDOW)) as usize) & (SIZE - 1)];
            next = entry >> (next & 0x38);
            hits += (next & 7) as i32;
        }
        *remaining -= hits;
        return WINDOWS * WINDOW + ((next as usize >> 3) & 7);
    }
    finish_block(bits, start, remaining)
}

// The partial-block path only handles the last few attempts.
#[allow(clippy::cast_possible_truncation)]
fn finish_block(bits: u128, mut pos: usize, remaining: &mut i32) -> usize {
    while *remaining >= LUT_MAX_HITS && pos <= LUT_MAX_POS {
        let entry = STEP_LUT[((bits >> pos) as usize) & LUT_MASK];
        pos += usize::from(entry >> 3);
        *remaining -= i32::from(entry & 7);
    }
    while *remaining > 0 && pos <= MAX_STEP_POS {
        let hit = (bits >> pos) & 1;
        pos += 2 + (hit as usize) * 3;
        *remaining -= hit as i32;
    }
    pos
}

/// Each entry encodes `(delta_pos << 3) | delta_hits` (`delta_pos in 12..=16`,
/// `delta_hits in 0..=3`) for walking from local offset 0 until `p >= 12`.
#[allow(clippy::cast_possible_truncation)]
pub(crate) static STEP_LUT: [u8; LUT_SIZE] = {
    let mut table = [0_u8; LUT_SIZE];
    let mut mask = 0_usize;
    while mask < LUT_SIZE {
        let mut p = 0_usize;
        let mut hits = 0_usize;
        while p < LUT_BITS {
            let hit = (mask >> p) & 1;
            hits += hit;
            p += 2 + hit * 3;
        }
        table[mask] = ((p as u8) << 3) | (hits as u8);
        mask += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maze::walled_border_cols;
    use crate::maze_tail::skip_saturated_maze_tail;
    use crate::rng::{FastBound, JavaRandom};

    #[test]
    fn window_carry_and_terminal_hits_preserve_draw_count() {
        let alternating = u128::MAX / 3;
        for mut bits in [0, u128::MAX, alternating, !alternating, 0x93c2_4bb6_2157] {
            for _ in 0..16 {
                for limit in [1, 2, 3, 22, 23, 24, 25, 64] {
                    let mut left = limit;
                    let end = walk_failures(bits, &mut left);
                    let mut consumed = 0;
                    let mut expected = limit;
                    while consumed < end && expected != 0 {
                        if bits & (1 << consumed) == 0 {
                            consumed += 2;
                        } else {
                            consumed += 5;
                            expected -= 1;
                        }
                    }
                    assert_eq!((consumed, expected), (end, left));
                    assert!(left == 0 || (120..=128).contains(&end));
                }
                bits = bits.rotate_left(7);
            }
        }
    }

    #[test]
    fn rejection_after_overlap_restarts_at_the_exact_draw() {
        // Force the Java rejection guard on either side of a block boundary.
        // The previous block may have run zero to four states into this one.
        let cols = walled_border_cols(17, 19);
        let (xb, yb) = (FastBound::new(17), FastBound::new(19));
        for draw in [121, 129, 130, 242, 249, 250, 600] {
            let mut state = (0x7fff_ffff_u64 << 17) | 0x1234;
            for _ in 0..draw {
                state =
                    state.wrapping_sub(11).wrapping_mul(0xdfe0_5bcb_1365) & crate::rng::LCG_MASK;
            }
            let mut exact = JavaRandom::from_raw_state(state);
            let mut actual = exact.clone();
            skip_saturated_maze_tail(&cols, &xb, &yb, 200, &mut actual);
            for _ in 0..200 {
                loop {
                    let x = usize::try_from(exact.next_i32_fast_bound(&xb)).unwrap();
                    let y = exact.next_i32_fast_bound(&yb);
                    if cols[x] & (1 << y) != 0 {
                        break;
                    }
                }
                exact.skip_maze_direction_draws();
            }
            assert_eq!(actual, exact, "rejection at draw {draw}");
        }
    }

    #[test]
    fn packed_wall_lookup_handles_full_table_and_fallback_dimensions() {
        for (width, height) in [(16, 32), (21, 24), (22, 24), (21, 25)] {
            let mut cols = walled_border_cols(width, height);
            let mut rng = JavaRandom::new(18);
            for col in &mut cols {
                *col |= rng.next_i64().cast_unsigned();
            }
            let xb = FastBound::new(width);
            let yb = FastBound::new(height);
            let mut actual = rng.clone();
            skip_saturated_maze_tail(&cols, &xb, &yb, 2_500, &mut actual);
            for _ in 0..2_500 {
                loop {
                    let x = usize::try_from(rng.next_i32_fast_bound(&xb)).unwrap();
                    let y = rng.next_i32_fast_bound(&yb);
                    if cols[x] & (1 << y) != 0 {
                        break;
                    }
                }
                rng.skip_maze_direction_draws();
            }
            assert_eq!(actual, rng, "{width}x{height}");
        }
    }
}
