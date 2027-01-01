//! Check whether any shuffle preceding the trinket seed might retry a
//! bounded Java draw. A positive answer falls back to canonical run init.
#![allow(unsafe_code)]

use crate::rng::{LCG_MASK, lcg_jump_params};

const RETRY_JUMPS: [(u64, u64); 43] = {
    let mut jumps = [(0, 0); 43];
    // (draws before the shuffle, first bound)
    let shuffles = [(0, 12_u32), (12, 12), (24, 12), (36, 9), (44, 10), (58, 12)];
    let mut i = 0;
    let mut next = 0;
    while i < shuffles.len() {
        let (mut offset, mut bound) = shuffles[i];
        while bound > 1 {
            offset += 1;
            if !bound.is_power_of_two() {
                jumps[next] = lcg_jump_params(offset);
                next += 1;
            }
            bound -= 1;
        }
        i += 1;
    }
    assert!(next == jumps.len());
    jumps
};

/// For bounds up to 12 the largest rejection interval contains eight
/// 31-bit draws, or the last sixteen values of a state's high 32 bits.
const LIMIT: u32 = u32::MAX - 15;

/// Carry-widened 32-bit threshold matching the AVX2/NEON and WGSL screens.
pub(crate) const POSSIBLE_THRESHOLD: u32 = LIMIT - 65_535;

/// Precomputed `(m_lo32, m_shr16, a_shr16)` triples for the 43 non-power-of-two
/// prefix draws, exported for bit-exact WGSL constant verification.
#[allow(clippy::cast_possible_truncation)]
pub(crate) const fn retry_triples() -> [(u32, u32, u32); 43] {
    let mut out = [(0, 0, 0); 43];
    let mut i = 0;
    while i < RETRY_JUMPS.len() {
        let (m, a) = RETRY_JUMPS[i];
        out[i] = (m as u32, (m >> 16) as u32, (a >> 16) as u32);
        i += 1;
    }
    out
}

#[inline]
pub(super) fn possible(state: u64) -> bool {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 verified above.
        return unsafe { avx2(state) };
    }
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("neon") {
        // SAFETY: NEON verified above.
        return unsafe { neon(state) };
    }

    let mut largest = 0;
    for (m, a) in RETRY_JUMPS {
        largest = largest.max(state.wrapping_mul(m).wrapping_add(a) & LCG_MASK);
    }
    largest >> 16 >= u64::from(LIMIT)
}

// For state = H * 2^16 + L, the top 32 bits of (state * m + a) equal
// H*m + L*(m>>16) + (a>>16) + carry, modulo 2^32. The omitted carry is
// ((L * (m & 65_535) + (a & 65_535)) >> 16), between 0 and 65_535. Widening
// the rejection interval by that much can only cause extra exact replays.
// This keeps the 43 independent checks in 32-bit multiply-add lanes.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
const POSSIBLE: u32 = LIMIT - 65_535;

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[derive(Clone, Copy)]
#[repr(align(32))]
struct Block {
    multiplier: [u32; 8],
    upper_multiplier: [u32; 8],
    upper_addend: [u32; 8],
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[allow(clippy::cast_possible_truncation)]
static BLOCKS: [Block; RETRY_JUMPS.len().div_ceil(8)] = {
    let mut blocks = [Block {
        multiplier: [0; 8],
        upper_multiplier: [0; 8],
        upper_addend: [0; 8],
    }; RETRY_JUMPS.len().div_ceil(8)];
    let mut i = 0;
    while i < RETRY_JUMPS.len() {
        let (m, a) = RETRY_JUMPS[i];
        blocks[i / 8].multiplier[i % 8] = m as u32;
        blocks[i / 8].upper_multiplier[i % 8] = (m >> 16) as u32;
        blocks[i / 8].upper_addend[i % 8] = (a >> 16) as u32;
        i += 1;
    }
    blocks
};

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn avx2(state: u64) -> bool {
    use std::arch::x86_64::{
        _mm256_add_epi32, _mm256_cmpeq_epi32, _mm256_loadu_si256, _mm256_max_epu32,
        _mm256_movemask_epi8, _mm256_mullo_epi32, _mm256_set1_epi32, _mm256_setzero_si256,
    };
    let low = _mm256_set1_epi32((state & 65_535) as i32);
    let high = _mm256_set1_epi32((state >> 16) as i32);
    // SAFETY: each field contains exactly eight 32-bit words.
    let load = |words: &[u32; 8]| unsafe { _mm256_loadu_si256(words.as_ptr().cast()) };
    let mut largest = _mm256_setzero_si256();
    for block in &BLOCKS {
        let left = _mm256_mullo_epi32(high, load(&block.multiplier));
        let right = _mm256_mullo_epi32(low, load(&block.upper_multiplier));
        let sum = _mm256_add_epi32(_mm256_add_epi32(left, right), load(&block.upper_addend));
        largest = _mm256_max_epu32(largest, sum);
    }
    let limit = _mm256_set1_epi32(POSSIBLE as i32);
    _mm256_movemask_epi8(_mm256_cmpeq_epi32(
        largest,
        _mm256_max_epu32(largest, limit),
    )) != 0
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(clippy::cast_possible_truncation)]
fn neon(state: u64) -> bool {
    use std::arch::aarch64::{vdupq_n_u32, vld1q_u32, vmaxq_u32, vmaxvq_u32, vmlaq_n_u32};
    let low = (state & 65_535) as u32;
    let high = (state >> 16) as u32;
    let mut largest = [vdupq_n_u32(0); 2];
    for block in &BLOCKS {
        for (half, peak) in largest.iter_mut().enumerate() {
            // SAFETY: offset 0 or 4 leaves four readable words in this field.
            let load = |words: &[u32; 8]| unsafe { vld1q_u32(words[4 * half..].as_ptr()) };
            let sum = vmlaq_n_u32(load(&block.upper_addend), load(&block.multiplier), high);
            *peak = vmaxq_u32(*peak, vmlaq_n_u32(sum, load(&block.upper_multiplier), low));
        }
    }
    vmaxvq_u32(vmaxq_u32(largest[0], largest[1])) >= POSSIBLE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_screen_covers_the_entire_rejection_boundary_at_every_jump() {
        use crate::rng::JavaRandom;

        // The game RNG repeats every 2^48 draws. Start at each edge of
        // the rejection interval and advance a whole period less the jump.
        for offset in 1..=super::super::PREFIX {
            let (m, a) = lcg_jump_params(offset);
            if !RETRY_JUMPS.contains(&(m, a)) {
                continue;
            }
            for target in [u64::from(LIMIT) << 16, LCG_MASK] {
                let mut rng = JavaRandom::from_raw_state(target);
                rng.advance((1 << 48) - offset);
                let state = rng.state();
                assert_eq!(m.wrapping_mul(state).wrapping_add(a) & LCG_MASK, target);
                assert!(possible(state));
            }
        }
    }
}
