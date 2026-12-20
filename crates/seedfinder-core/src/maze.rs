//! Shared bit-column fast path for the `MazeRoom.generate` wall-growing
//! loop, used by both the sewer connection maze and secret maze rooms.
//!
//! The maze is one `u64` per column with bit `y` set for a wall, so a
//! valid starting directions can be cached as four bit masks per column and
//! reused until walls change. Every RNG draw — the cell picks, the three direction
//! draws, and the per-step continuation draw — happens in exactly the
//! canonical order; only the draw-free wall probes changed representation.

use crate::maze_tail::{skip_active_maze_fails, skip_saturated_maze_tail};
use crate::rng::{FastBound, JavaRandom, RandomStack};

/// Tallest maze the bit-column representation can hold. Generated rooms are
/// far smaller; callers fall back to the scalar walker beyond this. The
/// branch-free [`valid_move`] clamps probes into `1..=dim-2`, so callers
/// must also require both dimensions to be at least [`MIN_BIT_MAZE_SIDE`].
pub(crate) const MAX_BIT_MAZE_HEIGHT: i32 = 64;

/// Smallest width and height the bit-column walker accepts.
pub(crate) const MIN_BIT_MAZE_SIDE: i32 = 3;

/// Runs the canonical wall-growing loop — grow from a random existing wall
/// in a random direction until 2,500 consecutive rounds fail — over bit
/// columns prepared by the caller (borders set, doorways cleared).
pub(crate) fn grow_maze(cols: &mut [u64], width: i32, height: i32, random: &mut RandomStack) {
    let generator = random.current_generator();
    let x_bound = FastBound::new(width);
    let y_bound = FastBound::new(height);
    let mut stack_dirs = [[0_u64; 4]; 65];
    let mut heap_dirs = Vec::new();
    let directions: &mut [[u64; 4]] = if cols.len() <= 65 {
        &mut stack_dirs[..cols.len()]
    } else {
        heap_dirs.resize(cols.len(), [0_u64; 4]);
        &mut heap_dirs
    };
    let mut stack_valid = [0_u64; 65];
    let mut heap_valid = Vec::new();
    let valid_cols: &mut [u64] = if cols.len() <= 65 {
        &mut stack_valid[..cols.len()]
    } else {
        heap_valid.resize(cols.len(), 0);
        &mut heap_valid
    };
    build_directions(cols, height, directions, valid_cols);
    let mut fails = 0_i32;
    if !valid_cols.iter().any(|&v| v != 0) {
        skip_saturated_maze_tail(cols, &x_bound, &y_bound, 2_500, generator);
        return;
    }
    while fails < 2_500 {
        let (mut x, mut y) = if fails >= 8 {
            let Some((vx, vy, rem)) = skip_active_maze_fails(
                cols,
                valid_cols,
                &x_bound,
                &y_bound,
                2_500 - fails,
                generator,
            ) else {
                return;
            };
            fails = 2_500 - rem;
            (vx, vy)
        } else {
            loop {
                let x = generator.next_i32_fast_bound(&x_bound);
                let y = generator.next_i32_fast_bound(&y_bound);
                let column = cols[usize::try_from(x).expect("maze pick is in bounds")];
                if (column >> y) & 1 != 0 {
                    break (x, y);
                }
            }
        };
        let Some((dx, dy)) = cached_direction(
            directions[usize::try_from(x).expect("maze pick is in bounds")],
            y,
            generator,
        ) else {
            fails += 1;
            continue;
        };
        fails = 0;
        let mut moves = 0_i32;
        let mut min_x = usize::MAX;
        let mut max_x = 0_usize;
        loop {
            x += dx;
            y += dy;
            let ux = usize::try_from(x).expect("maze carve is in bounds");
            min_x = min_x.min(ux);
            max_x = max_x.max(ux);
            cols[ux] |= 1 << y;
            moves += 1;
            if generator.next_i32_bound(moves) != 0
                || !valid_move(cols, width, height, x, y, dx, dy)
            {
                break;
            }
        }
        // Only columns within +/-2 of carved x can have changed direction masks.
        let update_start = min_x.saturating_sub(2);
        let update_end = (max_x + 2).min(cols.len() - 1);
        update_directions_range(
            cols,
            height,
            directions,
            valid_cols,
            update_start,
            update_end,
        );
        if !valid_cols.iter().any(|&v| v != 0) {
            skip_saturated_maze_tail(cols, &x_bound, &y_bound, 2_500, generator);
            return;
        }
    }
}

