//! Differential unit parity tests for `aarch64` NEON exact-order neighbour
//! scan (`builder_neighbours_neon`).

#![allow(clippy::cast_possible_truncation)]

use super::{try_find_neighbours_flat_neon, try_find_neighbours_neon};
use crate::builder::flat_graph::add_neighbour_flat;
use crate::flat_abi::FlatRoomMeta;
use crate::flat_scratch::{BuilderGraphScratch, MAX_FLAT_ROOMS};
use crate::geometry::Rect;
use crate::rng::RandomStack;
use crate::room::{ConnectionRoomKind, Room, add_neighbour};

fn scalar_find_neighbours_ref(rooms: &mut [Room], order: &[usize]) {
    for i in 0..order.len().saturating_sub(1) {
        let first = order[i];
        let a = rooms[first].bounds;
        for &second in &order[i + 1..] {
            let b = rooms[second].bounds;
            if a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom {
                let (il, ir) = (a.left.max(b.left), a.right.min(b.right));
                let (it, ib) = (a.top.max(b.top), a.bottom.min(b.bottom));
                if (il == ir && ib.wrapping_sub(it) >= 2) || (it == ib && ir.wrapping_sub(il) >= 2)
                {
                    add_neighbour(rooms, first, second);
                }
            }
        }
    }
}

fn make_rooms(bounds: &[Rect]) -> Vec<Room> {
    bounds
        .iter()
        .map(|&b| {
            let mut r = Room::connection(ConnectionRoomKind::Tunnel);
            r.bounds = b;
            r
        })
        .collect()
}

fn make_flat_scratch(bounds: &[Rect]) -> BuilderGraphScratch {
    let mut s = BuilderGraphScratch {
        room_count: bounds.len() as u8,
        ..BuilderGraphScratch::default()
    };
    for (idx, &b) in bounds.iter().enumerate() {
        s.rooms[idx] = FlatRoomMeta {
            bounds: [b.left, b.top, b.right, b.bottom],
            aux_index: idx as u32,
            ..FlatRoomMeta::default()
        };
    }
    s
}

#[test]
fn neon_find_neighbours_and_flat_match_scalar_exact_order() {
    let mut rng = RandomStack::with_base_seed(0x4E16_B045);

    // Out-of-range length guard checks.
    let mut one_room = vec![Room::connection(ConnectionRoomKind::Tunnel)];
    assert!(!try_find_neighbours_neon(&mut one_room, &[0]));
    let mut over64: Vec<Room> = (0..65)
        .map(|_| Room::connection(ConnectionRoomKind::Tunnel))
        .collect();
    let order65: Vec<usize> = (0..65).collect();
    assert!(!try_find_neighbours_neon(&mut over64, &order65));
    let mut empty_scratch = BuilderGraphScratch::default();
    assert!(try_find_neighbours_flat_neon(&mut empty_scratch, &[0]).is_none());
    let over_flat = [0_u8; MAX_FLAT_ROOMS + 1];
    assert!(try_find_neighbours_flat_neon(&mut empty_scratch, &over_flat).is_none());

    // Extreme boundary coordinates (`i32::MIN`, `i32::MAX`, `i16` boundary, wrapping sub).
    let extreme_bounds = [
        Rect::new(i32::MIN, 0, i32::MIN + 4, 4),
        Rect::new(i32::MIN + 4, 0, i32::MIN + 8, 4),
        Rect::new(-16384, -16384, 16383, 16383),
        Rect::new(0, -2_000_000_000, 10, 2_000_000_000),
        Rect::new(10, -2_000_000_000, 20, 2_000_000_000), // wrapping sub < 0 -> NOT neighbours
        Rect::new(0, 0, 4, 4),
        Rect::new(4, 3, 8, 7), // overlap height 1 -> NOT neighbours
        Rect::new(4, 2, 8, 6), // overlap height 2 -> neighbours with room 5
        Rect::new(i32::MAX - 4, 0, i32::MAX, 4),
    ];
    let extreme_order: Vec<usize> = (0..extreme_bounds.len()).collect();
    let (mut ext_ref, mut ext_got) = (make_rooms(&extreme_bounds), make_rooms(&extreme_bounds));
    scalar_find_neighbours_ref(&mut ext_ref, &extreme_order);
    assert!(try_find_neighbours_neon(&mut ext_got, &extreme_order));
    assert_eq!(ext_got, ext_ref, "extreme bounds mismatch");

    // 192 cases spanning n = 2..=64 (case 0 hits exact `i16` fast-path bounds `[-16384, 16383]`).
    for case in 0..192_usize {
        let n = 2 + (case % 63);
        let bounds: Vec<Rect> = if case == 0 {
            vec![
                Rect::new(-16384, -16384, 0, 16383),
                Rect::new(0, -16384, 16383, 16383),
            ]
        } else {
            (0..n)
                .map(|_| {
                    let (x, y) = (rng.int_range(-12, 12), rng.int_range(-12, 12));
                    Rect::new(x, y, x + rng.int_range(2, 6), y + rng.int_range(2, 6))
                })
                .collect()
        };
        let mut order: Vec<usize> = (0..n).collect();
        if case & 1 == 1 {
            order.reverse();
        }
        let active: Vec<u8> = order.iter().map(|&id| id as u8).collect();
        let (mut ref_rooms, mut got_rooms) = (make_rooms(&bounds), make_rooms(&bounds));
        scalar_find_neighbours_ref(&mut ref_rooms, &order);
        assert!(try_find_neighbours_neon(&mut got_rooms, &order));
        assert_eq!(
            got_rooms, ref_rooms,
            "Room neighbours mismatch case={case} n={n}"
        );

        // Compare `try_find_neighbours_flat_neon` against scalar flat reference
        // including exact `nb_list` insertion order and `nb_mask` (up to `MAX_FLAT_ROOMS`).
        if n <= MAX_FLAT_ROOMS {
            let mut ref_flat = make_flat_scratch(&bounds);
            let mut got_flat = make_flat_scratch(&bounds);
            let mut ref_res = Ok(());
            'outer: for i in 0..n - 1 {
                let first = usize::from(active[i]);
                let a = bounds[first];
                for &sec_u8 in &active[i + 1..] {
                    let second = usize::from(sec_u8);
                    let b = bounds[second];
                    if a.left <= b.right
                        && b.left <= a.right
                        && a.top <= b.bottom
                        && b.top <= a.bottom
                    {
                        let (il, ir) = (a.left.max(b.left), a.right.min(b.right));
                        let (it, ib) = (a.top.max(b.top), a.bottom.min(b.bottom));
                        if (il == ir && ib.wrapping_sub(it) >= 2)
                            || (it == ib && ir.wrapping_sub(il) >= 2)
                        {
                            if let Err(e) = add_neighbour_flat(&mut ref_flat, first, second) {
                                ref_res = Err(e);
                                break 'outer;
                            }
                        }
                    }
                }
            }
            let got_res = try_find_neighbours_flat_neon(&mut got_flat, &active).unwrap();
            assert_eq!(got_res, ref_res, "flat Result mismatch case={case} n={n}");
            if ref_res.is_ok() {
                assert_eq!(got_flat.nb_len[..n], ref_flat.nb_len[..n]);
                assert_eq!(got_flat.nb_mask[..n], ref_flat.nb_mask[..n]);
                for r in 0..n {
                    let len = usize::from(ref_flat.nb_len[r]);
                    assert_eq!(
                        got_flat.nb_list[r][..len],
                        ref_flat.nb_list[r][..len],
                        "flat nb_list order mismatch case={case} room={r}"
                    );
                }
            }
        }
    }
}
