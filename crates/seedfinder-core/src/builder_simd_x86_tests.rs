//! Differential tests for x86-64 AVX-512 and AVX2 builder SIMD kernels.

use super::filter_avx512;
use crate::builder_neighbours_x86::{find_neighbours_avx2, find_neighbours_avx512};
use crate::builder_simd::{FILTER_OUT_SLACK, filter_and_distance_keys_scalar};
use crate::builder_simd_avx2::filter_avx2;
use crate::builder_soa::CollisionSoa;
use crate::builder_sort::sort_collision_keys;
use crate::geometry::{Point, Rect};
use crate::rng::RandomStack;
use crate::room::{ConnectionRoomKind, Room, add_neighbour};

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
        } else {
            let mut ref_half = vec![0_u64; soa.rects.len() + FILTER_OUT_SLACK];
            let exp_half =
                filter_and_distance_keys_scalar(soa, start, eff_space, &mut ref_half).unwrap();
            sort_collision_keys(&mut ref_half[..exp_half]);
            assert_eq!(kept, exp_half);
            assert_eq!(&buf[..kept], &ref_half[..exp_half]);
        }
    }
}

#[test]
fn avx512_and_avx2_builder_kernels_match_scalar() {
    let mut rng = RandomStack::with_base_seed(0xB01D_EA57);
    let mut soa = CollisionSoa::new();
    for case in 0..128 {
        let n = case % 65;
        let start = Point::new(rng.int_range(-20, 20), rng.int_range(-20, 20));
        let space = Rect::new(start.x - 16, start.y - 16, start.x + 16, start.y + 16);
        let bounds: Vec<Rect> = (0..n)
            .map(|idx| {
                if idx == 0 && case % 3 == 0 {
                    // Force boundary contact on `start` to exercise both half-space hit & fallback.
                    Rect::new(start.x, start.y - 3, start.x + 6, start.y + 4)
                } else {
                    let x = rng.int_range(-25, 25);
                    let y = rng.int_range(-25, 25);
                    Rect::new(x, y, x + rng.int_range(1, 14), y + rng.int_range(1, 14))
                }
            })
            .collect();
        soa.fill_from_iter(bounds.iter().copied());
        let mut ref_buf = vec![0_u64; n + FILTER_OUT_SLACK];
        let expected = filter_and_distance_keys_scalar(&soa, start, space, &mut ref_buf);
        let mut sorted_ref = ref_buf.clone();
        if let Some(k) = expected {
            sort_collision_keys(&mut sorted_ref[..k]);
        }

        for dir in 0_u8..=4 {
            if std::is_x86_feature_detected!("avx512f") {
                let mut buf = vec![0_u64; n + FILTER_OUT_SLACK];
                let got = unsafe { filter_avx512(&soa, start, space, dir, &mut buf) };
                if dir == 0 {
                    assert_eq!(got.map(|(k, _)| k), expected);
                    if let Some(k) = expected {
                        assert_eq!(&buf[..k], &ref_buf[..k]);
                    }
                } else {
                    assert_half_space_parity(
                        &soa,
                        start,
                        space,
                        got,
                        &mut buf,
                        expected,
                        &sorted_ref,
                    );
                }
            }
            if std::is_x86_feature_detected!("avx2") {
                let mut buf = vec![0_u64; n + FILTER_OUT_SLACK];
                let got = unsafe { filter_avx2(&soa, start, space, dir, &mut buf) };
                if dir == 0 {
                    assert_eq!(got.map(|(k, _)| k), expected);
                    if let Some(k) = expected {
                        assert_eq!(&buf[..k], &ref_buf[..k]);
                    }
                } else {
                    assert_half_space_parity(
                        &soa,
                        start,
                        space,
                        got,
                        &mut buf,
                        expected,
                        &sorted_ref,
                    );
                }
            }
        }

        if (2..=64).contains(&n) {
            let make_rooms = || -> Vec<Room> {
                bounds
                    .iter()
                    .map(|&b| {
                        let mut r = Room::connection(ConnectionRoomKind::Tunnel);
                        r.bounds = b;
                        r
                    })
                    .collect()
            };
            let order: Vec<usize> = (0..n).collect();
            let mut ref_rooms = make_rooms();
            for i in 0..n - 1 {
                let a = ref_rooms[i].bounds;
                for j in i + 1..n {
                    let b = ref_rooms[j].bounds;
                    if a.left <= b.right
                        && b.left <= a.right
                        && a.top <= b.bottom
                        && b.top <= a.bottom
                    {
                        let il = a.left.max(b.left);
                        let ir = a.right.min(b.right);
                        let it = a.top.max(b.top);
                        let ib = a.bottom.min(b.bottom);
                        if (il == ir && ib - it >= 2) || (it == ib && ir - il >= 2) {
                            add_neighbour(&mut ref_rooms, i, j);
                        }
                    }
                }
            }
            if std::is_x86_feature_detected!("avx512f") {
                let mut got = make_rooms();
                unsafe { find_neighbours_avx512(&mut got, &order) };
                assert_eq!(got, ref_rooms);
            }
            if std::is_x86_feature_detected!("avx2") {
                let mut got = make_rooms();
                unsafe { find_neighbours_avx2(&mut got, &order) };
                assert_eq!(got, ref_rooms);
            }
        }
    }
}
