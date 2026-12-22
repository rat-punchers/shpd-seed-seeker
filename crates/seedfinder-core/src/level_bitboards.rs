//! Inline 64×64 floor bitboards for Tier-1 (`flat_mode`) generation.
//!
//! Mirrors `FlatFloorScratch` bitboard semantics 1:1: nine separate `[u64; 64]`
//! bitboards (`empty`, `passable`, `solid`, `open_space`, `heap`, `mob`,
//! `trap`, `destructive_trap`, `plant`) plus 17×17 entrance LOS/exclusion
//! masks. `heap` and `mob` stay strictly separate because SHPD permits mobs to
//! spawn on heap cells while `randomDropCell` rejects both.

use crate::geometry::{GridMap, terrain};

pub(crate) const MAX_DIM: usize = 64;
const RECIP_SHIFT: u32 = 19;
const RECIP_TABLE: [u32; MAX_DIM + 1] = {
    let mut table = [0_u32; MAX_DIM + 1];
    let mut w = 1_usize;
    while w <= MAX_DIM {
        #[allow(clippy::cast_possible_truncation)]
        let w32 = w as u32;
        table[w] = (1_u32 << RECIP_SHIFT).div_ceil(w32);
        w += 1;
    }
    table
};

/// Inline 64×64 bitboard state embedded directly on [`crate::level::Level`].
#[derive(Clone, Debug)]
pub(crate) struct FloorBitboards {
    pub(crate) width: usize,
    pub(crate) height: usize,
    width_recip: u32,
    pub(crate) active: bool,
    pub(crate) terrain_built: bool,
    pub(crate) empty: [u64; MAX_DIM],
    pub(crate) passable: [u64; MAX_DIM],
    pub(crate) solid: [u64; MAX_DIM],
    pub(crate) open_space: [u64; MAX_DIM],
    pub(crate) heap: [u64; MAX_DIM],
    pub(crate) mob: [u64; MAX_DIM],
    pub(crate) trap: [u64; MAX_DIM],
    pub(crate) destructive_trap: [u64; MAX_DIM],
    pub(crate) plant: [u64; MAX_DIM],
    pub(crate) entrance_los_17x17: [u32; 17],
    pub(crate) entrance_excl_17x17: [u32; 17],
}

impl PartialEq for FloorBitboards {
    fn eq(&self, o: &Self) -> bool {
        if self.active != o.active {
            return false;
        }
        if !self.active {
            return true;
        }
        let h = self.height;
        self.width == o.width
            && h == o.height
            && self.terrain_built == o.terrain_built
            && self.heap[..h] == o.heap[..h]
            && self.mob[..h] == o.mob[..h]
            && self.trap[..h] == o.trap[..h]
            && self.destructive_trap[..h] == o.destructive_trap[..h]
            && self.plant[..h] == o.plant[..h]
            && (!self.terrain_built
                || (self.empty[..h] == o.empty[..h]
                    && self.passable[..h] == o.passable[..h]
                    && self.solid[..h] == o.solid[..h]
                    && self.open_space[..h] == o.open_space[..h]))
    }
}
impl Eq for FloorBitboards {}
impl Default for FloorBitboards {
    fn default() -> Self {
        Self::new()
    }
}

