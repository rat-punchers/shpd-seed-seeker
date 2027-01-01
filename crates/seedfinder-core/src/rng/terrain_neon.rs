//! Pack 64 Java float tests per iteration into a continuous terrain bitstream
//! (one NEON→GPR transfer per 64 cells, with optional popcount).

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]

use std::arch::aarch64::{
    uint8x16_t, uint32x4_t, vandq_u8, vandq_u32, vcltq_u32, vdupq_n_u8, vdupq_n_u32,
    vgetq_lane_u64, vld1q_u8, vld1q_u32, vmlaq_n_u32, vpaddq_u8, vreinterpretq_u8_u16,
    vreinterpretq_u16_u32, vreinterpretq_u64_u8, vsraq_n_u32, vuzp1q_u8, vuzp1q_u16,
};

use super::{JUMP_32, JavaRandom};

const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];

#[inline]
#[target_feature(enable = "neon")]
fn advance_4(lo: &mut uint32x4_t, hi: &mut uint32x4_t, m: u64, a: u64) {
    let p = vmlaq_n_u32(vdupq_n_u32((a & 0xFFFF) as u32), *lo, (m & 0xFFFF) as u32);
    let high = vmlaq_n_u32(vdupq_n_u32((a >> 16) as u32), *hi, m as u32);
    *hi = vsraq_n_u32::<16>(vmlaq_n_u32(high, *lo, (m >> 16) as u32), p);
    *lo = vandq_u32(p, vdupq_n_u32(0xFFFF));
}

#[inline]
#[target_feature(enable = "neon")]
fn step16(
    lanes: &mut [(uint32x4_t, uint32x4_t); 4],
    thresh: uint32x4_t,
    weights: uint8x16_t,
    m16: u64,
    a16: u64,
) -> uint8x16_t {
    let [a0, a1, a2, a3] = lanes.map(|(_, hi)| vreinterpretq_u16_u32(vcltq_u32(hi, thresh)));
    for (lo, hi) in lanes {
        advance_4(lo, hi, m16, a16);
    }
    let bits = vuzp1q_u8(
        vreinterpretq_u8_u16(vuzp1q_u16(a0, a1)),
        vreinterpretq_u8_u16(vuzp1q_u16(a2, a3)),
    );
    vandq_u8(bits, weights)
}

#[inline]
#[target_feature(enable = "neon")]
fn pack64(w0: uint8x16_t, w1: uint8x16_t, w2: uint8x16_t, w3: uint8x16_t) -> u64 {
    let q = vpaddq_u8(vpaddq_u8(w0, w1), vpaddq_u8(w2, w3));
    vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(q, q)))
}

