//! Quadrant reduction and guarded trigonometry for room placement.

#![allow(clippy::inline_always)]

use super::{ANGLE_FACTOR, DEG_TO_RAD, PointF, compute_start_exact, gate, normalize_angle_360};
use crate::geometry::{Point, Rect};
use crate::room::Direction;

/// Baseline SSE2 `cvtsd2si` rounds ties-to-even in one instruction for finite
/// `i32`-range inputs, avoiding `compiler_builtins::rint`.
#[inline(always)]
fn round_ties_even_i32(raw: f64) -> i32 {
    #[cfg(target_arch = "x86_64")]
    #[allow(unsafe_code)]
    // SAFETY: SSE2 is baseline on x86-64; callers guard finite i32 range and
    // x86-64 ABI keeps MXCSR ties-to-even.
    return unsafe { std::arch::x86_64::_mm_cvtsd_si32(std::arch::x86_64::_mm_set_sd(raw)) };
    #[cfg(not(target_arch = "x86_64"))]
    #[allow(clippy::cast_possible_truncation)]
    {
        raw.round_ties_even() as i32
    }
}

/// Exact integer equivalent of `gate(min, val, max)` within `[-2^24, 2^24]`.
#[inline(always)]
const fn gate_exact(min: i32, val: i32, max: i32) -> i32 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

/// Chebyshev minimax odd polynomial for `tan(x)` on `[-pi/4, pi/4]` (<4.5e-13).
#[inline(always)]
fn tan_small(x: f64) -> f64 {
    const C: [f64; 11] = [
        1.000_000_000_000_423_7,
        0.333_333_333_167_321_44,
        0.133_333_344_042_791_12,
        0.053_967_985_763_402_136,
        0.021_872_914_518_770_62,
        0.008_837_883_054_100_869,
        0.003_707_964_397_370_073,
        0.001_120_853_422_746_993_2,
        0.001_197_252_889_287_812_2,
        -0.000_412_231_115_361_085,
        0.000_445_520_276_780_049_3,
    ];
    let (x2, x4) = (x * x, (x * x) * (x * x));
    let x8 = x4 * x4;
    let (p01, p23) = (C[1].mul_add(x2, C[0]), C[3].mul_add(x2, C[2]));
    let (p45, p67) = (C[5].mul_add(x2, C[4]), C[7].mul_add(x2, C[6]));
    let p89 = C[9].mul_add(x2, C[8]);
    let (q03, q47, q810) = (
        p23.mul_add(x4, p01),
        p67.mul_add(x4, p45),
        C[10].mul_add(x4, p89),
    );
    x * q810.mul_add(x8 * x8, q47.mul_add(x8, q03))
}

/// Chebyshev minimax odd polynomial for `atan(t)` on `[-(sqrt(2)-1), sqrt(2)-1]`.
#[inline(always)]
fn atan_small(t: f64) -> f64 {
    const A: [f64; 9] = [
        0.999_999_999_999_973_2,
        -0.333_333_333_308_040_05,
        0.199_999_996_050_089_33,
        -0.142_856_904_294_962_3,
        0.111_103_851_700_363_22,
        -0.090_783_934_901_737_46,
        0.075_637_122_493_578_44,
        -0.058_745_325_138_739_23,
        0.030_662_765_357_446_366,
    ];
    let (t2, t4) = (t * t, (t * t) * (t * t));
    let t8 = t4 * t4;
    let (p01, p23) = (A[1].mul_add(t2, A[0]), A[3].mul_add(t2, A[2]));
    let (p45, p67) = (A[5].mul_add(t2, A[4]), A[7].mul_add(t2, A[6]));
    let r07 = p67.mul_add(t4, p45).mul_add(t8, p23.mul_add(t4, p01));
    t * A[8].mul_add(t8 * t8, r07)
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_possible_truncation)]
pub(super) fn angle_between_points_exact(slope: f64, from_x: f32, to_x: f32) -> f32 {
    let mut angle = (ANGLE_FACTOR * (slope.atan() + std::f64::consts::FRAC_PI_2)) as f32;
    if from_x > to_x {
        angle -= 180.0;
    }
    angle
}