impl FloorBitboards {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            width_recip: 0,
            active: false,
            terrain_built: false,
            empty: [0; MAX_DIM],
            passable: [0; MAX_DIM],
            solid: [0; MAX_DIM],
            open_space: [0; MAX_DIM],
            heap: [0; MAX_DIM],
            mob: [0; MAX_DIM],
            trap: [0; MAX_DIM],
            destructive_trap: [0; MAX_DIM],
            plant: [0; MAX_DIM],
            entrance_los_17x17: [0; 17],
            entrance_excl_17x17: [0; 17],
        }
    }

    /// Marks bitboards inactive before `set_size` with zero memset overhead.
    #[inline]
    pub(crate) const fn deactivate(&mut self) {
        self.active = false;
        self.terrain_built = false;
    }

    /// Resets dimensions and clears only active occupancy bitboard rows
    /// (`heap`/`mob`/`trap`/`destructive_trap`/`plant`); terrain bitboards
    /// (`empty`/`passable`/`solid`/`open_space`) and 17×17 masks are fully
    /// overwritten before read by `build_empty_rows`/`build_terrain_flags`/
    /// `EntranceExclusion::from_flat_map`.
    pub(crate) fn reset(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.active = width > 0 && height > 0 && width <= MAX_DIM && height <= MAX_DIM;
        self.terrain_built = false;
        self.width_recip = if self.active { RECIP_TABLE[width] } else { 0 };
        if self.active {
            self.heap[..height].fill(0);
            self.mob[..height].fill(0);
            self.trap[..height].fill(0);
            self.destructive_trap[..height].fill(0);
            self.plant[..height].fill(0);
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn cell_xy(&self, cell: usize) -> (usize, usize) {
        debug_assert!(self.active && cell < self.width * self.height);
        let y = ((cell as u32).wrapping_mul(self.width_recip) >> RECIP_SHIFT) as usize;
        let x = cell - y * self.width;
        (x, y)
    }

    #[inline]
    fn test(&self, rows: &[u64; MAX_DIM], cell: usize) -> bool {
        let (x, y) = self.cell_xy(cell);
        (rows[y] >> x) & 1 != 0
    }

    #[inline]
    pub(crate) fn set_heap(&mut self, cell: usize) {
        let (x, y) = self.cell_xy(cell);
        self.heap[y] |= 1_u64 << x;
    }

    #[inline]
    pub(crate) fn set_mob(&mut self, cell: usize) {
        let (x, y) = self.cell_xy(cell);
        self.mob[y] |= 1_u64 << x;
    }

    #[inline]
    pub(crate) fn set_trap(&mut self, cell: usize, destructive: bool) {
        let (x, y) = self.cell_xy(cell);
        let bit = 1_u64 << x;
        self.trap[y] |= bit;
        if destructive {
            self.destructive_trap[y] |= bit;
        } else {
            self.destructive_trap[y] &= !bit;
        }
    }

    #[inline]
    pub(crate) fn clear_trap(&mut self, cell: usize) {
        let (x, y) = self.cell_xy(cell);
        let mask = !(1_u64 << x);
        self.trap[y] &= mask;
        self.destructive_trap[y] &= mask;
    }

    #[inline]
    pub(crate) fn set_plant(&mut self, cell: usize) {
        let (x, y) = self.cell_xy(cell);
        self.plant[y] |= 1_u64 << x;
    }

    #[inline]
    pub(crate) fn for_each_mob_cell(&self, mut f: impl FnMut(usize)) {
        let width = self.width;
        for (y, &row_bits) in self.mob.iter().enumerate().take(self.height) {
            let mut bits = row_bits;
            let row_base = y * width;
            while bits != 0 {
                let x = bits.trailing_zeros() as usize;
                f(row_base + x);
                bits &= bits - 1;
            }
        }
    }

    /// Builds `empty`, `passable`, `solid`, and bit-parallel `open_space` rows
    /// in one tight pass over the `<= 4 KiB` `u8` map, matching
    /// [`crate::level_flags::LevelFlags::build_for_generation`] bit for bit
    /// without touching occupancy bitboards.
    pub(crate) fn build_terrain_flags(&mut self, map: &GridMap) {
        assert!(map.width >= 3 && map.height >= 3, "level map is too small");
        let width = usize::try_from(map.width).expect("positive map width");
        let height = usize::try_from(map.height).expect("positive map height");
        assert!(width <= MAX_DIM && height <= MAX_DIM, "map exceeds 64x64");
        self.width = width;
        self.height = height;
        self.width_recip = RECIP_TABLE[width];
        self.active = true;
        self.terrain_built = true;

        let row_mask = if width == MAX_DIM {
            u64::MAX
        } else {
            (1_u64 << width) - 1
        };
        let border_cols = 1_u64 | (1_u64 << (width - 1));
        let mut clear = [0_u64; MAX_DIM];

        let last = height - 1;
        for (y, base) in [(0, 0), (last, last * width)] {
            let mut emp = 0_u64;
            for (x, &tile) in map.cells[base..base + width].iter().enumerate() {
                emp |= u64::from(tile == terrain::EMPTY) << x;
            }
            self.empty[y] = emp;
            self.passable[y] = 0;
            self.solid[y] = row_mask;
            self.open_space[y] = 0;
        }

        for (offset_y, row_tiles) in map.cells[width..last * width]
            .chunks_exact(width)
            .enumerate()
        {
            let y = offset_y + 1;
            let mut emp = u64::from(row_tiles[0] == terrain::EMPTY)
                | (u64::from(row_tiles[width - 1] == terrain::EMPTY) << (width - 1));
            let mut pass = 0_u64;
            let mut sol = border_cols;

            for (offset, &tile) in row_tiles[1..width - 1].iter().enumerate() {
                let x = offset + 1;
                let tf = terrain::flags(tile);
                emp |= u64::from(tile == terrain::EMPTY) << x;
                pass |= u64::from(tf & terrain::PASSABLE) << x;
                sol |= u64::from((tf >> 4) & 1) << x;
            }

            self.empty[y] = emp;
            self.passable[y] = pass;
            self.solid[y] = sol;
            clear[y] = (!sol | pass) & row_mask;
        }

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

macro_rules! floor_bit_getters {
    ($($fn_name:ident => $field:ident),+ $(,)?) => {
        impl FloorBitboards {
            $(
                #[inline]
                #[must_use]
                pub(crate) fn $fn_name(&self, cell: usize) -> bool {
                    self.test(&self.$field, cell)
                }
            )+
        }
    };
}

floor_bit_getters!(
    has_heap => heap,
    has_mob => mob,
    has_trap => trap,
    has_destructive_trap => destructive_trap,
    has_plant => plant,
    is_passable => passable,
    is_solid => solid,
    is_open_space => open_space,
);
