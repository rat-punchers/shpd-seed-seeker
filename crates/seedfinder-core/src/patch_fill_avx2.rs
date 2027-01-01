//! Draw four coordinate pairs together, then visit them in order. Applying
//! each flip before the next center test handles overlapping 3×3 windows
//! without a gather or a second pass over the remaining candidates.

#![allow(unsafe_code, clippy::similar_names)]

use std::arch::x86_64::{
    _mm_cvtsi32_si128, _mm256_cmpgt_epi32, _mm256_movemask_epi8, _mm256_mul_epu32, _mm256_or_si256,
    _mm256_set1_epi32, _mm256_set1_epi64x, _mm256_slli_epi64, _mm256_srl_epi64, _mm256_srli_epi32,
    _mm256_srli_epi64, _mm256_srlv_epi32, _mm256_storeu_si256, _mm256_sub_epi32,
};

use crate::patch_fill::{flip, pick_cell_slow_bounds};
use crate::rng::lanes::{advance_lanes, initial_lanes};
use crate::rng::{JUMP_32, JavaRandom, SmallBound31};

#[target_feature(enable = "avx2,popcnt,bmi2")]
#[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
pub(crate) fn correct_fill_avx2(
    rows: &mut [u64],
    width: i32,
    height: i32,
    diff: i32,
    generator: &mut JavaRandom,
) {
    let xb = SmallBound31::new((width - 2).unsigned_abs());
    let yb = SmallBound31::new((height - 2).unsigned_abs());
    // Any possible rejection restarts this block on the scalar path. An
    // overly tight common limit only makes that very rare path more likely.
    let limit = _mm256_set1_epi32((xb.limit.min(yb.limit).min(1 << 31) - 1) as i32);
    let xr = _mm256_set1_epi64x(i64::from(xb.rem.recip));
    let yr = _mm256_set1_epi64x(i64::from(yb.rem.recip));
    let xd = _mm256_set1_epi64x(i64::from(xb.rem.divisor));
    let yd = _mm256_set1_epi64x(i64::from(yb.rem.divisor));
    let sx = _mm_cvtsi32_si128(xb.rem.shift as i32);
    let sy = _mm_cvtsi32_si128(yb.rem.shift as i32);
    // A power-of-two axis has a zero reciprocal, so its quotient is
    // zero and only the Java high-bit shift contributes to the result.
    let shift = |axis: SmallBound31| {
        if axis.rem.divisor.is_power_of_two() {
            i64::from(axis.pow2_shift)
        } else {
            0
        }
    };
    let shifts = _mm256_set1_epi64x(shift(xb) | (shift(yb) << 32));
    let max_tries = (width * height + 9) / 10;
    let mut tries = 0;
    let growing = diff < 0;
    let mut remaining = diff.unsigned_abs();
    let mut state = generator.state();
    let (mut low, mut high) = initial_lanes(state);
    let (mul8, add8) = JUMP_32[7];
    while remaining != 0 {
        let bits = _mm256_srli_epi32::<1>(high);
        if _mm256_movemask_epi8(_mm256_cmpgt_epi32(bits, limit)) != 0 {
            let (x, y, next) = pick_cell_slow_bounds(
                rows,
                width - 2,
                height - 2,
                u64::from(growing),
                tries,
                max_tries,
                state,
                generator,
            );
            state = next;
            tries = 0;
            remaining = flip(rows, x, y, remaining, growing);
            (low, high) = initial_lanes(state);
            continue;
        }
        // Even 32-bit lanes hold X and odd lanes hold Y. Both products
        // fit in 31 bits, so they can share a packed subtraction.
        let qx = _mm256_srl_epi64(_mm256_mul_epu32(bits, xr), sx);
        let qy = _mm256_srl_epi64(_mm256_mul_epu32(_mm256_srli_epi64::<32>(bits), yr), sy);
        let products = _mm256_or_si256(
            _mm256_mul_epu32(qx, xd),
            _mm256_slli_epi64::<32>(_mm256_mul_epu32(qy, yd)),
        );
        let pairs = _mm256_sub_epi32(_mm256_srlv_epi32(bits, shifts), products);
        advance_lanes(&mut low, &mut high);
        let mut picks = [0_u64; 4];
        // SAFETY: the four pairs occupy exactly 32 bytes.
        unsafe { _mm256_storeu_si256(picks.as_mut_ptr().cast(), pairs) };
        for (i, pair) in picks.into_iter().enumerate() {
            let x = 1 + pair as u32 as usize;
            let y = 1 + (pair >> 32) as usize;
            tries += 1;
            if (rows[y] >> x) & 1 != u64::from(growing) && tries < max_tries {
                continue;
            }
            tries = 0;
            remaining = flip(rows, x, y, remaining, growing);
            if remaining == 0 {
                // Commit only the draws through the selected pair.
                let (mul, add) = JUMP_32[2 * i + 1];
                generator.set_state(state.wrapping_mul(mul).wrapping_add(add));
                return;
            }
        }
        state = state.wrapping_mul(mul8).wrapping_add(add8);
    }
    generator.set_state(state);
}
