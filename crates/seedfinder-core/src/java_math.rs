//! Small numeric operations whose Java semantics are easy to lose in Rust.
//!
//! Shattered Pixel Dungeon v3.3.8 performs its generation in Java.  In
//! particular, Java floating-point-to-integer casts saturate (and map NaN to
//! zero), `Math.round` breaks half-way ties toward positive infinity, and all
//! intermediate `int` arithmetic wraps.  Keeping those rules named at the
//! compatibility boundary makes the geometry port auditable.
//!
//! Reference: Java SE 21 JLS 5.1.3/5.1.4 and `java.lang.Math.round`.

/// Java's `(int) value` narrowing conversion for a `float`.
#[must_use]
#[inline]
pub fn f32_to_i32(value: f32) -> i32 {
    // Since Rust 1.45, `as` deliberately has the same saturation and NaN rules
    // as Java's floating-point narrowing conversion.
    #[allow(clippy::cast_possible_truncation)]
    let narrowed = value as i32;
    narrowed
}

/// Java's `(int) value` narrowing conversion for a `double`.
#[must_use]
#[inline]
pub fn f64_to_i32(value: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let narrowed = value as i32;
    narrowed
}

/// Java's `(long) value` narrowing conversion for a `double`.
#[must_use]
#[inline]
pub fn f64_to_i64(value: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    let narrowed = value as i64;
    narrowed
}

