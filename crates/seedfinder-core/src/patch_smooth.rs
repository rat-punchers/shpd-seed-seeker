//! Packed terrain patches for `RegularPainter`. The first cell in each row
//! is bit zero. Bits beyond the active width stay zero across every pass.

use crate::java_math::round_f32;
use crate::patch_fill::correct_fill_bits;
use crate::rng::{JavaRandom, RandomStack};

/// Bit-row fast path for [`super::generate_patch`] (width 2..=64, height > 0).
pub(crate) fn generate_patch_bits_into(
    rows: &mut [u64],
    width: i32,
    height: i32,
    mut fill: f32,
    clustering: i32,
    force_fill_rate: bool,
    rng: &mut RandomStack,
) {
    let w = usize::try_from(width).expect("patch width is non-negative");
    let h = usize::try_from(height).expect("patch height is non-negative");
    debug_assert!((2..=64).contains(&w) && h > 0);
    let rows = &mut rows[..h];
    let generator = rng.current_generator();
    let needs_correction = force_fill_rate && width.min(height) > 2;
    #[allow(clippy::cast_precision_loss)]
    let target = round_f32(width.wrapping_mul(height) as f32 * fill);
    let filled = if clustering > 0 {
        if force_fill_rate {
            fill += (0.5_f32 - fill) * 0.5_f32;
        }
        generate_smoothed(rows, w, fill, clustering, generator);
        if !needs_correction {
            return;
        }
        count_bits(rows)
    } else if needs_correction {
        generator.fill_f32_below_bits(rows, w, fill)
    } else {
        generator.fill_f32_below_bits_uncounted(rows, w, fill);
        return;
    };
    correct_fill_bits(rows, width, height, filled.wrapping_sub(target), generator);
}

#[inline(always)]
#[allow(clippy::inline_always)]
fn count_bits_scalar(rows: &[u64]) -> i32 {
    rows.iter().fold(0_i32, |sum, &row| {
        sum.wrapping_add(row.count_ones().cast_signed())
    })
}

#[cfg(target_arch = "x86_64")]
#[allow(unsafe_code)]
#[target_feature(enable = "popcnt")]
unsafe fn count_bits_popcnt(rows: &[u64]) -> i32 {
    count_bits_scalar(rows)
}

#[inline]
fn count_bits(rows: &[u64]) -> i32 {
    #[cfg(target_arch = "x86_64")]
    #[allow(unsafe_code)]
    if std::is_x86_feature_detected!("popcnt") {
        // SAFETY: POPCNT support verified at runtime.
        return unsafe { count_bits_popcnt(rows) };
    }
    count_bits_scalar(rows)
}

fn generate_smoothed(
    rows: &mut [u64],
    width: usize,
    fill: f32,
    passes: i32,
    generator: &mut JavaRandom,
) {
    let height = rows.len();
    let small = width <= 16 && height <= 16;
    if small {
        generator.fill_f32_below_bits_uncounted(rows, width, fill);
        #[cfg(target_arch = "x86_64")]
        if crate::patch_simd::try_clustering_16x16_x86(rows, width, height, passes) {
            return;
        }
        #[cfg(target_arch = "aarch64")]
        if crate::patch_cluster_neon::try_clustering_16x16_neon(rows, width, height, passes) {
            return;
        }
    }

    let mut stack = [0_u64; 64];
    let mut overflow;
    let scratch = if height <= stack.len() {
        &mut stack[..height]
    } else {
        overflow = vec![0; height];
        &mut overflow[..]
    };

    // Start on the correct side of the ping-pong buffer. Paired passes
    // then end in the output slice without copying a whole map back.
    if passes & 1 != 0 {
        if small {
            scratch.copy_from_slice(rows);
        } else {
            generator.fill_f32_below_bits_uncounted(scratch, width, fill);
        }
        clustering_pass_bits(scratch, rows, width);
    } else if !small {
        generator.fill_f32_below_bits_uncounted(rows, width, fill);
    }
    for _ in 0..passes / 2 {
        clustering_pass_bits(rows, scratch, width);
        clustering_pass_bits(scratch, rows, width);
    }
}

/// Each vertical column of the 3x3 neighbourhood contributes a two-bit
/// count. At a side edge, a missing column contributes two virtual cells:
/// the threshold of five becomes three. Outside the width only one real
/// column can contribute, which is insufficient to set a bit.
#[inline]
fn interior(above: u64, mid: u64, below: u64, right_edge: u64) -> u64 {
    let pair = above ^ mid;
    let low = pair ^ below;
    let high = (above & mid) | (below & pair);
    let left = (high << 1) | 1;
    let right = (high >> 1) | right_edge;
    let odd = left ^ high ^ right;
    let majority = (left & high) | (right & (left ^ high));
    let any = (low << 1) | low | (low >> 1);
    let all = (low << 1) & low & (low >> 1);
    // 0/1/2/3 high bits require, respectively, 5/3/1/0 low bits.
    (majority & (odd | any)) | (odd & all)
}

#[inline]
fn border(mid: u64, other: u64, right_edge: u64) -> u64 {
    // Across two rows the threshold is three. Adding one to a missing
    // side column reduces this to two in each corner.
    let low = mid ^ other;
    let high = mid & other;
    let left = (low << 1) | 1;
    let right = (low >> 1) | right_edge;
    let any_high = (high << 1) | high | (high >> 1);
    let majority_high = ((high << 1) & high) | ((high >> 1) & ((high << 1) ^ high));
    majority_high | (any_high & (left | low | right)) | (left & low & right)
}

fn clustering_pass_bits(rows: &[u64], next_rows: &mut [u64], width: usize) {
    let height = rows.len();
    let right_edge = 1 << (width - 1);
    if height == 1 {
        // Two of three in the middle, one of two at either end.
        let mid = rows[0];
        let left = (mid << 1) | 1;
        let right = (mid >> 1) | right_edge;
        next_rows[0] = (left & mid) | (right & (left ^ mid));
        return;
    }
    next_rows[0] = border(rows[0], rows[1], right_edge);
    #[cfg(target_arch = "x86_64")]
    let done = crate::patch_simd::clustering_interior_rows_x86(rows, next_rows, width, height);
    #[cfg(target_arch = "aarch64")]
    let done =
        crate::patch_cluster_neon::clustering_interior_rows_neon(rows, next_rows, width, height);
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let done = 0;
    for (slot, win) in next_rows[1 + done..height - 1]
        .iter_mut()
        .zip(rows[done..].windows(3))
    {
        *slot = interior(win[0], win[1], win[2], right_edge);
    }
    next_rows[height - 1] = border(rows[height - 1], rows[height - 2], right_edge);
}
