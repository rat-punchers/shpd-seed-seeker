//! Exact fill-rate correction for `painter::generate_patch_bits_into`.
//!
//! Each attempt draws two bounded coordinates and stops at the first cell
//! matching `growing`, or once `10 * tries >= width * height`.

use crate::rng::{FastBound, JUMP_32, JavaRandom, fast_rem_u32};

#[cfg(target_arch = "aarch64")]
#[path = "patch_fill_neon.rs"]
mod neon;

#[inline]
#[allow(clippy::cast_possible_truncation)]
const fn lcg_bits31(state: u64) -> u32 {
    ((state >> 17) as u32) & 0x7FFF_FFFF
}

#[inline]
fn coordinate(bits: u32, bound: &FastBound) -> usize {
    // Native FastBound unifies powers of two and remainders. WASM's
    // reciprocal handles remainders only.
    let span = bound.bound.unsigned_abs();
    #[cfg(target_arch = "wasm32")]
    if span.is_power_of_two() {
        return (bits >> (31 - span.trailing_zeros())) as usize + 1;
    }
    fast_rem_u32(bits, span, bound.magic) as usize + 1
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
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

#[inline(always)]
#[allow(clippy::inline_always)]
pub(crate) fn flip(rows: &mut [u64], x: usize, y: usize, remaining: u32, growing: bool) -> u32 {
    let mask = 7_u64 << (x - 1);
    let goal = 0_u64.wrapping_sub(u64::from(growing));
    let window = rows[y - 1..].first_chunk_mut::<3>().expect("interior cell");
    let [above, center, below] = window.map(|row| (row ^ goal) & mask);
    // Three equal-width spans, rotated to disjoint positions even at the
    // right edge. Count every changed cell with a single population count.
    let changes = (above | center.rotate_left(3) | below.rotate_left(6)).count_ones();
    if changes > remaining {
        finish(window, [above, center, below], remaining);
        return 0;
    }
    window[0] ^= above;
    window[1] ^= center;
    window[2] ^= below;
    remaining - changes
}

// A partial window can occur only once, on the last iteration. Its cells
// must be visited in the original row-major order.
#[inline(never)]
fn finish(rows: &mut [u64; 3], candidates: [u64; 3], mut remaining: u32) {
    for (row, mut bits) in rows.iter_mut().zip(candidates) {
        while bits != 0 {
            *row ^= bits & bits.wrapping_neg();
            bits &= bits - 1;
            remaining -= 1;
            if remaining == 0 {
                return;
            }
        }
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
    #[cfg(target_arch = "x86_64")]
    if crate::patch_fill_x86::try_correct_fill_x86(rows, width, height, fill_difference, generator)
    {
        return;
    }
    #[cfg(target_arch = "aarch64")]
    if neon::try_correct_fill_neon(rows, width, height, fill_difference, generator) {
        return;
    }

    let xb = FastBound::new(width - 2);
    let yb = FastBound::new(height - 2);
    let growing = fill_difference < 0;
    let mut remaining = fill_difference.unsigned_abs();
    let target = u64::from(growing);
    let max_tries = (width.wrapping_mul(height) + 9) / 10;
    let mut tries = 0;
    let mut state = generator.state();
    let [(m1, a1), (m2, a2), ..] = JUMP_32;
    while remaining != 0 {
        // Issue both draws independently. High bits above bit 47 cannot
        // propagate downwards and are discarded by lcg_bits31 and set_state.
        let sx = state.wrapping_mul(m1).wrapping_add(a1);
        let sy = state.wrapping_mul(m2).wrapping_add(a2);
        let (bx, by) = (lcg_bits31(sx), lcg_bits31(sy));
        let (x, y);
        if bx >= xb.limit || by >= yb.limit {
            // A rejected x changes which draw feeds y. Replay from the
            // beginning of this pair, retaining the previous failed attempts.
            (x, y, state) =
                pick_cell_slow(rows, &xb, &yb, target, tries, max_tries, state, generator);
        } else {
            x = coordinate(bx, &xb);
            y = coordinate(by, &yb);
            state = sy;
            tries += 1;
            if ((rows[y] >> x) & 1) != target && tries < max_tries {
                continue;
            }
        }
        tries = 0;
        remaining = flip(rows, x, y, remaining, growing);
    }
    generator.set_state(state);
}

#[cfg(test)]
#[path = "patch_fill_tests.rs"]
mod tests;