#[inline]
fn trunc_f64_to_i32_in_range(value: f64) -> i32 {
    #[cfg(target_arch = "x86_64")]
    #[allow(unsafe_code)]
    {
        use std::arch::x86_64::{_mm_cvttsd_si32, _mm_set_sd};
        // SAFETY: SSE2 is baseline on x86-64; callers guarantee `value` is
        // finite and truncates within `[i32::MIN, i32::MAX]`.
        unsafe { _mm_cvttsd_si32(_mm_set_sd(value)) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    f64_to_i32(value)
}

#[inline]
fn trunc_f64_to_i64_in_range(value: f64) -> i64 {
    #[cfg(target_arch = "x86_64")]
    #[allow(unsafe_code)]
    {
        use std::arch::x86_64::{_mm_cvttsd_si64, _mm_set_sd};
        // SAFETY: SSE2 is baseline on x86-64; callers guarantee `|value| < 2^52`.
        unsafe { _mm_cvttsd_si64(_mm_set_sd(value)) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    f64_to_i64(value)
}

/// Exact equivalent of `Math.round(float)`.
///
/// A Java `float` is first widened to `f64` so the half-unit addition is exact
/// around every half-integer boundary (`nextDown(0.5f)` has 24 significand bits
/// vs `f64`'s 53, and `|value| >= 2^23` are already exact integers).
#[must_use]
#[inline]
pub fn round_f32(value: f32) -> i32 {
    floor_f64_to_i32(f64::from(value) + 0.5)
}

/// Exact equivalent of `Math.round(double)`.
#[must_use]
#[inline]
pub fn round_f64(value: f64) -> i64 {
    // Every finite `f64` with `|value| >= 2^52` is already an exact integer.
    const EXACT_INT_BOUND: f64 = 4_503_599_627_370_496.0;
    if value.abs() < EXACT_INT_BOUND {
        let t = trunc_f64_to_i64_in_range(value);
        #[allow(clippy::cast_precision_loss)]
        let frac = value - (t as f64);
        return t + i64::from(frac >= 0.5) - i64::from(frac < -0.5);
    }
    f64_to_i64(value)
}

/// Java's `(int)Math.floor(value)`.
#[must_use]
#[inline]
pub fn floor_f64_to_i32(value: f64) -> i32 {
    // Fast path avoids `compiler_builtins::floor` on x86-64 without SSE4.1.
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        let t = trunc_f64_to_i32_in_range(value);
        return t - i32::from(value < f64::from(t));
    }
    if value >= 2_147_483_648.0 {
        i32::MAX
    } else if value < -2_147_483_648.0 {
        i32::MIN
    } else {
        0
    }
}

/// Java's `(int)Math.ceil(value)`.
#[must_use]
#[inline]
pub fn ceil_f64_to_i32(value: f64) -> i32 {
    // Fast path avoids `compiler_builtins::ceil` on x86-64 without SSE4.1.
    if (-2_147_483_648.0..=2_147_483_647.0).contains(&value) {
        let t = trunc_f64_to_i32_in_range(value);
        return t + i32::from(value > f64::from(t));
    }
    if value > 2_147_483_647.0 {
        i32::MAX
    } else if value < -2_147_483_648.0 {
        i32::MIN
    } else {
        0
    }
}

/// Java `int` division, including the specified `MIN_VALUE / -1` wraparound.
///
/// # Panics
///
/// Panics on division by zero, just like Java throws `ArithmeticException`.
#[must_use]
pub fn div_i32(dividend: i32, divisor: i32) -> i32 {
    assert_ne!(divisor, 0, "integer division by zero");
    dividend.wrapping_div(divisor)
}

/// Java `int` remainder, including `MIN_VALUE % -1 == 0`.
///
/// # Panics
///
/// Panics on division by zero, just like Java throws `ArithmeticException`.
#[must_use]
pub fn rem_i32(dividend: i32, divisor: i32) -> i32 {
    assert_ne!(divisor, 0, "integer remainder by zero");
    dividend.wrapping_rem(divisor)
}

#[cfg(test)]
mod tests {
    use super::{
        ceil_f64_to_i32, div_i32, f32_to_i32, f64_to_i32, f64_to_i64, floor_f64_to_i32, rem_i32,
        round_f32, round_f64,
    };

    fn ref_round_f32(value: f32) -> i32 {
        let v = f64::from(value);
        let floor = v.floor();
        f64_to_i32(if v - floor >= 0.5 { floor + 1.0 } else { floor })
    }

    fn ref_round_f64(value: f64) -> i64 {
        let floor = value.floor();
        f64_to_i64(if value - floor >= 0.5 {
            floor + 1.0
        } else {
            floor
        })
    }

    /// Values captured from `OpenJDK` 21 `Math.round` and casts.  The half-way
    /// cases guard against accidentally replacing Java rounding with
    /// `f32::round`, which rounds `-1.5` in the opposite direction.
    #[test]
    fn java_rounding_and_narrowing_reference_vector() {
        assert_eq!(round_f32(1.5), 2);
        assert_eq!(round_f32(-1.5), -1);
        assert_eq!(round_f32(-1.6), -2);
        assert_eq!(round_f32(f32::from_bits(0x3eff_ffff)), 0); // nextDown(0.5f)
        assert_eq!(round_f64(2.5), 3);
        assert_eq!(round_f64(-2.5), -2);
        assert_eq!(round_f64(f64::from_bits(0x3fdf_ffff_ffff_ffff)), 0);

        assert_eq!(f32_to_i32(f32::NAN), 0);
        assert_eq!(f32_to_i32(f32::INFINITY), i32::MAX);
        assert_eq!(f32_to_i32(f32::NEG_INFINITY), i32::MIN);
        assert_eq!(f64_to_i32(3.9), 3);
        assert_eq!(f64_to_i32(-3.9), -3);
        assert_eq!(floor_f64_to_i32(-3.1), -4);
        assert_eq!(ceil_f64_to_i32(-3.9), -3);
    }

    #[test]
    fn rounding_floor_and_ceil_edge_cases_match_reference() {
        let f32_edges = [
            0.0_f32,
            -0.0,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            f32::from_bits(1),
            -f32::from_bits(1),
            0.5_f32.next_down(),
            0.5,
            0.5_f32.next_up(),
            (-0.5_f32).next_down(),
            -0.5,
            (-0.5_f32).next_up(),
            -1.5_f32.next_down(),
            -1.5,
            8_388_607.5,
            -8_388_607.5,
            2_147_483_520.0,
            2_147_483_648.0,
            -2_147_483_648.0,
            -2_147_483_904.0,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ];
        for v in f32_edges {
            assert_eq!(round_f32(v), ref_round_f32(v), "round_f32({v:?})");
        }

        let f64_edges = [
            0.0_f64,
            -0.0,
            f64::MIN_POSITIVE,
            -f64::MIN_POSITIVE,
            f64::from_bits(1),
            -f64::from_bits(1),
            0.5_f64.next_down(),
            0.5,
            0.5_f64.next_up(),
            (-0.5_f64).next_down(),
            -0.5,
            (-0.5_f64).next_up(),
            -1.5_f64.next_down(),
            -1.5,
            -2_147_483_649.0,
            -2_147_483_648.5,
            (-2_147_483_648.0_f64).next_down(),
            -2_147_483_648.0,
            (-2_147_483_648.0_f64).next_up(),
            2_147_483_647.0_f64.next_down(),
            2_147_483_647.0,
            2_147_483_647.0_f64.next_up(),
            2_147_483_648.0_f64.next_down(),
            2_147_483_648.0,
            4_503_599_627_370_495.5,
            -4_503_599_627_370_495.5,
            4_503_599_627_370_496.0,
            -4_503_599_627_370_496.0,
            1e20,
            -1e20,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        for v in f64_edges {
            assert_eq!(round_f64(v), ref_round_f64(v), "round_f64({v:?})");
            assert_eq!(floor_f64_to_i32(v), f64_to_i32(v.floor()), "floor({v:?})");
            assert_eq!(ceil_f64_to_i32(v), f64_to_i32(v.ceil()), "ceil({v:?})");
        }
    }

    #[test]
    fn java_signed_division_wraps_only_overflowing_pair() {
        assert_eq!(div_i32(-7, 3), -2);
        assert_eq!(rem_i32(-7, 3), -1);
        assert_eq!(div_i32(i32::MIN, -1), i32::MIN);
        assert_eq!(rem_i32(i32::MIN, -1), 0);
    }
}
