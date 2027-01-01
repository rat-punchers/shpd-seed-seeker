//! Eight interleaved Java RNG streams shared by the AVX2 maze and patch kernels.
#![allow(unsafe_code)]

use super::{JUMP_32, lcg_jump_params};
use std::arch::x86_64::{
    __m256i, _mm256_add_epi32, _mm256_and_si256, _mm256_loadu_si256, _mm256_mullo_epi32,
    _mm256_set1_epi32, _mm256_srli_epi32,
};

const JUMP_8: (u64, u64) = lcg_jump_params(8);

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

/// Advance eight interleaved 48-bit Java states by eight draws per lane.
/// With s = low + 2^16 * high the low product plus addend fits u32. Its
/// carry, both cross-products, and the upper addend form the next high
/// word modulo 2^32. AVX2 can compute all of this with packed 32-bit lanes.
#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn advance_lanes(low: &mut __m256i, high: &mut __m256i) {
    let (m, a) = JUMP_8;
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
