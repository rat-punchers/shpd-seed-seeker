//! 16-byte-padded WGSL-ready (`std430`) lookup tables shared by the CPU engine and the GPU kernels.
//!
//! All tables are computed at compile time and uploaded once as GPU read-only
//! storage / uniform buffers.

use core::f64::consts::PI;

use crate::rng::{SmallBound31, lcg_jump_params};

#[inline]
#[allow(clippy::cast_possible_truncation)]
const fn pack_lcg_jump(steps: u64) -> [u32; 4] {
    let (m, a) = lcg_jump_params(steps);
    [m as u32, (m >> 32) as u32, a as u32, (a >> 32) as u32]
}

/// 48-bit LCG jump parameters `[m_lo, m_hi, a_lo, a_hi]` for `2^i` steps (`i in 0..48`).
pub const JUMP_POW2_U32: [[u32; 4]; 48] = {
    let mut out = [[0_u32; 4]; 48];
    let mut i = 0;
    while i < 48 {
        out[i] = pack_lcg_jump(1_u64 << i);
        i += 1;
    }
    out
};

/// 48-bit LCG jump parameters `[m_lo, m_hi, a_lo, a_hi]` for `1..=32` steps (`out[k-1]` = `k` steps).
pub const JUMP_32_U32: [[u32; 4]; 32] = {
    let mut out = [[0_u32; 4]; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = pack_lcg_jump((i as u64) + 1);
        i += 1;
    }
    out
};

/// 48-bit LCG jump parameters `[m_lo, m_hi, a_lo, a_hi]` for `2 * i` steps (`i in 0..64`).
pub const DEPTH_PAIR_JUMP_U32: [[u32; 4]; 64] = {
    let mut out = [[0_u32; 4]; 64];
    let mut i = 0;
    while i < 64 {
        out[i] = pack_lcg_jump((i as u64) * 2);
        i += 1;
    }
    out
};

/// Division-free 31-bit remainder/rejection parameters `[divisor, recip, shift, limit]`
/// for small bounds `d in 0..=64` (65 × 16 B = 1,040 B, `std430` 16B-aligned).
///
/// When `recip == 0` (powers of two and `0`), `shift` stores `pow2_shift` (`31 - trailing_zeros`);
/// otherwise `recip` and `shift` mirror [`crate::rng::FastRem31`].
pub const FAST_REM31_LUT: [[u32; 4]; 65] = {
    let mut out = [[0_u32; 4]; 65];
    let mut d = 0_usize;
    while d <= 64 {
        #[allow(clippy::cast_possible_truncation)]
        let sb = SmallBound31::compute(d as u32);
        let shift = if sb.rem.recip == 0 {
            sb.pow2_shift
        } else {
            sb.rem.shift
        };
        out[d] = [sb.rem.divisor, sb.rem.recip, shift, sb.limit];
        d += 1;
    }
    out
};

