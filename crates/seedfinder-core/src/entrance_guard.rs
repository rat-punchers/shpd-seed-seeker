//! Stack-allocated entrance exclusion mask for regular-floor mob placement.
//!
//! Computes the exact union of radius-8 line-of-sight (`ShadowCaster`) and
//! 8-step walk distance (`PathFinder::build_distance_map_limited`) into a 17x17
//! stack bitmask `[u32; 17]` with zero heap allocations on interior entrances,
//! while preserving `ShadowCaster`'s exact 1D index wrapping and out-of-bounds
//! clear behavior when the entrance lies within 8 tiles of a map edge.

use crate::geometry::{Point, Rect};
use crate::java_math::{ceil_f64_to_i32, floor_f64_to_i32};
use crate::level_flags::LevelFlags;

const RADIUS: i32 = 8;
const BOX_SIZE: usize = (RADIUS as usize) * 2 + 1;
const ROUNDING_8: [i32; 9] = [0, 1, 2, 3, 4, 5, 6, 5, 3];
const OCTANTS: [(i32, i32, bool); 8] = [
    (1, -1, false),
    (-1, 1, true),
    (1, 1, true),
    (1, 1, false),
    (-1, 1, false),
    (1, -1, true),
    (-1, -1, true),
    (-1, -1, false),
];

/// Exact union of `entrance_fov[cell]` and `entrance_distance[cell] != i32::MAX`
/// for distance 8 from the entrance cell.
pub(crate) struct EntranceExclusion {
    ex: i32,
    ey: i32,
    box_mask: [u32; BOX_SIZE],
    wrapped: Vec<u32>,
}

impl EntranceExclusion {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub(crate) fn build(
        width: i32,
        height: i32,
        entrance_cell: usize,
        entrance_bounds: Rect,
        flags: &LevelFlags,
    ) -> Self {
        let width_usize = usize::try_from(width).expect("positive map width");
        let ex = i32::try_from(entrance_cell % width_usize).expect("x fits i32");
        let ey = i32::try_from(entrance_cell / width_usize).expect("y fits i32");

        // 1. Exact 8-step BFS via bit-parallel 8-connected dilation on 17x17.
        let mut walkable = [0_u32; BOX_SIZE];
        let (y_min, y_max) = ((ey - RADIUS).max(0), (ey + RADIUS).min(height - 1));
        let (x_min, x_max) = ((ex - RADIUS).max(0), (ex + RADIUS).min(width - 1));
        for y in y_min..=y_max {
            let row_base = (y as usize) * width_usize;
            let in_ent_y = y > entrance_bounds.top && y < entrance_bounds.bottom;
            let mut row_bits = 0_u32;
            for x in x_min..=x_max {
                let cell = row_base + (x as usize);
                let ok = !flags.solid[cell]
                    || (in_ent_y
                        && x > entrance_bounds.left
                        && x < entrance_bounds.right
                        && flags.passable[cell]);
                row_bits |= u32::from(ok) << ((x - ex + RADIUS) as u32);
            }
            walkable[(y - ey + RADIUS) as usize] = row_bits;
        }

        let mut reach = [0_u32; BOX_SIZE];
        reach[RADIUS as usize] = 1_u32 << (RADIUS as u32);
        for step in 0..RADIUS as usize {
            let (lo, hi) = ((RADIUS as usize) - step - 1, (RADIUS as usize) + step + 1);
            let mut next = reach;
            for r in lo..=hi {
                let mut m = reach[r];
                if r > 0 {
                    m |= reach[r - 1];
                }
                if r + 1 < BOX_SIZE {
                    m |= reach[r + 1];
                }
                next[r] = reach[r] | ((m | (m << 1) | (m >> 1)) & walkable[r]);
            }
            reach = next;
        }

        // 2. Exact `ShadowCaster::cast_shadow(..., 8)` into `fov_box`.
        let mut fov_box = [0_u32; BOX_SIZE];
        fov_box[RADIUS as usize] = 1_u32 << (RADIUS as u32);
        let mut wrapped = Vec::new();
        let mut ctx = FovCtx {
            ex,
            ey,
            width,
            height,
            blocking: &flags.los_blocking,
            fov_box: &mut fov_box,
            wrapped: &mut wrapped,
        };
        if OCTANTS
            .into_iter()
            .all(|(mx, my, mxy)| scan_octant_8(&mut ctx, 1, 0.0, 1.0, mx, my, mxy).is_ok())
        {
            for r in 0..BOX_SIZE {
                reach[r] |= fov_box[r];
            }
        } else {
            wrapped.clear();
        }

        Self {
            ex,
            ey,
            box_mask: reach,
            wrapped,
        }
    }

