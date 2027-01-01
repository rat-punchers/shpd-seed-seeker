//! Eight- and sixteen-lane interleaved Java RNG streams shared by the AVX2
//! maze and patch kernels.
#![allow(unsafe_code)]

use super::{JUMP_32, lcg_jump_params};
use std::arch::x86_64::{
    __m256i, _mm256_add_epi32, _mm256_and_si256, _mm256_loadu_si256, _mm256_mullo_epi32,
    _mm256_set1_epi32, _mm256_srli_epi32,
};

const JUMP_8: (u64, u64) = lcg_jump_params(8);
const JUMP_16: (u64, u64) = lcg_jump_params(16);

/// Split the next eight draws into low 16-bit and high 32-bit words.
#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn initial_lanes(state: u64) -> (__m256i, __m256i) {
    let mut low_words = [0_u32; 8];
    let mut high_words = [0_u32; 8];
    for lane in 0..8 {
        let (m, a) = JUMP_32[lane];
        let value = state.wrapping_mul(m).wrapping_add(a);
        low_words[lane] = (value & 0xffff) as u32;
        high_words[lane] = (value >> 16) as u32;
    }
    // SAFETY: each array holds eight u32 lanes.
    unsafe {
        (
            _mm256_loadu_si256(low_words.as_ptr().cast()),
            _mm256_loadu_si256(high_words.as_ptr().cast()),
        )
    }
}

/// Split the next sixteen draws into two independent 8-lane streams: draws
/// `1..=8` in the first pair and draws `9..=16` in the second pair.
#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn initial_lanes_x2(state: u64) -> ((__m256i, __m256i), (__m256i, __m256i)) {
    let (lo0, hi0) = initial_lanes(state);
    let (mut lo1, mut hi1) = (lo0, hi0);
    advance_lanes(&mut lo1, &mut hi1);
    ((lo0, hi0), (lo1, hi1))
}

#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn advance_lanes_by(low: &mut __m256i, high: &mut __m256i, (m, a): (u64, u64)) {
    let product = _mm256_add_epi32(
        _mm256_mullo_epi32(*low, _mm256_set1_epi32((m & 0xffff) as i32)),
        _mm256_set1_epi32((a & 0xffff) as i32),
    );
    let carry = _mm256_srli_epi32::<16>(product);
    let upper = _mm256_mullo_epi32(*high, _mm256_set1_epi32(m as i32));
    let cross = _mm256_mullo_epi32(*low, _mm256_set1_epi32((m >> 16) as i32));
    *high = _mm256_add_epi32(
        _mm256_add_epi32(upper, cross),
        _mm256_add_epi32(carry, _mm256_set1_epi32((a >> 16) as i32)),
    );
    *low = _mm256_and_si256(product, _mm256_set1_epi32(0xffff));
}

/// Advance eight interleaved 48-bit Java states by eight draws per lane.
#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn advance_lanes(low: &mut __m256i, high: &mut __m256i) {
    advance_lanes_by(low, high, JUMP_8);
}

/// Advance eight interleaved 48-bit Java states by sixteen draws per lane.
#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn advance_lanes_16(low: &mut __m256i, high: &mut __m256i) {
    advance_lanes_by(low, high, JUMP_16);
}

/// Advance two independent 8-lane streams by sixteen draws each, interleaving
/// packed multiplies to hide the 10-cycle `vpmulld` latency on AVX2 CPUs.
#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn advance_lanes_x2(
    lo0: &mut __m256i,
    hi0: &mut __m256i,
    lo1: &mut __m256i,
    hi1: &mut __m256i,
) {
    let (m, a) = JUMP_16;
    let m_lo = _mm256_set1_epi32((m & 0xffff) as i32);
    let m_full = _mm256_set1_epi32(m as i32);
    let m_hi = _mm256_set1_epi32((m >> 16) as i32);
    let a_lo = _mm256_set1_epi32((a & 0xffff) as i32);
    let a_hi = _mm256_set1_epi32((a >> 16) as i32);
    let mask16 = _mm256_set1_epi32(0xffff);

    let p0 = _mm256_add_epi32(_mm256_mullo_epi32(*lo0, m_lo), a_lo);
    let p1 = _mm256_add_epi32(_mm256_mullo_epi32(*lo1, m_lo), a_lo);
    let u0 = _mm256_mullo_epi32(*hi0, m_full);
    let u1 = _mm256_mullo_epi32(*hi1, m_full);
    let c0 = _mm256_mullo_epi32(*lo0, m_hi);
    let c1 = _mm256_mullo_epi32(*lo1, m_hi);
    *hi0 = _mm256_add_epi32(
        _mm256_add_epi32(u0, c0),
        _mm256_add_epi32(_mm256_srli_epi32::<16>(p0), a_hi),
    );
    *hi1 = _mm256_add_epi32(
        _mm256_add_epi32(u1, c1),
        _mm256_add_epi32(_mm256_srli_epi32::<16>(p1), a_hi),
    );
    *lo0 = _mm256_and_si256(p0, mask16);
    *lo1 = _mm256_and_si256(p1, mask16);
}
