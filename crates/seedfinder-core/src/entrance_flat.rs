//! Flat placement usually asks only about distant cells and cells within
//! eight steps of the entrance. Delay each more expensive test until needed.

use super::{BOX_SIZE, EntranceExclusion, LosLookup, RADIUS, ROUNDING_8, dilate_8};
use crate::geometry::{GridMap, Point, Rect, terrain};
use crate::level::bitboards::FloorBitboards;

pub(crate) struct FlatExclusion {
    mask: EntranceExclusion,
    bounds: Rect,
    walked: bool,
    cast: bool,
}

impl FlatExclusion {
    pub(crate) fn new(bits: &FloorBitboards, cell: usize, bounds: Rect) -> Self {
        debug_assert!(bits.active && bits.terrain_built);
        let (col, row) = bits.cell_xy(cell);
        Self {
            mask: EntranceExclusion {
                ex: i32::try_from(col).expect("flat width <= 64"),
                ey: i32::try_from(row).expect("flat height <= 64"),
                box_mask: [0; BOX_SIZE],
                wrapped: Vec::new(),
            },
            bounds,
            walked: false,
            cast: false,
        }
    }

    #[inline]
    pub(crate) fn is_blocked(
        &mut self,
        map: &GridMap,
        bits: &FloorBitboards,
        point: Point,
        cell: usize,
    ) -> bool {
        if self.cast {
            return self.mask.is_blocked(point, cell);
        }
        let dx = (point.x - self.mask.ex).abs();
        let dy = (point.y - self.mask.ey).abs();
        let major = dx.max(dy);
        // A shadow ray may cross a row boundary in the game's linear array.
        // On maps wider than the radius it can wrap by at most one row.
        let wraps = map.width <= RADIUS || (map.width - dx <= RADIUS && dy <= RADIUS + 1);
        if major > RADIUS && !wraps {
            return false;
        }
        if !self.walked {
            self.mask.box_mask = walk(bits, self.mask.ex, self.mask.ey, self.bounds);
            self.walked = true;
        }
        if self.mask.is_blocked(point, cell) {
            return true;
        }
        // ShadowCaster clips every octant to ROUNDING_8. A candidate in
        // the far corners can still be reached by a wrapped cast.
        if !wraps && dx.min(dy) > ROUNDING_8[major.cast_unsigned() as usize] {
            return false;
        }
        self.mask
            .add_fov(map.width, map.height, FlatLos { map, bits });
        self.cast = true;
        self.mask.is_blocked(point, cell)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn walk(bits: &FloorBitboards, ex: i32, ey: i32, bounds: Rect) -> [u32; BOX_SIZE] {
    let x0 = (ex - RADIUS).max(0);
    let x1 = (ex + RADIUS).min(i32::try_from(bits.width).unwrap() - 1);
    let y0 = (ey - RADIUS).max(0);
    let y1 = (ey + RADIUS).min(i32::try_from(bits.height).unwrap() - 1);
    let offset = x0 + RADIUS - ex;
    let visible = ((1_u32 << (x1 - x0 + 1)) - 1) << offset;
    let left = (bounds.left + 1).max(x0);
    let right = (bounds.right - 1).min(x1);
    let interior = if left <= right {
        ((1_u32 << (right - left + 1)) - 1) << (left + RADIUS - ex)
    } else {
        0
    };
    let mut walkable = [0_u32; BOX_SIZE];
    let project = |row: u64| ((row >> x0) as u32) << offset;
    for y in y0..=y1 {
        let mut row = project(!bits.solid[y as usize]) & visible;
        if y > bounds.top && y < bounds.bottom {
            row |= project(bits.passable[y as usize]) & interior;
        }
        walkable[(y + RADIUS - ey) as usize] = row;
    }
    dilate_8(walkable)
}

struct FlatLos<'a> {
    map: &'a GridMap,
    bits: &'a FloorBitboards,
}

impl LosLookup for FlatLos<'_> {
    #[inline]
    fn blocks(&self, index: usize) -> Result<bool, ()> {
        let &tile = self.map.cells.get(index).ok_or(())?;
        let (x, y) = self.bits.cell_xy(index);
        Ok(x == 0
            || x + 1 == self.bits.width
            || y == 0
            || y + 1 == self.bits.height
            || (terrain::flags(tile) & terrain::LOS_BLOCKING != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_and_walkable_points_need_no_shadow_cast() {
        let mut map = GridMap::new(32, 32, terrain::EMPTY);
        let mut bits = FloorBitboards::new();
        bits.build_terrain_flags(&map);
        let bounds = Rect::new(7, 7, 13, 13);
        let mut flat = FlatExclusion::new(&bits, map.cell(10, 10), bounds);
        let far = Point::new(22, 21);
        assert!(!flat.is_blocked(&map, &bits, far, map.point_to_cell(far)));
        assert!(!flat.walked && !flat.cast);
        let near = Point::new(14, 12);
        assert!(flat.is_blocked(&map, &bits, near, map.point_to_cell(near)));
        assert!(flat.walked && !flat.cast);

        for y in 1..31 {
            map.set(12, y, terrain::WALL);
        }
        bits.build_terrain_flags(&map);
        let mut flat = FlatExclusion::new(&bits, map.cell(10, 10), bounds);
        assert!(!flat.is_blocked(&map, &bits, near, map.point_to_cell(near)));
        assert!(flat.cast);
    }

    #[test]
    fn first_query_can_wrap_or_clear_the_entire_cast() {
        let map = GridMap::new(32, 32, terrain::EMPTY);
        let mut bits = FloorBitboards::new();
        bits.build_terrain_flags(&map);
        let mut edge = FlatExclusion::new(&bits, map.cell(0, 16), Rect::new(0, 14, 4, 18));
        let wrapped = Point::new(31, 15);
        assert!(edge.is_blocked(&map, &bits, wrapped, map.point_to_cell(wrapped)));
        assert!(edge.cast);

        let mut corner = FlatExclusion::new(&bits, map.cell(0, 0), Rect::new(0, 0, 4, 4));
        let border = Point::new(1, 0);
        assert!(!corner.is_blocked(&map, &bits, border, map.point_to_cell(border)));
        assert!(corner.cast);
    }
}