    #[inline]
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub(crate) fn is_blocked(&self, point: Point, cell: usize) -> bool {
        let dx = point.x.wrapping_sub(self.ex).wrapping_add(RADIUS) as u32;
        let dy = point.y.wrapping_sub(self.ey).wrapping_add(RADIUS) as u32;
        if dx < BOX_SIZE as u32
            && dy < BOX_SIZE as u32
            && (self.box_mask[dy as usize] >> dx) & 1 != 0
        {
            return true;
        }
        !self.wrapped.is_empty() && self.wrapped.contains(&(cell as u32))
    }
}

struct FovCtx<'a> {
    ex: i32,
    ey: i32,
    width: i32,
    height: i32,
    blocking: &'a [bool],
    fov_box: &'a mut [u32; BOX_SIZE],
    wrapped: &'a mut Vec<u32>,
}

#[allow(
    clippy::float_cmp,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::similar_names
)]
fn scan_octant_8(
    ctx: &mut FovCtx<'_>,
    mut row: i32,
    mut left_slope: f64,
    right_slope: f64,
    mirror_x: i32,
    mirror_y: i32,
    mirror_xy: bool,
) -> Result<(), ()> {
    let mut in_blocking = false;
    while row <= RADIUS {
        if right_slope < left_slope {
            return Ok(());
        }
        let start = if left_slope == 0.0 {
            0
        } else {
            floor_f64_to_i32((f64::from(row) - 0.5) * left_slope + 0.499)
        };
        let rounded_end = ROUNDING_8[row as usize];
        let end = if right_slope == 1.0 {
            rounded_end
        } else {
            rounded_end.min(ceil_f64_to_i32(
                (f64::from(row) + 0.5) * right_slope - 0.499,
            ))
        };

        let mut cell = ctx.ex.wrapping_add(ctx.ey.wrapping_mul(ctx.width));
        if mirror_xy {
            cell = cell
                .wrapping_add(mirror_x.wrapping_mul(start).wrapping_mul(ctx.width))
                .wrapping_add(mirror_y.wrapping_mul(row));
        } else {
            cell = cell
                .wrapping_add(mirror_x.wrapping_mul(start))
                .wrapping_add(mirror_y.wrapping_mul(row).wrapping_mul(ctx.width));
        }

        let mut column = start;
        while column <= end {
            if column == end
                && in_blocking
                && ceil_f64_to_i32((f64::from(row) - 0.5) * right_slope - 0.499) != end
            {
                break;
            }
            let index = usize::try_from(cell).map_err(|_| ())?;
            let blocks = *ctx.blocking.get(index).ok_or(())?;
            let (dx, dy) = if mirror_xy {
                (mirror_y * row, mirror_x * column)
            } else {
                (mirror_x * column, mirror_y * row)
            };
            let (cx, cy) = (ctx.ex + dx, ctx.ey + dy);
            if cx >= 0 && cx < ctx.width && cy >= 0 && cy < ctx.height {
                ctx.fov_box[(dy + RADIUS) as usize] |= 1_u32 << ((dx + RADIUS) as u32);
            } else {
                ctx.wrapped.push(index as u32);
            }
            if blocks {
                if !in_blocking {
                    in_blocking = true;
                    if column != start {
                        let slope = (f64::from(column) - 0.5) / (f64::from(row) + 0.5);
                        scan_octant_8(
                            ctx,
                            row + 1,
                            left_slope,
                            slope,
                            mirror_x,
                            mirror_y,
                            mirror_xy,
                        )?;
                    }
                }
            } else if in_blocking {
                in_blocking = false;
                left_slope = (f64::from(column) - 0.5) / (f64::from(row) - 0.5);
            }
            let step = if mirror_xy {
                mirror_x.wrapping_mul(ctx.width)
            } else {
                mirror_x
            };
            cell = cell.wrapping_add(step);
            column += 1;
        }
        if in_blocking {
            return Ok(());
        }
        row += 1;
    }
    Ok(())
}

#[cfg(test)]
#[path = "entrance_guard_tests.rs"]
mod tests;