#[inline(always)]
fn angle_between_points_inner(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> f32 {
    const TAN_PI_8: f64 = 0.414_213_562_373_095_05_f64;
    const TAN_3PI_8: f64 = 2.414_213_562_373_095_f64;
    // Java first performs this division as float, then widens it to double.
    let slope = f64::from((to_y - from_y) / (to_x - from_x));
    if !slope.is_finite() {
        return angle_between_points_exact(slope, from_x, to_x);
    }
    let ax = slope.abs();
    let mag = if ax <= TAN_PI_8 {
        atan_small(ax)
    } else if ax <= TAN_3PI_8 {
        std::f64::consts::FRAC_PI_4 + atan_small((ax - 1.0) / (ax + 1.0))
    } else {
        std::f64::consts::FRAC_PI_2 - atan_small(1.0 / ax)
    };
    let deg_f64 = ANGLE_FACTOR * (mag.copysign(slope) + std::f64::consts::FRAC_PI_2);
    // Guard against f64 -> f32 rounding midpoint ambiguity (±1024 ULPs vs <10 ULP poly err).
    let low29 = deg_f64.to_bits() & 0x1FFF_FFFF;
    if low29.wrapping_sub(0x1000_0000 - 1024) <= 2048 {
        return angle_between_points_exact(slope, from_x, to_x);
    }
    #[allow(clippy::cast_possible_truncation)]
    let mut angle = deg_f64 as f32;
    if from_x > to_x {
        angle -= 180.0;
    }
    angle
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "fma")))]
#[allow(unsafe_code)]
#[target_feature(enable = "fma")]
unsafe fn angle_between_points_fma(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> f32 {
    angle_between_points_inner(from_x, from_y, to_x, to_y)
}

/// Exact float/double operation ordering of `Builder.angleBetweenPoints`.
#[inline]
pub(super) fn angle_between_points(from: PointF, to: PointF) -> f32 {
    #[cfg(all(target_arch = "x86_64", not(target_feature = "fma")))]
    #[allow(unsafe_code)]
    if std::is_x86_feature_detected!("fma") {
        // SAFETY: FMA support was verified at runtime.
        return unsafe { angle_between_points_fma(from.x, from.y, to.x, to.y) };
    }
    angle_between_points_inner(from.x, from.y, to.x, to.y)
}

type PlaceStart = (f32, Direction, Point, f64, bool);

#[inline(always)]
#[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
fn compute_place_start_inner(l: i32, t: i32, r: i32, b: i32, c: PointF, a: f32) -> PlaceStart {
    let angle = normalize_angle_360(a);
    let degrees = f64::from(angle);
    let quadrant = ((degrees + 45.0) * (1.0 / 90.0)) as i32;
    let offset = degrees - 90.0 * f64::from(quadrant);
    let largest = l
        .unsigned_abs()
        .max(r.unsigned_abs())
        .max(t.unsigned_abs())
        .max(b.unsigned_abs());

    // Exact Java slope handling at quadrant boundaries and for large inputs.
    if largest < 1_000_000 && offset.abs() < 45.0 - 1e-6 {
        let tangent = tan_small(offset * DEG_TO_RAD);
        let vertical = quadrant & 1 == 0;
        let (dir, edge) = match quadrant & 3 {
            0 => (Direction::Top, t),
            1 => (Direction::Right, r),
            2 => (Direction::Bottom, b),
            _ => (Direction::Left, l),
        };
        let (along, across, slope) = if vertical {
            (c.y, c.x, -tangent)
        } else {
            (c.x, c.y, tangent)
        };
        let raw = f64::from(across) + (f64::from(edge) - f64::from(along)) * slope;
        // Away from a half integer, nearest-even is identical to Math.round.
        if raw.abs() < 16_000_000.0 {
            let coord = round_ties_even_i32(raw);
            if (raw - f64::from(coord)).abs() < 0.5 - 1e-7 {
                let point = if vertical {
                    Point::new(gate_exact(l + 1, coord, r - 1), edge)
                } else {
                    Point::new(edge, gate_exact(t + 1, coord, b - 1))
                };
                return (angle, dir, point, slope, true);
            }
        }
    }

    let (dir, mut point) = compute_start_exact(angle, Rect::new(l, t, r, b), c);
    if matches!(dir, Direction::Top | Direction::Bottom) {
        point.x = gate(l.wrapping_add(1), point.x, r.wrapping_sub(1));
    } else {
        point.y = gate(t.wrapping_add(1), point.y, b.wrapping_sub(1));
    }
    (angle, dir, point, 0.0, false)
}

#[cfg(all(target_arch = "x86_64", not(target_feature = "fma")))]
#[allow(unsafe_code, clippy::many_single_char_names)]
#[target_feature(enable = "fma")]
unsafe fn compute_place_start_fma(l: i32, t: i32, r: i32, b: i32, c: PointF, a: f32) -> PlaceStart {
    compute_place_start_inner(l, t, r, b, c, a)
}

/// Reduce once to the nearest cardinal direction. Scalar edge arguments avoid a
/// 16-byte `vmovdqu` store-to-load stall over scalar caller stores on AVX.
#[inline]
pub(super) fn compute_place_start(bounds: Rect, center: PointF, angle: f32) -> PlaceStart {
    let (l, t, r, b) = (bounds.left, bounds.top, bounds.right, bounds.bottom);
    #[cfg(all(target_arch = "x86_64", not(target_feature = "fma")))]
    #[allow(unsafe_code)]
    if std::is_x86_feature_detected!("fma") {
        // SAFETY: FMA support was verified at runtime.
        return unsafe { compute_place_start_fma(l, t, r, b, center, angle) };
    }
    compute_place_start_inner(l, t, r, b, center, angle)
}

/// Use the same rounded value for the midpoint guard and placement. For
/// `|projection|` and `|half_span|` below 1000 the two float roundings together
/// shift the result by less than 0.0001. The wider 0.001 guard also covers
/// the polynomial error. Midpoints use the original Java expression.
#[inline]
pub(super) fn projected_start(projection: f64, half_span: f32) -> Option<i32> {
    if projection.abs() < 1000.0 && half_span.abs() < 1000.0 {
        let raw = projection - f64::from(half_span);
        let coord = round_ties_even_i32(raw);
        if (raw - f64::from(coord)).abs() < 0.499 {
            return Some(coord);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::room_center_f;
    use crate::rng::RandomStack;

    #[test]
    fn guarded_placement_rounding_keeps_midpoints_on_the_exact_path() {
        assert_eq!(projected_start(-3.0, 0.5), None);
        assert_eq!(projected_start(100.500_01, 0.0), None);
        assert_eq!(projected_start(-5.501_1, 0.0), Some(-6));
        assert_eq!(projected_start(-5.498_9, 0.0), Some(-5));
        assert_eq!(projected_start(20.1, 4.5), Some(16));
        assert_eq!(projected_start(1001.0, 3.0), None);
        assert_eq!(projected_start(f64::NAN, 0.0), None);
        assert_eq!(gate_exact(5, 3, 2), gate(5, 3, 2));
        assert_eq!(gate_exact(5, 6, 2), gate(5, 6, 2));
    }

    #[test]
    fn projected_wall_point_matches_exact_slope_at_quadrants_and_near_ties() {
        let mut rng = RandomStack::with_base_seed(0xAB17);
        for i in 0..256 {
            let left = rng.int_range(-48, 48);
            let top = rng.int_range(-48, 48);
            let bounds = Rect::new(
                left,
                top,
                left + rng.int_range(2, 16),
                top + rng.int_range(2, 16),
            );
            let center = room_center_f(bounds);
            let angle = if i < 60 {
                let boundary = f32::from(i / 3 - 6_i16) * 45.0;
                match i % 3 {
                    0 => boundary.next_down(),
                    1 => boundary,
                    _ => boundary.next_up(),
                }
            } else {
                rng.float_between(-360.0, 720.0)
            };
            let (a, dir, point, _, _) = compute_place_start(bounds, center, angle);
            let (exact_dir, mut exact_point) = compute_start_exact(a, bounds, center);
            if matches!(exact_dir, Direction::Top | Direction::Bottom) {
                exact_point.x = exact_point.x.clamp(bounds.left + 1, bounds.right - 1);
            } else {
                exact_point.y = exact_point.y.clamp(bounds.top + 1, bounds.bottom - 1);
            }
            assert_eq!(
                (dir, point),
                (exact_dir, exact_point),
                "angle={angle} bounds={bounds:?}"
            );
        }
    }
}
