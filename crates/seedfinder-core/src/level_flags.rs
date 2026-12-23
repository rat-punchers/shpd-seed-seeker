//! Data-only port of v3.3.8 `Level.buildFlagMaps()` and `cleanWalls()`.
//!
//! These arrays are the exact spatial predicates consumed by mob placement
//! and `RegularLevel.randomDropCell`. Blob overrides are absent in the
//! canonical freshly generated main dungeon unless a Web blob is explicitly
//! supplied; the current API therefore models the ordinary map plus Sewer's
//! barrel flammability override.

use crate::geometry::{GridMap, terrain};
use crate::level::bitboards::FloorBitboards;

/// Read-only view over either inline Tier-1 [`FloorBitboards`] or legacy
/// heap-allocated [`LevelFlags`], allowing mob and item placement to share one
/// implementation without allocating [`LevelFlags`] in `flat_mode`.
#[derive(Clone, Copy)]
pub(crate) enum FloorFlagsRef<'a> {
    Flat(&'a FloorBitboards),
    Legacy(&'a LevelFlags),
}

impl FloorFlagsRef<'_> {
    #[inline]
    #[must_use]
    pub(crate) fn passable(self, cell: usize) -> bool {
        match self {
            Self::Flat(bits) => bits.is_passable(cell),
            Self::Legacy(flags) => flags.passable[cell],
        }
    }

    #[inline]
    #[must_use]
    pub(crate) fn solid(self, cell: usize) -> bool {
        match self {
            Self::Flat(bits) => bits.is_solid(cell),
            Self::Legacy(flags) => flags.solid[cell],
        }
    }

    #[inline]
    #[must_use]
    pub(crate) fn open_space(self, cell: usize) -> bool {
        match self {
            Self::Flat(bits) => bits.is_open_space(cell),
            Self::Legacy(flags) => flags.open_space[cell],
        }
    }
}

/// Converts high/furrowed grass under every mob into ordinary grass, matching
/// the post-`createMobs` pass in v3.3.8 `RegularLevel`.
pub(crate) fn trample_mob_grass(level: &mut crate::level::Level, flags: Option<&mut LevelFlags>) {
    if level.use_flat_bits() {
        let cells = &mut level.map.cells;
        if let Some(flags) = flags {
            level.bits.for_each_mob_cell(|cell| {
                if matches!(cells[cell], terrain::HIGH_GRASS | terrain::FURROWED_GRASS) {
                    cells[cell] = terrain::GRASS;
                    flags.los_blocking[cell] = false;
                }
            });
        } else {
            level.bits.for_each_mob_cell(|cell| {
                if matches!(cells[cell], terrain::HIGH_GRASS | terrain::FURROWED_GRASS) {
                    cells[cell] = terrain::GRASS;
                }
            });
        }
        return;
    }

    let len = level.len();
    if let Some(flags) = flags {
        for cell in 0..len {
            if level.has_mob(cell)
                && matches!(
                    level.map.cells[cell],
                    terrain::HIGH_GRASS | terrain::FURROWED_GRASS
                )
            {
                level.map.cells[cell] = terrain::GRASS;
                flags.los_blocking[cell] = false;
            }
        }
    } else {
        for cell in 0..len {
            if level.has_mob(cell)
                && matches!(
                    level.map.cells[cell],
                    terrain::HIGH_GRASS | terrain::FURROWED_GRASS
                )
            {
                level.map.cells[cell] = terrain::GRASS;
            }
        }
    }
}

/// Derived terrain flags for one fully painted level.
///
/// [`Self::build`] fills every map. [`Self::build_for_generation`], which is
/// what the search runs, fills only the four maps generation reads and leaves
/// the rest empty rather than paying for an allocation and a zeroing pass per
/// floor, so indexing them after that constructor panics rather than reading
/// `false`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LevelFlags {
    pub passable: Vec<bool>,
    pub los_blocking: Vec<bool>,
    pub flammable: Vec<bool>,
    pub secret: Vec<bool>,
    pub solid: Vec<bool>,
    pub avoid: Vec<bool>,
    pub water: Vec<bool>,
    pub pit: Vec<bool>,
    pub open_space: Vec<bool>,
    pub discoverable: Vec<bool>,
}