/// Fills bit-packed `rows` (`width` bits per row, `total >= 64`,
/// `threshold < 2^24`), returning the filled cell count when `COUNT` is true.
pub(super) fn fill<const COUNT: bool>(
    generator: &mut JavaRandom,
    rows: &mut [u64],
    width: usize,
    threshold: u64,
    mask: u64,
) -> i32 {
    let total = width * rows.len();
    debug_assert!(total >= 64 && threshold < (1 << 24));
    if threshold == 0 {
        rows.fill(0);
        generator.advance(total as u64);
        return 0;
    }
    let seed = generator.state();
    let mut filled = 0_i32;
    let mut row_idx = 0_usize;
    let mut acc = 0_u128;
    let mut have = 0_usize;
    let mut remaining = total;
    // SAFETY: NEON is baseline on AArch64; loads match array sizes.
    unsafe {
        let thresh = vdupq_n_u32((threshold << 8) as u32);
        let weights = vld1q_u8(WEIGHTS.as_ptr());
        let init_group = |base: usize| {
            let vals: [u64; 4] = std::array::from_fn(|i| {
                let (m, a) = JUMP_32[base + i];
                seed.wrapping_mul(m).wrapping_add(a)
            });
            let (lo, hi) = (
                vals.map(|v| (v & 0xFFFF) as u32),
                vals.map(|v| (v >> 16) as u32),
            );
            (vld1q_u32(lo.as_ptr()), vld1q_u32(hi.as_ptr()))
        };
        let (m8, a8) = JUMP_32[7];
        let (m16, a16) = JUMP_32[15];
        let g0 = init_group(0);
        let g1 = init_group(4);
        let (mut g2, mut g3) = (g0, g1);
        advance_4(&mut g2.0, &mut g2.1, m8, a8);
        advance_4(&mut g3.0, &mut g3.1, m8, a8);
        let mut lanes = [g0, g1, g2, g3];

        while remaining >= 64 {
            let w0 = step16(&mut lanes, thresh, weights, m16, a16);
            let w1 = step16(&mut lanes, thresh, weights, m16, a16);
            let w2 = step16(&mut lanes, thresh, weights, m16, a16);
            let w3 = step16(&mut lanes, thresh, weights, m16, a16);
            let word = pack64(w0, w1, w2, w3);
            if COUNT {
                filled += word.count_ones() as i32;
            }
            acc |= u128::from(word) << have;
            have += 64;
            while have >= width {
                rows[row_idx] = (acc as u64) & mask;
                row_idx += 1;
                acc >>= width;
                have -= width;
            }
            remaining -= 64;
        }
        if remaining > 0 {
            let zero = vdupq_n_u8(0);
            let w0 = step16(&mut lanes, thresh, weights, m16, a16);
            let w1 = if remaining > 16 {
                step16(&mut lanes, thresh, weights, m16, a16)
            } else {
                zero
            };
            let w2 = if remaining > 32 {
                step16(&mut lanes, thresh, weights, m16, a16)
            } else {
                zero
            };
            let w3 = if remaining > 48 {
                step16(&mut lanes, thresh, weights, m16, a16)
            } else {
                zero
            };
            let tail = pack64(w0, w1, w2, w3) & ((1_u64 << remaining) - 1);
            if COUNT {
                filled += tail.count_ones() as i32;
            }
            acc |= u128::from(tail) << have;
            have += remaining;
            while have >= width {
                rows[row_idx] = (acc as u64) & mask;
                row_idx += 1;
                acc >>= width;
                have -= width;
            }
        }
    }
    debug_assert_eq!(row_idx, rows.len());
    debug_assert_eq!(have, 0);
    generator.advance(total as u64);
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_neon_matches_scalar_counted_and_uncounted() {
        let mut seed_rng = JavaRandom::new(0x7E44_A141);
        let fills = [
            -0.5_f32,
            0.0,
            f32::MIN_POSITIVE,
            0.05,
            0.5,
            0.85,
            f32::from_bits(1.0_f32.to_bits() - 1),
            1.0,
            1.5,
            f32::NAN,
        ];
        let mut cases = 0_usize;
        for w in [1_usize, 3, 7, 8, 9, 13, 16, 17, 31, 32, 47, 63, 64] {
            for h in [1_usize, 4, 8, 9, 16, 32] {
                if w * h > 1024 {
                    continue;
                }
                let fill = fills[cases % fills.len()];
                let seed = seed_rng.next_i64();
                let mut ref_rng = JavaRandom::new(seed);
                let mut cells = vec![false; w * h];
                let exp_cnt = ref_rng.fill_f32_below(&mut cells, fill);
                let exp_rows: Vec<u64> = cells
                    .chunks_exact(w)
                    .map(|row| {
                        row.iter()
                            .enumerate()
                            .fold(0_u64, |a, (i, &b)| a | (u64::from(b) << i))
                    })
                    .collect();

                let mut cnt_rng = JavaRandom::new(seed);
                let mut cnt_rows = vec![0_u64; h];
                let got_cnt = cnt_rng.fill_f32_below_bits(&mut cnt_rows, w, fill);
                assert_eq!(
                    (got_cnt, &cnt_rows, &cnt_rng),
                    (exp_cnt, &exp_rows, &ref_rng)
                );

                let mut unc_rng = JavaRandom::new(seed);
                let mut unc_rows = vec![0_u64; h];
                unc_rng.fill_f32_below_bits_uncounted(&mut unc_rows, w, fill);
                assert_eq!((&unc_rows, &unc_rng), (&exp_rows, &ref_rng));
                cases += 1;
            }
        }
        assert!(cases <= 1_024);
    }
}