/// Valid starting cells for N/E/S/W moves, one bit per row. Each mask tests
/// both forward cells and their four side neighbours at once. Border starts
/// are allowed; only the two destination cells must be strictly interior.
fn build_directions(
    cols: &[u64],
    height: i32,
    directions: &mut [[u64; 4]],
    valid_cols: &mut [u64],
) {
    if !cols.is_empty() {
        update_directions_range(cols, height, directions, valid_cols, 0, cols.len() - 1);
    }
}

fn update_directions_range(
    cols: &[u64],
    height: i32,
    directions: &mut [[u64; 4]],
    valid_cols: &mut [u64],
    start_x: usize,
    end_x: usize,
) {
    let interior = ((1_u64 << (height - 1)) - 1) & !1;
    let len = cols.len();
    for x in start_x..=end_x {
        let mut masks = [0_u64; 4];
        if x > 0 && x + 1 < len {
            let clear = !(cols[x - 1] | cols[x] | cols[x + 1]) & interior;
            masks[0] = (clear << 1) & (clear << 2);
            masks[2] = (clear >> 1) & (clear >> 2);
        }
        if x + 3 < len {
            let clear = !(cols[x + 1] | cols[x + 2]);
            masks[1] = clear & (clear << 1) & (clear >> 1) & interior;
        }
        if x >= 3 {
            let clear = !(cols[x - 1] | cols[x - 2]);
            masks[3] = clear & (clear << 1) & (clear >> 1) & interior;
        }
        directions[x] = masks;
        valid_cols[x] = cols[x] & (masks[0] | masks[1] | masks[2] | masks[3]);
    }
}

fn cached_direction(masks: [u64; 4], y: i32, generator: &mut JavaRandom) -> Option<(i32, i32)> {
    let bit = 1_u64 << y;
    if (masks[0] | masks[1] | masks[2]) & bit == 0 {
        generator.skip_maze_direction_draws();
        return (masks[3] & bit != 0).then_some((-1, 0));
    }
    if generator.next_i32_bound(4) == 0 && masks[0] & bit != 0 {
        return Some((0, -1));
    }
    if generator.next_i32_bound(3) == 0 && masks[1] & bit != 0 {
        return Some((1, 0));
    }
    if generator.next_i32_bound(2) == 0 && masks[2] & bit != 0 {
        return Some((0, 1));
    }
    (masks[3] & bit != 0).then_some((-1, 0))
}

#[cfg(test)]
fn direction(
    cols: &[u64],
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    generator: &mut JavaRandom,
) -> Option<(i32, i32)> {
    if generator.next_i32_bound(4) == 0 && valid_move_vertical(cols, width, height, x, y, -1) {
        return Some((0, -1));
    }
    if generator.next_i32_bound(3) == 0 && valid_move_horizontal(cols, width, height, x, y, 1) {
        return Some((1, 0));
    }
    if generator.next_i32_bound(2) == 0 && valid_move_vertical(cols, width, height, x, y, 1) {
        return Some((0, 1));
    }
    valid_move_horizontal(cols, width, height, x, y, -1).then_some((-1, 0))
}

/// Two steps along `(dx, dy)`, each requiring the stepped cell and both side
/// cells clear. Whether a probe passes is close to a coin flip, so each test
/// is evaluated branch-free — out-of-bounds steps clamp their probe
/// coordinates to a valid cell, do the (now meaningless) loads anyway, and
/// are vetoed by the bounds bit. The probes draw nothing, so the missing
/// early exits are unobservable.
///
/// The two axes are separate functions because the axis is a constant at
/// every call site and each one only needs its own side cells: the shared
/// form loaded four columns per step to pick one of two answers, and this
/// runs tens of thousands of times per generated seed.
fn valid_move(cols: &[u64], width: i32, height: i32, x: i32, y: i32, dx: i32, dy: i32) -> bool {
    if dy == 0 {
        valid_move_horizontal(cols, width, height, x, y, dx)
    } else {
        valid_move_vertical(cols, width, height, x, y, dy)
    }
}

