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
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[derive(Clone, Copy)]
#[repr(align(32))]
struct Block<const W: usize> {
    multiplier: [u32; W],
    upper_multiplier: [u32; W],
    upper_addend: [u32; W],
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[allow(clippy::cast_possible_truncation)]
const fn build_blocks<const W: usize, const N: usize>() -> [Block<W>; N] {
    let mut blocks = [Block {
        multiplier: [0; W],
        upper_multiplier: [0; W],
        upper_addend: [0; W],
    }; N];
    let mut i = 0;
    while i < RETRY_JUMPS.len() {
        let (m, a) = RETRY_JUMPS[i];
        blocks[i / W].multiplier[i % W] = m as u32;
        blocks[i / W].upper_multiplier[i % W] = (m >> 16) as u32;
        blocks[i / W].upper_addend[i % W] = (a >> 16) as u32;
        i += 1;
    }
    blocks
}

#[cfg(target_arch = "x86_64")]
static BLOCKS: [Block<8>; RETRY_JUMPS.len().div_ceil(8)] = build_blocks();

#[cfg(target_arch = "aarch64")]
static NEON_BLOCKS: [Block<4>; RETRY_JUMPS.len().div_ceil(4)] = build_blocks();

/// Inline AVX2 2-seed retry mask expanded directly into hoisted `#[target_feature(enable = "avx2")]`
/// batch loops so LLVM never emits an out-of-line call or per-seed `vzeroupper`.
#[cfg(target_arch = "x86_64")]
macro_rules! retry_mask_avx2_x2 {
    ($states:expr) => {{
        use std::arch::x86_64::{
            _mm256_add_epi32, _mm256_cmpeq_epi32, _mm256_loadu_si256, _mm256_max_epu32,
            _mm256_movemask_epi8, _mm256_mullo_epi32, _mm256_set1_epi32, _mm256_setzero_si256,
        };
        let states: [u64; 2] = $states;
        let (l0, h0) = (
            _mm256_set1_epi32((states[0] & 65_535) as i32),
            _mm256_set1_epi32((states[0] >> 16) as i32),
        );
        let (l1, h1) = (
            _mm256_set1_epi32((states[1] & 65_535) as i32),
            _mm256_set1_epi32((states[1] >> 16) as i32),
        );
        // SAFETY: each field contains eight 32-bit words.
        let load = |w: &[u32; 8]| unsafe { _mm256_loadu_si256(w.as_ptr().cast()) };
        let (mut p0, mut p1) = (_mm256_setzero_si256(), _mm256_setzero_si256());
        for block in &$crate::trinkets::offers::retry::BLOCKS {
            let (m, mh, a) = (
                load(&block.multiplier),
                load(&block.upper_multiplier),
                load(&block.upper_addend),
            );
            let s0 = _mm256_add_epi32(
                _mm256_add_epi32(_mm256_mullo_epi32(h0, m), _mm256_mullo_epi32(l0, mh)),
                a,
            );
            let s1 = _mm256_add_epi32(
                _mm256_add_epi32(_mm256_mullo_epi32(h1, m), _mm256_mullo_epi32(l1, mh)),
                a,
            );
            p0 = _mm256_max_epu32(p0, s0);
            p1 = _mm256_max_epu32(p1, s1);
        }
        let limit = _mm256_set1_epi32(POSSIBLE_THRESHOLD as i32);
        let hit = |p| _mm256_movemask_epi8(_mm256_cmpeq_epi32(p, _mm256_max_epu32(p, limit))) != 0;
        if !hit(_mm256_max_epu32(p0, p1)) {
            0_u8
        } else {
            u8::from(hit(p0)) | (u8::from(hit(p1)) << 1)
        }
    }};
}

/// Inline NEON 4-seed retry mask expanded directly into hoisted `#[target_feature(enable = "neon")]`
/// batch loops so constants stay in registers with zero call/stack overhead.
#[cfg(target_arch = "aarch64")]
macro_rules! retry_mask_neon_x4 {
    ($states:expr) => {{
        use std::arch::aarch64::{vdupq_n_u32, vld1q_u32, vmaxq_u32, vmaxvq_u32, vmlaq_laneq_u32};
        let states: [u64; 4] = $states;
        let lows = states.map(|s| (s & 65_535) as u32);
        let highs = states.map(|s| (s >> 16) as u32);
        // SAFETY: local arrays hold four u32 elements.
        let (lo, hi) = unsafe { (vld1q_u32(lows.as_ptr()), vld1q_u32(highs.as_ptr())) };
        let z = vdupq_n_u32(0);
        let (mut p0, mut p1, mut p2, mut p3) = (z, z, z, z);
        for block in &$crate::trinkets::offers::retry::NEON_BLOCKS {
            // SAFETY: each field holds four u32 elements.
            let (m, mh, a) = unsafe {
                (
                    vld1q_u32(block.multiplier.as_ptr()),
                    vld1q_u32(block.upper_multiplier.as_ptr()),
                    vld1q_u32(block.upper_addend.as_ptr()),
                )
            };
            p0 = vmaxq_u32(
                p0,
                vmlaq_laneq_u32::<0>(vmlaq_laneq_u32::<0>(a, m, hi), mh, lo),
            );
            p1 = vmaxq_u32(
                p1,
                vmlaq_laneq_u32::<1>(vmlaq_laneq_u32::<1>(a, m, hi), mh, lo),
            );
            p2 = vmaxq_u32(
                p2,
                vmlaq_laneq_u32::<2>(vmlaq_laneq_u32::<2>(a, m, hi), mh, lo),
            );
            p3 = vmaxq_u32(
                p3,
                vmlaq_laneq_u32::<3>(vmlaq_laneq_u32::<3>(a, m, hi), mh, lo),
            );
        }
        if vmaxvq_u32(vmaxq_u32(vmaxq_u32(p0, p1), vmaxq_u32(p2, p3))) < POSSIBLE_THRESHOLD {
            0_u8
        } else {
            u8::from(vmaxvq_u32(p0) >= POSSIBLE_THRESHOLD)
                | (u8::from(vmaxvq_u32(p1) >= POSSIBLE_THRESHOLD) << 1)
                | (u8::from(vmaxvq_u32(p2) >= POSSIBLE_THRESHOLD) << 2)
                | (u8::from(vmaxvq_u32(p3) >= POSSIBLE_THRESHOLD) << 3)
        }
    }};
}

#[path = "retry_batch.rs"]
mod batch;

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn avx2(state: u64) -> bool {
    use std::arch::x86_64::{
        _mm256_add_epi32, _mm256_cmpeq_epi32, _mm256_loadu_si256, _mm256_max_epu32,
        _mm256_movemask_epi8, _mm256_mullo_epi32, _mm256_set1_epi32, _mm256_setzero_si256,
    };
    let low = _mm256_set1_epi32((state & 65_535) as i32);
    let high = _mm256_set1_epi32((state >> 16) as i32);
    // SAFETY: each field contains eight 32-bit words.
    let load = |w: &[u32; 8]| unsafe { _mm256_loadu_si256(w.as_ptr().cast()) };
    let mut largest = _mm256_setzero_si256();
    for block in &BLOCKS {
        let sum = _mm256_add_epi32(
            _mm256_add_epi32(
                _mm256_mullo_epi32(high, load(&block.multiplier)),
                _mm256_mullo_epi32(low, load(&block.upper_multiplier)),
            ),
            load(&block.upper_addend),
        );
        largest = _mm256_max_epu32(largest, sum);
    }
    let limit = _mm256_set1_epi32(POSSIBLE_THRESHOLD as i32);
    _mm256_movemask_epi8(_mm256_cmpeq_epi32(
        largest,
        _mm256_max_epu32(largest, limit),
    )) != 0
}

#[cfg(target_arch = "aarch64")]
#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::cast_possible_truncation)]
fn neon(state: u64) -> bool {
    use std::arch::aarch64::{vdupq_n_u32, vld1q_u32, vmaxq_u32, vmaxvq_u32, vmlaq_n_u32};
    let (low, high) = ((state & 65_535) as u32, (state >> 16) as u32);
    let mut largest = [vdupq_n_u32(0); 2];
    for (idx, block) in NEON_BLOCKS.iter().enumerate() {
        // SAFETY: each field contains four 32-bit words.
        let load = |w: &[u32; 4]| unsafe { vld1q_u32(w.as_ptr()) };
        let sum = vmlaq_n_u32(load(&block.upper_addend), load(&block.multiplier), high);
        let sum = vmlaq_n_u32(sum, load(&block.upper_multiplier), low);
        largest[idx & 1] = vmaxq_u32(largest[idx & 1], sum);
    }
    vmaxvq_u32(vmaxq_u32(largest[0], largest[1])) >= POSSIBLE_THRESHOLD
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::JavaRandom;

    #[test]
    fn retry_screen_covers_the_entire_rejection_boundary_at_every_jump() {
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
