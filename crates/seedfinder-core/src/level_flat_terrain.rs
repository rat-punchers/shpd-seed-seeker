//! Build the flat floor masks in one map scan. Decoration changes only a
//! handful of physical cells, so update their masks alongside the writes.

use super::{FloorBitboards, MAX_DIM, RECIP_TABLE, terrain_rows};
use crate::geometry::{GridMap, terrain};

impl FloorBitboards {
    pub(crate) fn build_terrain_flags(&mut self, map: &GridMap) {
        self.begin_terrain(map);
        self.finish_terrain();
    }

    /// Before traps, open-space selection needs the raw passable grid,
    /// including its border. The mob phase applies the border afterwards.
    pub(crate) fn begin_terrain(&mut self, map: &GridMap) {
        assert!(map.width >= 3 && map.height >= 3, "level map is too small");
        let width = usize::try_from(map.width).expect("positive map width");
        let height = usize::try_from(map.height).expect("positive map height");
        assert!(width <= MAX_DIM && height <= MAX_DIM, "map exceeds 64x64");
        self.width = width;
        self.height = height;
        self.width_recip = RECIP_TABLE[width];
        self.active = true;
        self.terrain_built = false;

        terrain_rows::scan(map, |y, [empty, passable, solid]| {
            self.empty[y] = empty;
            self.passable[y] = passable;
            self.solid[y] = solid;
            // Decorative water and grass may exist only in the logical empty
            // mask. Keep physical empties in open_space until it is built.
            self.open_space[y] = empty;
        });
    }

    /// Water, grass and high grass retain the passable/solid flags of `EMPTY`.
    #[inline]
    pub(crate) fn mark_painted(&mut self, y: usize, mask: u64) {
        debug_assert!(!self.terrain_built);
        self.open_space[y] &= !mask;
    }

    /// Traps and regional decoration can also change passability and solidity.
    #[inline]
    pub(crate) fn paint_terrain(&mut self, y: usize, mask: u64, tile: u8) {
        debug_assert_ne!(tile, terrain::EMPTY);
        self.mark_painted(y, mask);
        self.empty[y] &= !mask;
        let flags = terrain::flags(tile);
        if flags & terrain::PASSABLE != 0 {
            self.passable[y] |= mask;
        } else {
            self.passable[y] &= !mask;
        }
        if flags & terrain::SOLID != 0 {
            self.solid[y] |= mask;
        } else {
            self.solid[y] &= !mask;
        }
    }

    /// Apply the nonwalkable border and derive open-space from the final grid.
    pub(crate) fn finish_terrain(&mut self) {
        let (width, height) = (self.width, self.height);
        self.terrain_built = true;
        let row_mask = if width == MAX_DIM {
            u64::MAX
        } else {
            (1_u64 << width) - 1
        };
        let border_cols = 1_u64 | (1_u64 << (width - 1));
        let mut clear = [0_u64; MAX_DIM];

        let last = height - 1;
        self.empty[..height].copy_from_slice(&self.open_space[..height]);
        for (y, slot) in clear[..height].iter_mut().enumerate() {
            let border = if y == 0 || y == last {
                row_mask
            } else {
                border_cols
            };
            self.passable[y] &= !border;
            self.solid[y] |= border;
            *slot = (!self.solid[y] | self.passable[y]) & row_mask;
        }
        self.open_space[0] = 0;
        self.open_space[last] = 0;

        let mut prev_pair = 0_u64;
        let mut cur_pair = clear[1] & (clear[1] >> 1);
        for (slot, &below) in self.open_space[1..height - 1]
            .iter_mut()
            .zip(&clear[2..height])
        {
            let next_pair = below & (below >> 1);
            let quad = cur_pair & (prev_pair | next_pair);
            *slot = quad | (quad << 1);
            prev_pair = cur_pair;
            cur_pair = next_pair;
        }

        if height < MAX_DIM {
            self.empty[height..].fill(0);
            self.passable[height..].fill(0);
            self.solid[height..].fill(0);
            self.open_space[height..].fill(0);
        }
    }
}
