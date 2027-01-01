//! Quadrant reduction and guarded trigonometry for room placement.

#![allow(clippy::inline_always)]

use super::{ANGLE_FACTOR, DEG_TO_RAD, PointF, compute_start_exact, gate, normalize_angle_360};
use crate::geometry::{Point, Rect};
use crate::room::Direction;

// A generic x86-64 build lowers each mul_add to a separate libm call.
// Dispatch once per polynomial and retain identical fused rounding.
#[inline]
fn evaluate(poly: impl FnOnce(f64) -> f64, x: f64) -> f64 {
    #[cfg(all(target_arch = "x86_64", not(target_feature = "fma")))]
    #[allow(unsafe_code)]
    if std::is_x86_feature_detected!("fma") {
        #[target_feature(enable = "fma")]
        unsafe fn fused(poly: impl FnOnce(f64) -> f64, x: f64) -> f64 {
            poly(x)
        }
        // SAFETY: FMA support was checked at runtime.
        return unsafe { fused(poly, x) };
    }
    poly(x)
}

/// Chebyshev minimax odd polynomial for `tan(x)` on `[-pi/4, pi/4]`
/// (max error `< 4.5e-13`, evaluated via Estrin's scheme with 0 `libm` calls).
#[inline(always)]
fn tan_small(x: f64) -> f64 {
    const C0: f64 = 1.000_000_000_000_423_7_f64;
    const C1: f64 = 0.333_333_333_167_321_44_f64;
    const C2: f64 = 0.133_333_344_042_791_12_f64;
    const C3: f64 = 0.053_967_985_763_402_136_f64;
    const C4: f64 = 0.021_872_914_518_770_62_f64;
    const C5: f64 = 0.008_837_883_054_100_869_f64;
    const C6: f64 = 0.003_707_964_397_370_073_f64;
    const C7: f64 = 0.001_120_853_422_746_993_2_f64;
    const C8: f64 = 0.001_197_252_889_287_812_2_f64;
    const C9: f64 = -0.000_412_231_115_361_085_f64;
    const C10: f64 = 0.000_445_520_276_780_049_3_f64;
    let x2 = x * x;
    let x4 = x2 * x2;
    let x8 = x4 * x4;
    let p01 = C1.mul_add(x2, C0);
    let p23 = C3.mul_add(x2, C2);
    let p45 = C5.mul_add(x2, C4);
    let p67 = C7.mul_add(x2, C6);
    let p89 = C9.mul_add(x2, C8);
    let q03 = p23.mul_add(x4, p01);
    let q47 = p67.mul_add(x4, p45);
    let q810 = C10.mul_add(x4, p89);
    let r07 = q47.mul_add(x8, q03);
    x * q810.mul_add(x8 * x8, r07)
}