impl LevelFlags {
    /// Builds all flag maps in the official operation order, including forced
    /// solid borders, large-mob open-space detection, and `cleanWalls`.
    ///
    /// # Panics
    ///
    /// Panics for maps smaller than 3×3, which cannot be a generated level,
    /// or for invalid terrain identifiers.
    #[must_use]
    pub fn build(map: &GridMap, sewer: bool) -> Self {
        let mut flags = Self::build_for_generation(map);
        // `build_for_generation` leaves the maps generation never reads
        // empty; the full build is the one that populates them.
        let length = map.len();
        flags.flammable = vec![false; length];
        flags.secret = vec![false; length];
        flags.avoid = vec![false; length];
        flags.water = vec![false; length];
        flags.pit = vec![false; length];
        flags.discoverable = vec![false; length];

        for (cell, &tile) in map.cells.iter().enumerate() {
            let terrain_flags = terrain::flags(tile);
            flags.flammable[cell] = terrain_flags & terrain::FLAMABLE != 0;
            flags.secret[cell] = terrain_flags & terrain::SECRET != 0;
            flags.avoid[cell] = terrain_flags & terrain::AVOID != 0;
            flags.water[cell] = terrain_flags & terrain::LIQUID != 0;
            flags.pit[cell] = terrain_flags & terrain::PIT != 0;
        }

        if sewer {
            for (cell, &tile) in map.cells.iter().enumerate() {
                if matches!(tile, terrain::REGION_DECO | terrain::REGION_DECO_ALT) {
                    flags.flammable[cell] = true;
                }
            }
        }

        let length = map.len();
        let width = usize::try_from(map.width).expect("positive map width");
        let last_row = length - width;
        for x in 0..width {
            flags.avoid[x] = false;
            flags.avoid[last_row + x] = false;
        }
        for row_start in (width..last_row).step_by(width) {
            flags.avoid[row_start] = false;
            flags.avoid[row_start + width - 1] = false;
        }

        let width_i32 = map.width;
        let neighbours9 = [
            -width_i32 - 1,
            -width_i32,
            -width_i32 + 1,
            -1,
            0,
            1,
            width_i32 - 1,
            width_i32,
            width_i32 + 1,
        ];
        for (cell, discoverable) in flags.discoverable.iter_mut().enumerate().take(length) {
            let cell_i32 = i32::try_from(cell).expect("generated map length fits Java int");
            *discoverable = neighbours9.iter().any(|&offset| {
                let neighbour = cell_i32.wrapping_add(offset);
                let Ok(neighbour) = usize::try_from(neighbour) else {
                    return false;
                };
                neighbour < length
                    && !matches!(map.cells[neighbour], terrain::WALL | terrain::WALL_DECO)
            });
        }
        flags
    }

    /// Builds exactly the flag maps generation consumes — `passable`,
    /// `los_blocking`, `solid`, and `open_space` — in the official operation
    /// order. The remaining maps (`flammable`, `secret`, `avoid`, `water`,
    /// `pit`, `discoverable`) are never read during seed generation, so they
    /// are left empty rather than allocated and zeroed once per floor; use
    /// [`Self::build`] when those matter.
    ///
    /// # Panics
    ///
    /// Panics for maps smaller than 3×3, which cannot be a generated level,
    /// or for invalid terrain identifiers.
    #[must_use]
    pub fn build_for_generation(map: &GridMap) -> Self {
        assert!(map.width >= 3 && map.height >= 3, "level map is too small");
        let length = map.len();
        let width = usize::try_from(map.width).expect("positive map width");
        let height = length / width;
        let mut flags = Self {
            passable: vec![false; length],
            los_blocking: vec![false; length],
            flammable: Vec::new(),
            secret: Vec::new(),
            solid: vec![false; length],
            avoid: Vec::new(),
            water: Vec::new(),
            pit: Vec::new(),
            open_space: vec![false; length],
            discoverable: Vec::new(),
        };

        let use_bits = width <= 64;
        let (mut stack_clear, mut heap_clear) = ([0_u64; 64], Vec::new());
        let clear_rows: &mut [u64] = if !use_bits {
            &mut []
        } else if height <= 64 {
            &mut stack_clear[..height]
        } else {
            heap_clear.resize(height, 0);
            &mut heap_clear
        };

        for y in 0..height {
            let base = y * width;
            let row_tiles = &map.cells[base..base + width];
            let row_passable = &mut flags.passable[base..base + width];
            let row_los = &mut flags.los_blocking[base..base + width];
            let row_solid = &mut flags.solid[base..base + width];
            if y == 0 || y + 1 == height {
                for &tile in row_tiles {
                    let _ = terrain::flags(tile);
                }
                row_los.fill(true);
                row_solid.fill(true);
                continue;
            }
            let _ = (
                terrain::flags(row_tiles[0]),
                terrain::flags(row_tiles[width - 1]),
            );
            (row_los[0], row_solid[0]) = (true, true);
            (row_los[width - 1], row_solid[width - 1]) = (true, true);
            let mut clear = 0_u64;
            for x in 1..width - 1 {
                let tf = terrain::flags(row_tiles[x]);
                row_passable[x] = tf & terrain::PASSABLE != 0;
                row_los[x] = tf & terrain::LOS_BLOCKING != 0;
                row_solid[x] = tf & terrain::SOLID != 0;
                if use_bits {
                    let is_clear = (tf & (terrain::SOLID | terrain::PASSABLE)) != terrain::SOLID;
                    clear |= u64::from(is_clear) << x;
                }
            }
            if let Some(slot) = clear_rows.get_mut(y) {
                *slot = clear;
            }
        }

        if use_bits {
            build_open_space_bits(&mut flags.open_space, clear_rows, width, height);
        } else {
            build_open_space_scalar(&mut flags, map.width, length);
        }
        flags
    }
}

