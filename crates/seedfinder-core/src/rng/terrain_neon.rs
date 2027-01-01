//! Pack 16 Java float tests per iteration into a continuous terrain bitstream.
#![allow(unsafe_code, clippy::cast_possible_truncation)]

use std::arch::aarch64::{
    vaddvq_u16, vandq_u8, vandq_u32, vcltq_u32, vdupq_n_u32, vld1q_u8, vld1q_u32, vmlaq_n_u32,
    vreinterpretq_u8_u16, vreinterpretq_u16_u8, vreinterpretq_u16_u32, vsraq_n_u32, vuzp1q_u8,
    vuzp1q_u16,
};

use super::{JUMP_32, JavaRandom};

/// Full maps amortize the lane setup. Small patches and fills of one
/// (which would require a 33-bit threshold) use the scalar implementation.
pub(super) fn fill(
    generator: &mut JavaRandom,
    rows: &mut [u64],
    width: usize,
    threshold: u64,
    mask: u64,
) {
    let mut acc = 0_u128;
    let mut have = 0;
    let total = width * rows.len();
    let seed = generator.state();
    debug_assert!(threshold < 1 << 24);
    // SAFETY: NEON is baseline on AArch64. Each load reads exactly the
    // length of its source array. All other operations use registers.
    unsafe {
        let threshold = vdupq_n_u32((threshold << 8) as u32);
        // Alternate low and high result bytes, so a horizontal sum of
        // adjacent byte pairs packs both bytes with one reduction.
        let mut lanes: [_; 4] = std::array::from_fn(|group| {
            let values: [_; 4] = std::array::from_fn(|i| {
                let (m, a) = JUMP_32[2 * group + (i / 2) + 8 * (i % 2)];
                seed.wrapping_mul(m).wrapping_add(a)
            });
            let low = values.map(|v| (v & 0xffff) as u32);
            let high = values.map(|v| (v >> 16) as u32);
            (vld1q_u32(low.as_ptr()), vld1q_u32(high.as_ptr()))
        });
        let (m, a) = JUMP_32[15];
        let weights = vld1q_u8([1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 32, 32, 64, 64, 128, 128].as_ptr());
        for row in rows {
            while have < width {
                let [a0, a1, a2, a3] =
                    lanes.map(|(_, hi)| vreinterpretq_u16_u32(vcltq_u32(hi, threshold)));
                // A 16-bit low word keeps its product plus addend inside
                // u32. Feed its carry into the high word modulo 2^32.
                for (lo, hi) in &mut lanes {
                    let p = vmlaq_n_u32(vdupq_n_u32(a as u32 & 65535), *lo, m as u32 & 65535);
                    let high = vmlaq_n_u32(vdupq_n_u32((a >> 16) as u32), *hi, m as u32);
                    *hi = vsraq_n_u32::<16>(vmlaq_n_u32(high, *lo, (m >> 16) as u32), p);
                    *lo = vandq_u32(p, vdupq_n_u32(65535));
                }
                let bits = vuzp1q_u8(
                    vreinterpretq_u8_u16(vuzp1q_u16(a0, a1)),
                    vreinterpretq_u8_u16(vuzp1q_u16(a2, a3)),
                );
                let packed = vaddvq_u16(vreinterpretq_u16_u8(vandq_u8(bits, weights)));
                acc |= u128::from(packed) << have;
                have += 16;
            }
            *row = acc as u64 & mask;
            acc >>= width;
            have -= width;
        }
    }
    // Do not commit padding from the last vector.
    generator.advance(total as u64);
}
