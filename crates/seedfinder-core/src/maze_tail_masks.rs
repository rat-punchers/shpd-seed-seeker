//! Wall/valid bitmask builders for 128 consecutive random states.

use crate::rng::FastRem31;

pub(crate) const BLOCK_STATES: usize = 128;

#[cfg(target_arch = "aarch64")]
#[path = "maze_tail_neon.rs"]
mod neon;
#[cfg(target_arch = "aarch64")]
pub(crate) use neon::skip_saturated;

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
