//! Scan 16 or 32 regular-floor room bounds at a time. Saturating coordinates
//! into bytes preserves comparisons against any interior point of this range.
//! Distances and tie ordering still use the original rectangles.

#![allow(unsafe_code, clippy::cast_possible_truncation)]

use crate::geometry::{Point, Rect};
use crate::room::Direction;

use super::CollisionSoa;

const CAP: usize = 48;

pub(crate) struct PackedBounds {
    pub(crate) retry: super::retry::Spaces,
    left: [i8; CAP],
    top: [i8; CAP],
    right: [i8; CAP],
    bottom: [i8; CAP],
}

impl PackedBounds {
    pub(super) const fn new() -> Self {
        Self {
            retry: super::retry::Spaces::new(),
            left: [i8::MAX; CAP],
            top: [0; CAP],
            right: [0; CAP],
            bottom: [0; CAP],
        }
    }

    #[inline]
    pub(super) fn clear(&mut self) {
        // One impossible edge per lane suffices to suppress hits and touches.
        self.retry.invalidate();
        self.left.fill(i8::MAX);
    }

    #[inline]
    pub(super) fn set(&mut self, i: usize, rect: Rect) {
        if i < CAP {
            self.retry.invalidate();
            let byte = |v: i32| v.clamp(-128, 127) as i8;
            self.left[i] = byte(rect.left);
            self.top[i] = byte(rect.top);
            self.right[i] = byte(rect.right);
            self.bottom[i] = byte(rect.bottom);
        }
    }

    #[inline]
    pub(super) fn remove(&mut self, i: usize) {
        if i < CAP {
            self.retry.invalidate();
            self.left[i] = i8::MAX;
        }
    }
}

impl Default for PackedBounds {
    fn default() -> Self {
        Self::new()
    }
}

// A wall touching the start from behind clips space to the requested half.
// Two opposite walls collapse it altogether. A corner needs normal clipping
// because it can consume a tie-breaking RNG draw before either wall.
const BACK: u8 = 1;
const FRONT: u8 = 2;
const CORNER: u8 = 4;
#[cfg(any(
    test,
    target_arch = "aarch64",
    not(all(target_arch = "x86_64", target_feature = "avx2"))
))]
const INSIDE: u8 = 8;

#[cfg(target_arch = "aarch64")]
#[path = "builder_compact_neon.rs"]
mod neon;
#[cfg(target_arch = "aarch64")]
pub(crate) use neon::filter;

#[cfg(target_arch = "x86_64")]
#[path = "builder_compact_x86.rs"]
mod x86;

#[inline]
pub(crate) fn can_scan(soa: &CollisionSoa, start: Point, radius: i32) -> bool {
    // Saturating a coordinate to +/-127 cannot change hit, half, or contact
    // when the search box lies inside those limits. Saturating subtraction
    // preserves comparisons with zero and strict comparisons with radius.
    soa.len() <= CAP
        && (1..=127).contains(&radius)
        && start.x.unsigned_abs().max(start.y.unsigned_abs()) <= (127 - radius).cast_unsigned()
}

#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn filter(
    soa: &CollisionSoa,
    start: Point,
    radius: i32,
    space: Rect,
    dir: Direction,
    out: &mut [u64],
) -> Option<(usize, Rect)> {
    debug_assert!(can_scan(soa, start, radius));
    x86::filter(soa, start, radius as i8, space, dir, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder_simd::{FILTER_OUT_SLACK, filter_and_distance_keys_scalar};

    #[test]
    fn saturation_and_swapping_across_the_capacity_boundary_preserve_keys() {
        let mut soa = CollisionSoa::new();
        let start = Point::new(111, -111);
        let space = Rect::new(95, -127, 127, -95);
        let filler = Rect::new(127, -250, 300, -90);
        soa.fill_from_iter(std::iter::repeat_n(filler, CAP + 1));
        soa.set(15, Rect::new(-250, -300, 101, -102));
        soa.set(31, Rect::new(113, -125, 300, -88));
        soa.set(47, Rect::new(107, -102, 120, 200));
        soa.set(48, Rect::new(105, -180, 114, -122));
        assert!(!can_scan(&soa, start, 16));
        soa.set(0, Rect::default());
        assert!(can_scan(&soa, start, 16));
        assert!(!can_scan(&soa, start, 17));
        for len in [CAP + 1, 48, 33, 32, 18, 17, 16, 2] {
            soa.truncate(len);
            let mut expected = [0; CAP + FILTER_OUT_SLACK];
            let mut actual = [0; CAP + FILTER_OUT_SLACK];
            let count = filter_and_distance_keys_scalar(&soa, start, space, &mut expected).unwrap();
            let result = filter(&soa, start, 16, space, Direction::Left, &mut actual);
            assert_eq!(result, Some((count, space)));
            assert_eq!(&actual[..count], &expected[..count]);
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_direct_i8_distances_match_sse2_and_scalar_across_1024_cases() {
        let mut rng = crate::rng::RandomStack::with_base_seed(0xC049_AC71);
        let mut soa = CollisionSoa::new();
        let dirs = [
            Direction::Left,
            Direction::Right,
            Direction::Top,
            Direction::Bottom,
        ];
        for case in 0..1024_usize {
            let len = case % (CAP + 1);
            let r = if case % 16 == 0 {
                127
            } else {
                rng.int_range(1, 32)
            };
            let lim = 127 - r;
            let start = Point::new(rng.int_range(-lim, lim), rng.int_range(-lim, lim));
            let space = Rect::new(start.x - r, start.y - r, start.x + r, start.y + r);
            soa.fill_from_iter((0..len).map(|j| match (j, case % 8) {
                (0, 0 | 4) => Rect::new(start.x, start.y - 3, start.x + 5, start.y + 4),
                (1, 0) => Rect::new(start.x - 5, start.y - 3, start.x, start.y + 4),
                _ => {
                    let (x, y) = (rng.int_range(-160, 160), rng.int_range(-160, 160));
                    Rect::new(x, y, x + rng.int_range(1, 40), y + rng.int_range(1, 40))
                }
            }));
            let dir = dirs[case & 3];
            let [mut avx_o, mut sse_o, mut ref_o] = [[0_u64; CAP + FILTER_OUT_SLACK]; 3];
            let avx = filter(&soa, start, r, space, dir, &mut avx_o);
            let sse = x86::filter_sse2(&soa, start, r as i8, space, dir, &mut sse_o);
            assert_eq!(avx, sse, "case={case}");
            if let Some((kept, eff)) = avx {
                assert_eq!(&avx_o[..kept], &sse_o[..kept], "case={case}");
                let exp = filter_and_distance_keys_scalar(&soa, start, eff, &mut ref_o);
                assert_eq!(exp, Some(kept), "case={case}");
                assert_eq!(&avx_o[..kept], &ref_o[..kept], "case={case}");
            } else {
                assert_eq!(
                    filter_and_distance_keys_scalar(&soa, start, space, &mut ref_o),
                    None
                );
            }
        }
    }
}