/// A vertical step's three cells share one row of three columns, and `x` is
/// the same for both steps, so the columns merge once.
fn valid_move_vertical(cols: &[u64], width: i32, height: i32, x: i32, mut y: i32, dy: i32) -> bool {
    let column =
        usize::try_from(x.clamp(1, width - 2)).expect("clamped maze probe column is non-negative");
    let merged = cols[column - 1] | cols[column] | cols[column + 1];
    #[allow(clippy::needless_bitwise_bool)]
    let mut ok = (x > 0) & (x < width - 1);
    for _ in 0..2_u32 {
        y += dy;
        let row = y.clamp(1, height - 2);
        let occupied = (merged >> row) & 1;
        #[allow(clippy::needless_bitwise_bool)]
        {
            ok &= (y > 0) & (y < height - 1) & (occupied == 0);
        }
    }
    ok
}

/// A horizontal step's three cells share one column, and `y` is the same for
/// both steps, so the 3-bit mask reads the same row of two columns.
fn valid_move_horizontal(
    cols: &[u64],
    width: i32,
    height: i32,
    mut x: i32,
    y: i32,
    dx: i32,
) -> bool {
    let row = y.clamp(1, height - 2);
    #[allow(clippy::needless_bitwise_bool)]
    let mut ok = (y > 0) & (y < height - 1);
    for _ in 0..2_u32 {
        x += dx;
        let column = usize::try_from(x.clamp(1, width - 2))
            .expect("clamped maze probe column is non-negative");
        let occupied = (cols[column] >> (row - 1)) & 0b111;
        #[allow(clippy::needless_bitwise_bool)]
        {
            ok &= (x > 0) & (x < width - 1) & (occupied == 0);
        }
    }
    ok
}

/// Fills caller-provided bit columns with all four borders walled, ready for
/// the caller to clear doorways. Requires `1 <= height <= 64` and `cols.len() == width`.
pub(crate) fn walled_border_cols_into(cols: &mut [u64], width: i32, height: i32) {
    let width = usize::try_from(width).expect("positive maze width");
    debug_assert_eq!(cols.len(), width);
    let full = if height >= 64 {
        u64::MAX
    } else {
        (1_u64 << height) - 1
    };
    let edges = 1 | (1_u64 << (height - 1));
    cols.fill(edges);
    cols[0] = full;
    cols[width - 1] = full;
}

/// Bit columns for a `width` x `height` maze with all four borders walled.
#[cfg(test)]
pub(crate) fn walled_border_cols(width: i32, height: i32) -> Vec<u64> {
    let mut cols = vec![0_u64; usize::try_from(width).expect("positive maze width")];
    walled_border_cols_into(&mut cols, width, height);
    cols
}

#[cfg(test)]
mod tests {
    use super::{build_directions, direction, grow_maze, valid_move, walled_border_cols};
    use crate::rng::{FastBound, JavaRandom, RandomStack};

    fn grow_maze_reference(cols: &mut [u64], width: i32, height: i32, random: &mut RandomStack) {
        let generator = random.current_generator();
        let x_bound = FastBound::new(width);
        let y_bound = FastBound::new(height);
        let mut fails = 0_i32;
        while fails < 2_500 {
            let (mut x, mut y) = loop {
                let x = generator.next_i32_fast_bound(&x_bound);
                let y = generator.next_i32_fast_bound(&y_bound);
                let column = cols[usize::try_from(x).expect("maze pick is in bounds")];
                if (column >> y) & 1 != 0 {
                    break (x, y);
                }
            };
            let Some((dx, dy)) = direction(cols, width, height, x, y, generator) else {
                fails += 1;
                continue;
            };
            fails = 0;
            let mut moves = 0_i32;
            loop {
                x += dx;
                y += dy;
                cols[usize::try_from(x).expect("maze carve is in bounds")] |= 1 << y;
                moves += 1;
                if generator.next_i32_bound(moves) != 0
                    || !valid_move(cols, width, height, x, y, dx, dy)
                {
                    break;
                }
            }
        }
    }

