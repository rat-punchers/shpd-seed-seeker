//! High-throughput 128-state block stepper for `maze::grow_maze`.
//!
//! Steps 8 parallel LCG lanes with `(M8, A8)`, guards block-wide rejections
//! once (`< 4e-6`), fuses 4-wide NEON `FastRem31`/shift directly into `hit_bits`
//! (and optional `valid_bits`) with zero stack coord buffers, and advances
//! 12..=16 states per lookup via `STEP_LUT`. Used both for the saturated tail
//! (`skip_saturated_maze_tail`) and scarce-valid endgame stretches
//! (`skip_active_maze_fails`).

use crate::maze_tail_masks::{BLOCK_STATES, build_hit_masks};
use crate::rng::{FastBound, FastRem31, JUMP_32, JavaRandom, LCG_MASK, lcg_jump_params};

const MAX_STEP_POS: usize = BLOCK_STATES - 5;
const LUT_BITS: usize = 12;
const LUT_SIZE: usize = 1 << LUT_BITS;
const LUT_MASK: usize = LUT_SIZE - 1;
const LUT_MAX_POS: usize = MAX_STEP_POS + 1 - LUT_BITS; // 112: 112 + 16 == 128.
const LUT_MAX_HITS: i32 = 3;
const MAZE_DIR3_LIMIT: u32 = 2_147_483_646;
const JUMP_8: (u64, u64) = lcg_jump_params(8);

static JUMP_128: [(u64, u64); BLOCK_STATES + 1] = {
    let mut table = [(0_u64, 0_u64); BLOCK_STATES + 1];
    let mut i = 0;
    while i <= BLOCK_STATES {
        table[i] = lcg_jump_params(i as u64);
        i += 1;
    }
    table
};