/// `Level.buildFlagMaps`'s open-space rule: a cell is open space when it is
/// open/passable (`!solid || passable`) and some `PathFinder.CIRCLE8`
/// (diagonal, next cardinal, next diagonal) triple — visited in N/E/S/W
/// order — is entirely open/passable. The early-exit walk over the four
/// triples reduces to an OR of the four all-clear patterns, evaluated here
/// directly from the pre-built `clear_rows` bitmasks.
fn build_open_space_bits(open_space: &mut [bool], clear_rows: &[u64], width: usize, height: usize) {
    let row_mask = if width == 64 {
        u64::MAX
    } else {
        (1_u64 << width) - 1
    };
    for y in 1..height.saturating_sub(1) {
        let above = clear_rows[y - 1];
        let row = clear_rows[y];
        let below = clear_rows[y + 1];
        let north = above & (above >> 1) & (row >> 1);
        let east = (row >> 1) & (below >> 1) & below;
        let south = below & (below << 1) & (row << 1);
        let west = (row << 1) & (above << 1) & above;
        let open = row & (north | east | south | west) & row_mask;
        let base = y * width;
        crate::bit_rows::unpack(open, &mut open_space[base..base + width]);
    }
}

fn build_open_space_scalar(flags: &mut LevelFlags, width_i32: i32, length: usize) {
    let circle8_triples = [
        (-width_i32, -width_i32 + 1, 1),
        (1, width_i32 + 1, width_i32),
        (width_i32, width_i32 - 1, -1),
        (-1, -width_i32 - 1, -width_i32),
    ];
    for cell in 0..length {
        flags.open_space[cell] = false;
        if flags.solid[cell] && !flags.passable[cell] {
            continue;
        }
        let cell_i32 = i32::try_from(cell).expect("generated map length fits Java int");
        for (cardinal, diagonal_next, cardinal_next) in circle8_triples {
            let diagonal = offset_index(cell_i32, cardinal);
            let first = offset_index(cell_i32, diagonal_next);
            let second = offset_index(cell_i32, cardinal_next);
            if open_or_passable(flags, diagonal)
                && open_or_passable(flags, first)
                && open_or_passable(flags, second)
            {
                flags.open_space[cell] = true;
                break;
            }
        }
    }
}

fn open_or_passable(flags: &LevelFlags, cell: usize) -> bool {
    !flags.solid[cell] || flags.passable[cell]
}

fn offset_index(cell: i32, offset: i32) -> usize {
    usize::try_from(cell.wrapping_add(offset)).expect("open-space neighbour is in map bounds")
}

#[cfg(test)]
mod tests {
    use crate::geometry::{GridMap, terrain};

    use super::LevelFlags;

    #[test]
    fn borders_open_space_and_sewer_barrels_match_level_rules() {
        let mut map = GridMap::new(5, 5, terrain::EMPTY);
        map.set(2, 2, terrain::REGION_DECO);
        let flags = LevelFlags::build(&map, true);

        for cell in [0, 1, 2, 3, 4, 5, 9, 10, 14, 15, 19, 20, 21, 22, 23, 24] {
            assert!(flags.solid[cell]);
            assert!(flags.los_blocking[cell]);
            assert!(!flags.passable[cell]);
        }
        assert!(flags.flammable[12]);
        assert!(flags.solid[12]);
        assert!(!flags.open_space[12]);
        // The one-cell interior ring has no open 2x2 corner once the center
        // barrel and forced map border are treated as solid.
        assert!(!flags.open_space[6]);
        assert!(flags.discoverable[0]);
    }

    #[test]
    fn clean_walls_marks_only_walls_near_non_wall_terrain() {
        let mut map = GridMap::new(5, 5, terrain::WALL);
        map.set(2, 2, terrain::EMPTY);
        let flags = LevelFlags::build(&map, false);
        for y in 0..5 {
            for x in 0..5 {
                let cell = usize::try_from(x + y * 5).unwrap();
                assert_eq!(
                    flags.discoverable[cell],
                    (1..=3).contains(&x) && (1..=3).contains(&y)
                );
            }
        }
    }
}