/// Chebyshev minimax odd polynomial for `atan(t)` on `[-(sqrt(2)-1), sqrt(2)-1]`
/// (max error `< 1e-14`, evaluated via Estrin's scheme with 0 `libm` calls).
#[inline(always)]
fn atan_small(t: f64) -> f64 {
    const A0: f64 = 0.999_999_999_999_973_2_f64;
    const A1: f64 = -0.333_333_333_308_040_05_f64;
    const A2: f64 = 0.199_999_996_050_089_33_f64;
    const A3: f64 = -0.142_856_904_294_962_3_f64;
    const A4: f64 = 0.111_103_851_700_363_22_f64;
    const A5: f64 = -0.090_783_934_901_737_46_f64;
    const A6: f64 = 0.075_637_122_493_578_44_f64;
    const A7: f64 = -0.058_745_325_138_739_23_f64;
    const A8: f64 = 0.030_662_765_357_446_366_f64;
    let t2 = t * t;
    let t4 = t2 * t2;
    let t8 = t4 * t4;
    let p01 = A1.mul_add(t2, A0);
    let p23 = A3.mul_add(t2, A2);
    let p45 = A5.mul_add(t2, A4);
    let p67 = A7.mul_add(t2, A6);
    let q03 = p23.mul_add(t4, p01);
    let q47 = p67.mul_add(t4, p45);
    let r07 = q47.mul_add(t8, q03);
    t * A8.mul_add(t8 * t8, r07)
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

/// Exact float/double operation ordering of `Builder.angleBetweenPoints`.
#[inline]
pub(super) fn angle_between_points(from: PointF, to: PointF) -> f32 {
    const TAN_PI_8: f64 = 0.414_213_562_373_095_05_f64;
    const TAN_3PI_8: f64 = 2.414_213_562_373_095_f64;
    // Java first performs this division as float, then widens it to double.
    let slope = f64::from((to.y - from.y) / (to.x - from.x));
    if !slope.is_finite() {
        return angle_between_points_exact(slope, from.x, to.x);
    }
    let ax = slope.abs();
    let mag = if ax <= TAN_PI_8 {
        evaluate(atan_small, ax)
    } else if ax <= TAN_3PI_8 {
        std::f64::consts::FRAC_PI_4 + evaluate(atan_small, (ax - 1.0) / (ax + 1.0))
    } else {
        std::f64::consts::FRAC_PI_2 - evaluate(atan_small, 1.0 / ax)
    };
    let deg_f64 = ANGLE_FACTOR * (mag.copysign(slope) + std::f64::consts::FRAC_PI_2);
    // Guard against f64 -> f32 rounding midpoint ambiguity (±1024 ULPs vs <10 ULP poly err).
    let low29 = deg_f64.to_bits() & 0x1FFF_FFFF;
    if low29.wrapping_sub(0x1000_0000 - 1024) <= 2048 {
        return angle_between_points_exact(slope, from.x, to.x);
    }
    #[allow(clippy::cast_possible_truncation)]
    let mut angle = deg_f64 as f32;
    if from.x > to.x {
        angle -= 180.0;
    }
    angle
}

/// Reduce once to the nearest cardinal direction. Horizontal travel uses
/// the slope (tan), vertical travel uses its reciprocal (-tan of the offset).
#[inline]
#[allow(clippy::cast_possible_truncation)]
pub(super) fn compute_place_start(
    bounds: Rect,
    center: PointF,
    angle: f32,
) -> (f32, Direction, Point, f64, bool) {
    let angle = normalize_angle_360(angle);
    let degrees = f64::from(angle);
    let quadrant = ((degrees + 45.0) * (1.0 / 90.0)) as i32;
    let offset = degrees - 90.0 * f64::from(quadrant);
    let largest = bounds
        .left
        .unsigned_abs()
        .max(bounds.right.unsigned_abs())
        .max(bounds.top.unsigned_abs())
        .max(bounds.bottom.unsigned_abs());

    // Exact Java slope handling at quadrant boundaries and for large inputs.
    if largest < 1_000_000 && offset.abs() < 45.0 - 1e-6 {
        let tangent = evaluate(tan_small, offset * DEG_TO_RAD);
        let vertical = quadrant & 1 == 0;
        let (dir, edge) = match quadrant & 3 {
            0 => (Direction::Top, bounds.top),
            1 => (Direction::Right, bounds.right),
            2 => (Direction::Bottom, bounds.bottom),
            _ => (Direction::Left, bounds.left),
        };
        let (along, across, slope) = if vertical {
            (center.y, center.x, -tangent)
        } else {
            (center.x, center.y, tangent)
        };
        let raw = f64::from(across) + (f64::from(edge) - f64::from(along)) * slope;
        // Away from a half integer, nearest-even is identical to Math.round.
        let rounded = raw.round_ties_even();
        if (raw - rounded).abs() < 0.5 - 1e-7 {
            let coord = rounded as i32;
            let point = if vertical {
                Point::new(gate(bounds.left + 1, coord, bounds.right - 1), edge)
            } else {
                Point::new(edge, gate(bounds.top + 1, coord, bounds.bottom - 1))
            };
            return (angle, dir, point, slope, true);
        }
    }

    let (dir, mut point) = compute_start_exact(angle, bounds, center);
    if matches!(dir, Direction::Top | Direction::Bottom) {
        point.x = gate(
            bounds.left.wrapping_add(1),
            point.x,
            bounds.right.wrapping_sub(1),
        );
    } else {
        point.y = gate(
            bounds.top.wrapping_add(1),
            point.y,
            bounds.bottom.wrapping_sub(1),
        );
    }
    (angle, dir, point, 0.0, false)
}

/// Use the same rounded value for the midpoint guard and placement. For
/// `|projection|` and `|half_span|` below 1000 the two float roundings together
/// shift the result by less than 0.0001. The wider 0.001 guard also covers
/// the polynomial error. Midpoints use the original Java expression.
#[inline]
#[allow(clippy::cast_possible_truncation)]
pub(super) fn projected_start(projection: f64, half_span: f32) -> Option<i32> {
    let raw = projection - f64::from(half_span);
    let rounded = raw.round_ties_even();
    if projection.abs() < 1000.0 && half_span.abs() < 1000.0 && (raw - rounded).abs() < 0.499 {
        Some(rounded as i32)
    } else {
        None
    }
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
