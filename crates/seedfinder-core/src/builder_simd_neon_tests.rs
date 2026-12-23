//! Differential unit parity tests for `aarch64` NEON half-space pre-clipping
//! and opposite-face zero-sliver collapse (`builder_simd_neon`).

#![allow(clippy::cast_possible_truncation)]

use super::{filter_and_distance_keys_half_space_neon, half_space_for_dir, sliver_for_axis};
use crate::builder_simd::{
    FILTER_OUT_SLACK, filter_and_distance_keys_scalar, filter_and_distance_keys_soa,
};
use crate::builder_soa::CollisionSoa;
use crate::builder_sort::sort_collision_keys;
use crate::geometry::{Point, Rect};
use crate::rng::RandomStack;
use crate::room::Direction;

fn clip_ref(
    soa: &CollisionSoa,
    start: Point,
    keys: &[u64],
    mut sp: Rect,
    rng: &mut RandomStack,
) -> Rect {
    for &k in keys {
        let b = soa.rects[(k as usize) & 0xFFFF];
        if sp.left >= b.right || sp.right <= b.left || sp.top >= b.bottom || sp.bottom <= b.top {
            continue;
        }
        let wd = if b.left >= start.x {
            sp.right
                .wrapping_sub(b.left)
                .wrapping_mul(sp.height().wrapping_add(1))
        } else if b.right <= start.x {
            b.right
                .wrapping_sub(sp.left)
                .wrapping_mul(sp.height().wrapping_add(1))
        } else {
            i32::MAX
        };
        let hd = if b.top >= start.y {
            sp.bottom
                .wrapping_sub(b.top)
                .wrapping_mul(sp.width().wrapping_add(1))
        } else if b.bottom <= start.y {
            b.bottom
                .wrapping_sub(sp.top)
                .wrapping_mul(sp.width().wrapping_add(1))
        } else {
            i32::MAX
        };
        if wd < hd || (wd == hd && rng.int_bound(2) == 0) {
            if b.left >= start.x && b.left < sp.right {
                sp.right = b.left;
            }
            if b.right <= start.x && b.right > sp.left {
                sp.left = b.right;
            }
        } else {
            if b.top >= start.y && b.top < sp.bottom {
                sp.bottom = b.top;
            }
            if b.bottom <= start.y && b.bottom > sp.top {
                sp.top = b.bottom;
            }
        }
        if sp.left >= sp.right || sp.top >= sp.bottom {
            break;
        }
    }
    sp
}

fn assert_half_space_parity(
    soa: &CollisionSoa,
    start: Point,
    space: Rect,
    got: Option<(usize, Rect)>,
    buf: &mut [u64],
    expected_full: Option<usize>,
    ref_full: &[u64],
) {
    assert_eq!(got.is_some(), expected_full.is_some());
    if let (Some((kept, eff_space)), Some(exp_kept)) = (got, expected_full) {
        sort_collision_keys(&mut buf[..kept]);
        if eff_space == space {
            assert_eq!(kept, exp_kept);
            assert_eq!(&buf[..kept], &ref_full[..exp_kept]);
        } else if eff_space.is_empty() {
            assert_eq!(kept, 0);
        } else {
            let mut ref_half = vec![0_u64; soa.rects.len() + FILTER_OUT_SLACK];
            let exp_half = filter_and_distance_keys_scalar(soa, start, eff_space, &mut ref_half)
                .expect("half-space cannot be strictly inside when full space is not");
            sort_collision_keys(&mut ref_half[..exp_half]);
            assert_eq!(kept, exp_half);
            assert_eq!(&buf[..kept], &ref_half[..exp_half]);
        }
        let mut r_got = RandomStack::with_base_seed(0xC11F_0001);
        let mut r_ref = RandomStack::with_base_seed(0xC11F_0001);
        assert_eq!(
            clip_ref(soa, start, &buf[..kept], eff_space, &mut r_got),
            clip_ref(soa, start, &ref_full[..exp_kept], space, &mut r_ref),
        );
        assert_eq!(r_got.int_bound(1_000_000), r_ref.int_bound(1_000_000));
    }
}