/// Each entry encodes `(delta_pos << 3) | delta_hits` (`delta_pos in 12..=16`,
/// `delta_hits in 0..=3`) for walking from local offset 0 until `p >= 12`.
#[allow(clippy::cast_possible_truncation)]
static STEP_LUT: [u8; LUT_SIZE] = {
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

#[allow(clippy::cast_sign_loss)]
fn dispatch_step<const CHECK_VALID: bool>(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    remaining: i32,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let xp = (x_bound.bound as u32).is_power_of_two();
    let yp = (y_bound.bound as u32).is_power_of_two();
    let f = match (xp, yp) {
        (true, true) => step_impl::<true, true, CHECK_VALID>,
        (true, false) => step_impl::<true, false, CHECK_VALID>,
        (false, true) => step_impl::<false, true, CHECK_VALID>,
        (false, false) => step_impl::<false, false, CHECK_VALID>,
    };
    f(cols, valid_cols, x_bound, y_bound, remaining, generator)
}

pub(crate) fn skip_saturated_maze_tail(
    cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    remaining: i32,
    generator: &mut JavaRandom,
) {
    let _ = dispatch_step::<false>(cols, cols, x_bound, y_bound, remaining, generator);
}

/// Fast-forwards wall misses and invalid wall hits until either `remaining`
/// failures exhaust (`None`) or a wall cell in `valid_cols` is picked,
/// returning `Some((x, y, new_remaining))` right after drawing `(x, y)`.
pub(crate) fn skip_active_maze_fails(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    remaining: i32,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    dispatch_step::<true>(cols, valid_cols, x_bound, y_bound, remaining, generator)
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
fn fill_block_bits(state: u64, out: &mut [u32; BLOCK_STATES]) {
    let mut lanes = [0_u64; 8];
    for lane in 0..8 {
        let (m, a) = JUMP_32[lane];
        lanes[lane] = state.wrapping_mul(m).wrapping_add(a);
    }
    let (m8, a8) = JUMP_8;
    for chunk in out.chunks_exact_mut(8) {
        for lane in 0..8 {
            chunk[lane] = ((lanes[lane] >> 17) as u32) & 0x7FFF_FFFF;
            lanes[lane] = lanes[lane].wrapping_mul(m8).wrapping_add(a8);
        }
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_sign_loss, clippy::too_many_arguments)]
fn step_block_slow<const CHECK_VALID: bool>(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    mut remaining: i32,
    state: u64,
    generator: &mut JavaRandom,
) -> (Option<(i32, i32)>, i32, u64) {
    generator.set_state(state);
    let mut drawn = 0_usize;
    while remaining > 0 && drawn < BLOCK_STATES {
        let (x, y) = loop {
            let x = generator.next_i32_fast_bound(x_bound);
            let y = generator.next_i32_fast_bound(y_bound);
            drawn += 2;
            if (cols[x as usize] >> y) & 1 != 0 {
                break (x, y);
            }
        };
        if CHECK_VALID && (valid_cols[x as usize] >> y) & 1 != 0 {
            return (Some((x, y)), remaining, generator.state());
        }
        generator.skip_maze_direction_draws();
        drawn += 3;
        remaining -= 1;
    }
    (None, remaining, generator.state())
}

#[allow(
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::many_single_char_names
)]
fn step_impl<const X_POW2: bool, const Y_POW2: bool, const CHECK_VALID: bool>(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    mut remaining: i32,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let (w, h) = (x_bound.bound as u32, y_bound.bound as u32);
    assert!(cols.len() == w as usize && valid_cols.len() == w as usize);
    let (x_shift, y_shift) = (31 - w.trailing_zeros(), 31 - h.trailing_zeros());
    let x_limit = if X_POW2 {
        u32::MAX
    } else {
        (1_u32 << 31) - ((1_u32 << 31) % w)
    };
    let y_limit = if Y_POW2 {
        u32::MAX
    } else {
        (1_u32 << 31) - ((1_u32 << 31) % h)
    };
    let min_limit = x_limit.min(y_limit).min(MAZE_DIR3_LIMIT);
    let (x_rem, y_rem) = (FastRem31::new(w), FastRem31::new(h));
    let mut state = generator.state();
    let mut bits = [0_u32; BLOCK_STATES];

    while remaining > 0 {
        fill_block_bits(state, &mut bits);
        let (hit_bits, valid_bits, max_b) = build_hit_masks::<X_POW2, Y_POW2, CHECK_VALID>(
            cols, valid_cols, &bits, x_shift, y_shift, x_rem, y_rem,
        );
        if max_b >= min_limit {
            let (found, rem, next_state) = step_block_slow::<CHECK_VALID>(
                cols, valid_cols, x_bound, y_bound, remaining, state, generator,
            );
            remaining = rem;
            state = next_state;
            if let Some((x, y)) = found {
                return Some((x, y, remaining));
            }
            continue;
        }
        let mut pos = 0_usize;
        if !CHECK_VALID || valid_bits == 0 {
            while remaining >= LUT_MAX_HITS && pos <= LUT_MAX_POS {
                let entry = STEP_LUT[((hit_bits >> pos) as usize) & LUT_MASK];
                pos += usize::from(entry >> 3);
                remaining -= i32::from(entry & 7);
            }
            while remaining > 0 && pos <= MAX_STEP_POS {
                let hit = ((hit_bits >> pos) & 1) as i32;
                pos += 2 + (hit as usize) * 3;
                remaining -= hit;
            }
        } else {
            while remaining > 0 && pos <= MAX_STEP_POS {
                if remaining >= LUT_MAX_HITS
                    && pos <= LUT_MAX_POS
                    && (((valid_bits >> pos) as usize) & LUT_MASK) == 0
                {
                    let entry = STEP_LUT[((hit_bits >> pos) as usize) & LUT_MASK];
                    pos += usize::from(entry >> 3);
                    remaining -= i32::from(entry & 7);
                    continue;
                }
                if ((valid_bits >> pos) & 1) != 0 {
                    let (bx, by) = (bits[pos], bits[pos + 1]);
                    let x = if X_POW2 { bx >> x_shift } else { x_rem.rem(bx) } as i32;
                    let y = if Y_POW2 { by >> y_shift } else { y_rem.rem(by) } as i32;
                    let (m, a) = JUMP_128[pos + 2];
                    generator.set_state(state.wrapping_mul(m).wrapping_add(a) & LCG_MASK);
                    return Some((x, y, remaining));
                }
                let hit = ((hit_bits >> pos) & 1) as i32;
                pos += 2 + (hit as usize) * 3;
                remaining -= hit;
            }
        }
        let (m, a) = JUMP_128[pos];
        state = state.wrapping_mul(m).wrapping_add(a) & LCG_MASK;
    }
    generator.set_state(state);
    None
}