    #[test]
    fn direction_masks_match_probes_on_arbitrary_walls() {
        let mut rng = JavaRandom::new(123);
        for height in 3..=64 {
            for width in [3, 4, 5, 8, 17, 65] {
                for _ in 0..8 {
                    let cols = (0..width)
                        .map(|_| u64::from_ne_bytes(rng.next_i64().to_ne_bytes()))
                        .collect::<Vec<_>>();
                    let mut masks = vec![[0; 4]; cols.len()];
                    let mut valid_cols = vec![0_u64; cols.len()];
                    build_directions(&cols, height, &mut masks, &mut valid_cols);
                    for x in 0..width {
                        for y in 0..height {
                            for (index, (dx, dy)) in
                                [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate()
                            {
                                assert_eq!(
                                    masks[usize::try_from(x).unwrap()][index] & (1 << y) != 0,
                                    valid_move(&cols, width, height, x, y, dx, dy),
                                    "{width}x{height}, ({x},{y}), ({dx},{dy})"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cached_growth_preserves_maze_and_rng_stream() {
        for (width, height) in [
            (3, 3),
            (4, 4),
            (5, 7),
            (8, 8),
            (8, 11),
            (16, 16),
            (17, 19),
            (65, 64),
        ] {
            for seed in 0..24 {
                let mut actual = walled_border_cols(width, height);
                actual[0] &= !(1 << (height / 2));
                actual[usize::try_from(width).unwrap() - 1] &= !(1 << (height / 2));
                let mut expected = actual.clone();
                let mut rng = RandomStack::with_base_seed(seed);
                let mut reference_rng = rng.clone();
                grow_maze(&mut actual, width, height, &mut rng);
                grow_maze_reference(&mut expected, width, height, &mut reference_rng);
                assert_eq!(actual, expected, "{width}x{height}, seed {seed}");
                assert_eq!(
                    rng.long(),
                    reference_rng.long(),
                    "RNG after {width}x{height}, seed {seed}"
                );
            }
        }
    }

    #[test]
    fn saturated_tail_matches_scalar_including_rejections() {
        const INVERSE: u64 = 0xDFE0_5BCB_1365;
        const ADDEND: u64 = 0xB;
        const MASK: u64 = (1_u64 << 48) - 1;
        let step_back = |mut s: u64, steps: usize| {
            for _ in 0..steps {
                s = s.wrapping_sub(ADDEND).wrapping_mul(INVERSE) & MASK;
            }
            s
        };
        let run_scalar = |cols: &[u64],
                          x_bound: &FastBound,
                          y_bound: &FastBound,
                          rounds: i32,
                          rng: &mut JavaRandom| {
            for _ in 0..rounds {
                loop {
                    let x = rng.next_i32_fast_bound(x_bound);
                    let y = rng.next_i32_fast_bound(y_bound);
                    if (cols[usize::try_from(x).unwrap()] >> y) & 1 != 0 {
                        break;
                    }
                }
                rng.skip_maze_direction_draws();
            }
        };

        for (width, height) in [(5, 7), (8, 8), (9, 11), (16, 15)] {
            let cols = walled_border_cols(width, height);
            let x_bound = FastBound::new(width);
            let y_bound = FastBound::new(height);
            // Force rejection on draw 1 (x), draw 2 (y), and draw 4 (nextInt(3)).
            for back_steps in [1_usize, 2, 4, 6, 9] {
                let reject_state = ((0x7FFF_FFFF_u64) << 17) | 0x1234;
                let init_state = step_back(reject_state, back_steps);
                let mut actual = JavaRandom::new(0);
                actual.set_state(init_state);
                let mut expected = actual.clone();
                super::skip_saturated_maze_tail(&cols, &x_bound, &y_bound, 40, &mut actual);
                run_scalar(&cols, &x_bound, &y_bound, 40, &mut expected);
                assert_eq!(
                    actual, expected,
                    "{width}x{height} back={back_steps} rejection parity"
                );
            }
        }
    }

    #[test]
    fn active_maze_fail_skip_matches_scalar_including_rejections() {
        const INVERSE: u64 = 0xDFE0_5BCB_1365;
        const ADDEND: u64 = 0xB;
        const MASK: u64 = (1_u64 << 48) - 1;
        let run_scalar = |cols: &[u64],
                          valid_cols: &[u64],
                          xb: &FastBound,
                          yb: &FastBound,
                          mut rem: i32,
                          rng: &mut JavaRandom| {
            while rem > 0 {
                let (x, y) = loop {
                    let x = rng.next_i32_fast_bound(xb);
                    let y = rng.next_i32_fast_bound(yb);
                    if (cols[usize::try_from(x).unwrap()] >> y) & 1 != 0 {
                        break (x, y);
                    }
                };
                if (valid_cols[usize::try_from(x).unwrap()] >> y) & 1 != 0 {
                    return Some((x, y, rem));
                }
                rng.skip_maze_direction_draws();
                rem -= 1;
            }
            None
        };
        let mut seed_rng = JavaRandom::new(0xA11_7A11);
        for (w, h) in [(8, 8), (8, 13), (15, 16), (14, 17)] {
            let cols = walled_border_cols(w, h);
            let mut valid = vec![0_u64; usize::try_from(w).unwrap()];
            valid[0] = 1_u64 << (h / 2);
            let (xb, yb) = (FastBound::new(w), FastBound::new(h));
            for rem in [1, 3, 25, 400, 2_500] {
                let mut fast = JavaRandom::new(seed_rng.next_i64());
                let mut exact = fast.clone();
                let got = super::skip_active_maze_fails(&cols, &valid, &xb, &yb, rem, &mut fast);
                let exp = run_scalar(&cols, &valid, &xb, &yb, rem, &mut exact);
                assert_eq!((got, fast), (exp, exact), "{w}x{h} rem={rem}");
            }
            let reject_state = ((0x7FFF_FFFF_u64) << 17) | 0x4321;
            for back in [1_usize, 4, 9] {
                let mut s = reject_state;
                for _ in 0..back {
                    s = s.wrapping_sub(ADDEND).wrapping_mul(INVERSE) & MASK;
                }
                let mut fast = JavaRandom::from_raw_state(s);
                let mut exact = fast.clone();
                let got = super::skip_active_maze_fails(&cols, &valid, &xb, &yb, 60, &mut fast);
                let exp = run_scalar(&cols, &valid, &xb, &yb, 60, &mut exact);
                assert_eq!((got, fast), (exp, exact), "{w}x{h} reject back={back}");
            }
        }
    }
}

#[cfg(test)]
mod cached_direction_draw_tests {
    use super::{JavaRandom, cached_direction};

    fn reference(masks: [u64; 4], y: i32, generator: &mut JavaRandom) -> Option<(i32, i32)> {
        let bit = 1_u64 << y;
        if generator.next_i32_bound(4) == 0 && masks[0] & bit != 0 {
            return Some((0, -1));
        }
        if generator.next_i32_bound(3) == 0 && masks[1] & bit != 0 {
            return Some((1, 0));
        }
        if generator.next_i32_bound(2) == 0 && masks[2] & bit != 0 {
            return Some((0, 1));
        }
        (masks[3] & bit != 0).then_some((-1, 0))
    }

    #[test]
    fn cached_choices_preserve_direction_and_rng_state() {
        for pattern in 0..16 {
            for y in [0, 1, 31, 63] {
                let masks = std::array::from_fn(|direction| {
                    let target = if pattern & (1 << direction) != 0 {
                        1_u64 << y
                    } else {
                        0
                    };
                    target | (1_u64 << ((y + 7) % 64))
                });
                for seed in [
                    0,
                    1,
                    -1,
                    2,
                    42,
                    i64::MIN,
                    i64::MAX,
                    3_849_228_151_867,
                    42_708_791_094_331,
                    81_481_411_882_043,
                ] {
                    let mut actual = JavaRandom::new(seed);
                    let mut expected = actual.clone();
                    assert_eq!(
                        cached_direction(masks, y, &mut actual),
                        reference(masks, y, &mut expected),
                        "pattern {pattern}, row {y}, seed {seed}"
                    );
                    assert_eq!(actual, expected, "pattern {pattern}, row {y}, seed {seed}");
                }
            }
        }
    }
}