#[test]
fn neon_half_space_filter_matches_scalar_across_split_sliver_fallback_and_inside() {
    let mut rng = RandomStack::with_base_seed(0x4E04_50A1);
    let mut soa = CollisionSoa::new();
    let dirs = [
        Direction::All,
        Direction::Left,
        Direction::Top,
        Direction::Right,
        Direction::Bottom,
    ];
    let mut saw_split = [false; 4];
    let mut saw_sliver = [false; 4];
    let mut saw_fallback = [false; 4];
    let mut saw_inside = false;

    // 256 randomized + structured cases (<= 1,024 budget), including lengths up
    // to 76 (> 64 fallback), single-edge touch on each of the 4 sides, opposite-
    // face sandwiches, corner touches, and strict containment.
    for case in 0..256_usize {
        let n = if case >= 250 {
            66 + (case - 250) * 2
        } else {
            case % 65
        };
        let start = Point::new(rng.int_range(-20, 20), rng.int_range(-20, 20));
        let space = Rect::new(start.x - 16, start.y - 16, start.x + 16, start.y + 16);
        let bounds: Vec<Rect> = (0..n)
            .map(|idx| match (idx, case % 7) {
                (0, 0) => Rect::new(start.x, start.y - 3, start.x + 6, start.y + 4),
                (0, 1) => Rect::new(start.x - 4, start.y, start.x + 5, start.y + 6),
                (0, 2) => Rect::new(start.x - 6, start.y - 3, start.x, start.y + 4),
                (0, 3) => Rect::new(start.x - 4, start.y - 6, start.x + 5, start.y),
                (0, 4) => Rect::new(start.x, start.y, start.x + 5, start.y + 5), // corner touch
                (0, 5) => Rect::new(start.x - 4, start.y - 2, start.x, start.y + 2),
                (1, 5) => Rect::new(start.x, start.y - 2, start.x + 4, start.y + 2),
                (0, 6) => Rect::new(start.x - 2, start.y - 4, start.x + 2, start.y),
                (1, 6) => Rect::new(start.x - 2, start.y, start.x + 2, start.y + 4),
                _ => {
                    let x = rng.int_range(-26, 26);
                    let y = rng.int_range(-26, 26);
                    Rect::new(x, y, x + rng.int_range(1, 14), y + rng.int_range(1, 14))
                }
            })
            .collect();
        soa.fill_from_iter(bounds.iter().copied());

        let mut ref_buf = vec![0_u64; n + FILTER_OUT_SLACK];
        let expected = filter_and_distance_keys_scalar(&soa, start, space, &mut ref_buf);
        if expected.is_none() {
            saw_inside = true;
        }
        let mut sorted_ref = ref_buf.clone();
        if let Some(k) = expected {
            sort_collision_keys(&mut sorted_ref[..k]);
        }

        // Plain non-half-space NEON filter must preserve exact unsorted order.
        let mut plain_buf = vec![0_u64; n + FILTER_OUT_SLACK];
        let plain_got = filter_and_distance_keys_soa(&soa, start, space, &mut plain_buf);
        assert_eq!(plain_got, expected, "plain filter case={case}");
        if let Some(k) = expected {
            assert_eq!(&plain_buf[..k], &ref_buf[..k], "plain keys case={case}");
        }

        for (di, &dir) in dirs.iter().enumerate() {
            let mut buf = vec![0_u64; n + FILTER_OUT_SLACK];
            let got = filter_and_distance_keys_half_space_neon(&soa, start, space, dir, &mut buf);
            if di == 0 {
                assert_eq!(got.map(|(k, _)| k), expected);
                if let Some(k) = expected {
                    assert_eq!(&buf[..k], &ref_buf[..k]);
                }
            } else {
                if let Some((_, eff)) = got {
                    if eff == space {
                        saw_fallback[di - 1] = true;
                    } else if eff == sliver_for_axis(space, start, di == 1 || di == 3) {
                        saw_sliver[di - 1] = true;
                    } else {
                        assert_eq!(eff, half_space_for_dir(space, start, di as u8));
                        saw_split[di - 1] = true;
                    }
                }
                assert_half_space_parity(&soa, start, space, got, &mut buf, expected, &sorted_ref);
            }
        }
    }

    assert!(saw_inside, "expected strict-containment");
    assert!(saw_split.iter().all(|&s| s), "expected split for 4 dirs");
    assert!(saw_sliver.iter().all(|&s| s), "expected sliver for 4 dirs");
    assert!(saw_fallback.iter().all(|&s| s), "expected fb for 4 dirs");
}
