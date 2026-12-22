//! Differential unit parity tests for `aarch64` NEON cellular clustering
//! (`patch_cluster_neon`) and 16x16 8-connected wavefront connectivity
//! (`patch_connect` + `patch_connect_neon`).

#![allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]

use super::{clustering_interior_rows_neon, try_clustering_16x16_neon};
use crate::geometry::PathFinder;
use crate::patch_connect::{FastCheck16, is_single_contiguous_run, precheck_open_rows_16x16};
use crate::patch_connect_neon::wavefront_16x16_neon;
use crate::rng::JavaRandom;

/// Direct cell-by-cell reference implementation of one `Patch.generate`
/// cellular clustering pass (`count * 2 >= area`).
fn scalar_clustering_pass_ref(rows: &[u64], width: usize, height: usize) -> Vec<u64> {
    let mut out = vec![0_u64; height];
    for (y, out_slot) in out.iter_mut().enumerate() {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(height - 1);
        let row_cnt = y1 - y0 + 1;
        let mut out_row = 0_u64;
        for x in 0..width {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(width - 1);
            let area = row_cnt * (x1 - x0 + 1);
            let mut count = 0_usize;
            for &r in &rows[y0..=y1] {
                for nx in x0..=x1 {
                    count += usize::from(((r >> nx) & 1) != 0);
                }
            }
            if count * 2 >= area {
                out_row |= 1_u64 << x;
            }
        }
        *out_slot = out_row;
    }
    out
}

/// Queue-based BFS reference (`PathFinder::build_distance_map`) for 8-connected
/// open-cell reachability, including impassable-start expansion semantics.
fn bfs_open_rows_connected_ref(
    open_rows: &[u64],
    width: usize,
    start_x: usize,
    start_y: usize,
) -> bool {
    let height = open_rows.len();
    let mut passable = vec![false; width * height];
    for (y, &row) in open_rows.iter().enumerate() {
        for x in 0..width {
            passable[y * width + x] = ((row >> x) & 1) != 0;
        }
    }
    let mut finder = PathFinder::new(width as i32, height as i32);
    finder.build_distance_map(start_y * width + start_x, &passable);
    passable
        .iter()
        .zip(&finder.distance)
        .all(|(&is_open, &dist)| !is_open || dist != i32::MAX)
}

#[test]
fn clustering_16x16_neon_matches_scalar_all_dims_and_passes() {
    let mut rng = JavaRandom::new(0xC105_7E41);

    // Exhaustive width x height coverage across 2..=16 (225 cases) plus edge
    // rejection checks for out-of-range dimensions and non-positive passes.
    let mut dummy = [0_u64; 17];
    assert!(!try_clustering_16x16_neon(&mut dummy[..4], 1, 4, 1));
    assert!(!try_clustering_16x16_neon(&mut dummy[..4], 17, 4, 1));
    assert!(!try_clustering_16x16_neon(&mut dummy[..1], 4, 1, 1));
    assert!(!try_clustering_16x16_neon(&mut dummy[..17], 4, 17, 1));
    assert!(!try_clustering_16x16_neon(&mut dummy[..4], 4, 4, 0));

    for width in 2..=16_usize {
        let mask = if width == 16 {
            u64::from(u16::MAX)
        } else {
            (1_u64 << width) - 1
        };
        for height in 2..=16_usize {
            let passes = 1 + (width + height) as i32 % 4;
            // Include dirty upper bits above `width` to confirm masking.
            let raw: Vec<u64> = (0..height)
                .map(|_| rng.next_i64().cast_unsigned())
                .collect();
            let mut got = raw.clone();
            assert!(try_clustering_16x16_neon(&mut got, width, height, passes));

            let mut expected: Vec<u64> = raw.iter().map(|&r| r & mask).collect();
            for _ in 0..passes {
                expected = scalar_clustering_pass_ref(&expected, width, height);
            }
            assert_eq!(
                got, expected,
                "16x16 mismatch w={width} h={height} p={passes}"
            );
        }
    }

    // Additional randomized cases covering sparse, dense, alternating, and all-0/all-1.
    for case in 0..256_usize {
        let width = 2 + (case % 15);
        let height = 2 + ((case / 15) % 15);
        let mask = (1_u64 << width) - 1;
        let passes = 1 + (case % 5) as i32;
        let init: Vec<u64> = (0..height)
            .map(|y| match case % 4 {
                0 => 0,
                1 => mask,
                2 => (0x5555_u64 >> (y & 1)) & mask,
                _ => rng.next_i64().cast_unsigned() & mask,
            })
            .collect();
        let mut got = init.clone();
        assert!(try_clustering_16x16_neon(&mut got, width, height, passes));
        let mut expected = init;
        for _ in 0..passes {
            expected = scalar_clustering_pass_ref(&expected, width, height);
        }
        assert_eq!(got, expected, "randomized 16x16 case={case}");
    }
}