/// Exact IEEE-754 `(f64::from(s2) * 0.25).sqrt() as f32` for `s2 in 0..=512`.
#[allow(clippy::manual_midpoint)]
const fn sqrt_quarter_f32(s2: u32) -> f32 {
    if s2 == 0 {
        return 0.0_f32;
    }
    let x = (s2 as f64) * 0.25_f64;
    let mut lo = 0_u32;
    let mut hi = 16.0_f32.to_bits();
    while lo + 1 < hi {
        let mid = lo + ((hi - lo) >> 1);
        let d = f32::from_bits(mid) as f64;
        if d * d <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let d0 = f32::from_bits(lo);
    let d1 = f32::from_bits(lo + 1);
    let m = 0.5_f64 * (d0 as f64 + d1 as f64);
    let m2 = m * m;
    if x < m2 {
        d0
    } else if x > m2 || (lo & 1) == 1 {
        d1
    } else {
        d0
    }
}

/// Exact 24-bit threshold for `GridBuilder`'s `random.float_bound(12.0) < 8.0 + dist`
/// across `s2 in 0..=512` (513 active + 3 zero pads = 516 × 4 B = 2,064 B, 16B-aligned).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::manual_midpoint
)]
pub const GRID_DIST_THRESH_24BIT: [u32; 516] = {
    let mut out = [0_u32; 516];
    let mut s2 = 0_usize;
    while s2 <= 512 {
        let rhs = 8.0_f32 + sqrt_quarter_f32(s2 as u32);
        let mut lo = 0_u32;
        let mut hi = 1_u32 << 24;
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            let lhs = ((mid as f32) / 16_777_216.0_f32) * 12.0_f32;
            if lhs < rhs {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        out[s2] = lo;
        s2 += 1;
    }
    out
};

/// Exact 24-bit thresholds for `paint_grass` high-grass promotion `u / 2^24 < count / 12`
/// (`count in 0..=9`, padded from 10 to 12 = 48 B, 16B-aligned).
pub const HIGH_GRASS_THRESH_24BIT: [u32; 12] = [
    0, 1_398_102, 2_796_203, 4_194_304, 5_592_406, 6_990_507, 8_388_608, 9_786_709, 11_184_811,
    12_582_912, 0, 0,
];

/// Splits an `f64` into an exact double-float pair `[hi, lo]` (`hi + lo == x` to ~48 bits).
#[inline]
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub const fn f64_to_df64(x: f64) -> [f32; 2] {
    let hi = x as f32;
    let lo = (x - (hi as f64)) as f32;
    [hi, lo]
}

/// Reconstructs `f64` from a double-float `[hi, lo]` pair.
#[inline]
#[must_use]
pub const fn df64_to_f64(pair: [f32; 2]) -> f64 {
    (pair[0] as f64) + (pair[1] as f64)
}

/// Full-precision `f64` `tan(x)` for `x in [0, pi/4]` via 16-term `sin`/`cos` Taylor series.
const fn const_tan_f64(x: f64) -> f64 {
    let x2 = x * x;
    let mut sin_sum = x;
    let mut sin_term = x;
    let mut cos_sum = 1.0_f64;
    let mut cos_term = 1.0_f64;
    let mut k = 1_u32;
    while k <= 16 {
        let d1 = (2 * k) as f64;
        let d2 = (2 * k + 1) as f64;
        let d0 = (2 * k - 1) as f64;
        sin_term = -sin_term * x2 / (d1 * d2);
        sin_sum += sin_term;
        cos_term = -cos_term * x2 / (d0 * d1);
        cos_sum += cos_term;
        k += 1;
    }
    sin_sum / cos_sum
}

/// Full-precision `f64` `atan(x)` for `x in [0, 1]` via Euler's hypergeometric series.
const fn const_atan_f64(x: f64) -> f64 {
    let x2 = x * x;
    let denom = 1.0_f64 + x2;
    let y = x2 / denom;
    let mut sum = 1.0_f64;
    let mut term = 1.0_f64;
    let mut k = 1_u32;
    while k <= 64 {
        term *= ((2 * k) as f64 / (2 * k + 1) as f64) * y;
        sum += term;
        k += 1;
    }
    (x / denom) * sum
}

/// Double-float `tan(i * pi / 256)` table for `i in 0..=64` (covering `[0, pi/4]`),
/// padded from 65 to 66 × 8 B = 528 B (16B-aligned).
pub const DF64_TAN_LUT: [[f32; 2]; 66] = {
    let mut out = [[0.0_f32; 2]; 66];
    let step = PI / 256.0_f64;
    let mut i = 0_u32;
    while i <= 64 {
        let val = if i == 64 {
            1.0_f64
        } else {
            const_tan_f64((i as f64) * step)
        };
        out[i as usize] = f64_to_df64(val);
        i += 1;
    }
    out
};

/// Double-float `atan(i / 64)` table for `i in 0..=64` (covering `[0, 1]`),
/// padded from 65 to 66 × 8 B = 528 B (16B-aligned).
pub const DF64_ATAN_LUT: [[f32; 2]; 66] = {
    let mut out = [[0.0_f32; 2]; 66];
    let mut i = 0_u32;
    while i <= 64 {
        let val = if i == 64 {
            PI / 4.0_f64
        } else {
            const_atan_f64((i as f64) / 64.0_f64)
        };
        out[i as usize] = f64_to_df64(val);
        i += 1;
    }
    out
};

/// 43 non-power-of-two LCG jump parameters `[m_lo32, m_hi32, a_hi32, a_lo16]`
/// for the two-stage 32-bit `RunInit` retry check preceding `trinket_seed`
/// (`43 * 16 = 688 B`, `std430` 16B-aligned).
///
/// Mirrors `trinkets::offers::retry::RETRY_JUMPS` over the six shuffles:
/// 3x12 appearance permutations, 9+10 special rooms, and 12 secret rooms.
#[allow(clippy::cast_possible_truncation)]
pub const TRINKET_RETRY_JUMPS_U32: [[u32; 4]; 43] = {
    let mut out = [[0_u32; 4]; 43];
    let shuffles = [
        (0_u64, 12_u32),
        (12, 12),
        (24, 12),
        (36, 9),
        (44, 10),
        (58, 12),
    ];
    let mut i = 0;
    let mut next = 0;
    while i < shuffles.len() {
        let (mut offset, mut bound) = shuffles[i];
        while bound > 1 {
            offset += 1;
            if !bound.is_power_of_two() {
                let (m, a) = lcg_jump_params(offset);
                out[next] = [
                    m as u32,
                    (m >> 16) as u32,
                    (a >> 16) as u32,
                    (a & 0xFFFF) as u32,
                ];
                next += 1;
            }
            bound -= 1;
        }
        i += 1;
    }
    assert!(next == out.len());
    out
};

const _: () = {
    assert!(core::mem::size_of_val(&JUMP_POW2_U32) % 16 == 0);
    assert!(core::mem::size_of_val(&JUMP_32_U32) % 16 == 0);
    assert!(core::mem::size_of_val(&DEPTH_PAIR_JUMP_U32) % 16 == 0);
    assert!(core::mem::size_of_val(&FAST_REM31_LUT) % 16 == 0);
    assert!(core::mem::size_of_val(&GRID_DIST_THRESH_24BIT) % 16 == 0);
    assert!(core::mem::size_of_val(&HIGH_GRASS_THRESH_24BIT) % 16 == 0);
    assert!(core::mem::size_of_val(&DF64_TAN_LUT) % 16 == 0);
    assert!(core::mem::size_of_val(&DF64_ATAN_LUT) % 16 == 0);
    assert!(core::mem::size_of_val(&TRINKET_RETRY_JUMPS_U32) % 16 == 0);
};