#[test]
fn clustering_interior_rows_neon_matches_scalar_up_to_64() {
    let mut rng = JavaRandom::new(0x147E_A109);
    let widths = [2, 3, 7, 15, 16, 17, 31, 32, 33, 63, 64];
    let heights = [2, 3, 4, 5, 6, 7, 8, 9, 17, 18, 33, 64];

    for &width in &widths {
        let mask = if width == 64 {
            u64::MAX
        } else {
            (1_u64 << width) - 1
        };
        for &height in &heights {
            let rows: Vec<u64> = (0..height)
                .map(|_| rng.next_i64().cast_unsigned() & mask)
                .collect();
            let mut next_rows = vec![0xDEAD_BEEF_u64; height];
            let done = clustering_interior_rows_neon(&rows, &mut next_rows, width, height);
            let expected_done = if height < 4 { 0 } else { (height - 2) & !1 };
            assert_eq!(done, expected_done, "done count w={width} h={height}");

            let expected = scalar_clustering_pass_ref(&rows, width, height);
            assert_eq!(
                &next_rows[1..=done],
                &expected[1..=done],
                "interior mismatch w={width} h={height}"
            );
            // Border and unprocessed tail rows must remain untouched.
            assert_eq!(next_rows[0], 0xDEAD_BEEF_u64);
            for &untouched in &next_rows[1 + done..] {
                assert_eq!(untouched, 0xDEAD_BEEF_u64);
            }
        }
    }
}

#[test]
fn patch_connect_precheck_and_neon_wavefront_match_bfs() {
    // Verify `is_single_contiguous_run` exhaustively on 1..=255 and boundary 16-bit masks.
    for m in 1_u32..=255 {
        let lo = m.trailing_zeros();
        let hi = m.ilog2();
        let expected = m.count_ones() == (hi - lo + 1);
        assert_eq!(is_single_contiguous_run(m), expected, "mask={m:#b}");
    }
    assert!(is_single_contiguous_run(0xFFFF));
    assert!(is_single_contiguous_run(0x8000));
    assert!(!is_single_contiguous_run(0x8001));

    let mut rng = JavaRandom::new(0xC044_EC70);

    // Edge & structured shapes across widths 1..=16 and heights 1..=16, including
    // row-7/row-8 boundary crossing, impassable start, empty, single-cell, spiral,
    // diagonal-only bridge, and isolated corners (<= 1,024 total cases).
    let check_case = |rows: &[u64], w: usize, sx: usize, sy: usize, label: &str| {
        let expected = bfs_open_rows_connected_ref(rows, w, sx, sy);
        let pre = precheck_open_rows_16x16(rows, w, sx, sy);
        let got_split = match pre {
            FastCheck16::Done(res) => res,
            FastCheck16::Continue(buf) => wavefront_16x16_neon(&buf, rows.len(), sx, sy),
        };
        let got_full = PathFinder::all_open_rows_connected(rows, w, sx, sy);
        assert_eq!(got_split, expected, "neon wavefront mismatch: {label}");
        assert_eq!(got_full, expected, "PathFinder mismatch: {label}");
    };

    // Diagonal bridge across rows 7 <-> 8 on 16x16.
    let mut diag16 = [0_u64; 16];
    for (i, slot) in diag16.iter_mut().enumerate() {
        *slot = 1_u64 << i;
    }
    check_case(&diag16, 16, 0, 0, "16x16 main diagonal");
    check_case(&diag16, 16, 15, 15, "16x16 main diagonal from bottom-right");
    // Impassable start adjacent to diagonal at (0, 1).
    check_case(&diag16, 16, 0, 1, "16x16 impassable start touching diag");
    // Break diagonal at row 8 -> disconnected across lo/hi register boundary.
    let mut broken_diag = diag16;
    broken_diag[8] = 1_u64 << 10;
    check_case(&broken_diag, 16, 0, 0, "16x16 broken across row 7-8");

    // Empty grid, single open cell at start, single open cell away from start.
    check_case(&[0_u64; 9], 9, 4, 4, "9x9 empty");
    check_case(&[0, 0, 1 << 3, 0], 5, 3, 2, "5x4 single cell at start");
    check_case(&[1, 0, 0, 0], 5, 3, 2, "5x4 isolated cell far from start");
    check_case(
        &[0, 1 << 2, 0, 0],
        5,
        3,
        2,
        "5x4 impassable start diag neighbor",
    );

    // 768 randomized cases spanning all widths 1..=16 and heights 1..=16.
    for case in 0..768_usize {
        let w = 1 + (case % 16);
        let h = 1 + ((case / 16) % 16);
        let mask = if w == 16 {
            0xFFFF_u64
        } else {
            (1_u64 << w) - 1
        };
        let sx = (rng.next_i64().cast_unsigned() as usize) % w;
        let sy = (rng.next_i64().cast_unsigned() as usize) % h;
        let density = case % 5;
        let rows: Vec<u64> = (0..h)
            .map(|_| {
                let a = rng.next_i64().cast_unsigned();
                let b = rng.next_i64().cast_unsigned();
                let bits = match density {
                    0 => a & b,             // ~25% open (many disconnects)
                    1 => a,                 // ~50% open (percolation threshold)
                    2 => a | b,             // ~75% open (mostly connected)
                    3 => a & b & (a >> 16), // very sparse
                    _ => a | (b << 1),
                };
                // Keep dirty upper bits in odd cases to test masking.
                if case & 1 == 0 { bits & mask } else { bits }
            })
            .collect();
        check_case(&rows, w, sx, sy, &format!("rand case={case} {w}x{h}"));
    }
}
