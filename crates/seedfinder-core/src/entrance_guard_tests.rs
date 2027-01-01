use super::{EntranceExclusion, FlatExclusion};
use crate::geometry::{GridMap, PathFinder, Point, Rect, cast_shadow, terrain};
use crate::level::bitboards::FloorBitboards;
use crate::level_flags::LevelFlags;
use crate::rng::JavaRandom;

#[test]
#[allow(clippy::cast_sign_loss)]
fn entrance_exclusion_matches_cast_shadow_and_pathfinder_on_edges_and_interior() {
    let mut rng = JavaRandom::new(0x5A1E_7777);
    for case in 0..256 {
        let (width, height) = (rng.next_i32_bound(28) + 9, rng.next_i32_bound(28) + 9);
        let len = (width * height) as usize;
        let mut flags = LevelFlags {
            passable: vec![true; len],
            los_blocking: vec![false; len],
            flammable: Vec::new(),
            secret: Vec::new(),
            solid: vec![false; len],
            avoid: Vec::new(),
            water: Vec::new(),
            pit: Vec::new(),
            open_space: vec![true; len],
            discoverable: Vec::new(),
        };
        for i in 0..len {
            let wall = rng.next_i32_bound(3) == 0;
            flags.solid[i] = wall;
            flags.los_blocking[i] = wall || rng.next_i32_bound(6) == 0;
            flags.passable[i] = !wall || rng.next_i32_bound(5) == 0;
        }
        let (ex, ey) = match case % 8 {
            0 => (0, 0),
            1 => (width - 1, height - 1),
            2 => (2, height / 2),
            3 => (width - 2, 1),
            4 => (width / 2, 0),
            _ => (rng.next_i32_bound(width), rng.next_i32_bound(height)),
        };
        let entrance_cell = (ey * width + ex) as usize;
        let ent_bounds = Rect::new(
            (ex - 2).max(0),
            (ey - 2).max(0),
            (ex + 2).min(width - 1),
            (ey + 2).min(height - 1),
        );
        let mut expected_fov = vec![false; len];
        cast_shadow(ex, ey, width, &mut expected_fov, &flags.los_blocking, 8);
        let mut walkable: Vec<bool> = flags.solid.iter().map(|s| !s).collect();
        for y in ent_bounds.top + 1..ent_bounds.bottom {
            for x in ent_bounds.left + 1..ent_bounds.right {
                let cell = (y * width + x) as usize;
                if flags.passable[cell] {
                    walkable[cell] = true;
                }
            }
        }
        let mut finder = PathFinder::new(width, height);
        finder.build_distance_map_limited(entrance_cell, &walkable, 8);
        let actual = EntranceExclusion::build(width, height, entrance_cell, ent_bounds, &flags);
        for y in 0..height {
            for x in 0..width {
                let cell = (y * width + x) as usize;
                let expected = expected_fov[cell] || finder.distance[cell] != i32::MAX;
                assert_eq!(
                    actual.is_blocked(Point::new(x, y), cell),
                    expected,
                    "case={case}"
                );
            }
        }
    }
}

#[test]
#[allow(clippy::cast_sign_loss)]
fn entrance_exclusion_from_flat_map_matches_build_on_edges_and_64x64() {
    let tiles = [
        terrain::EMPTY,
        terrain::WALL,
        terrain::DOOR,
        terrain::HIGH_GRASS,
        terrain::CHASM,
        terrain::WATER,
        terrain::STATUE,
        terrain::BOOKSHELF,
        terrain::LOCKED_DOOR,
        terrain::CRYSTAL_DOOR,
    ];
    let mut rng = JavaRandom::new(0xF1A7_E477);
    let mut bits = FloorBitboards::new();
    for case in 0..256 {
        let (width, height) = if case % 16 == 0 {
            (64, 64)
        } else {
            (rng.next_i32_bound(56) + 9, rng.next_i32_bound(56) + 9)
        };
        let mut map = GridMap::new(width, height, terrain::WALL);
        let tile_count = i32::try_from(tiles.len()).expect("small tile table");
        for cell in &mut map.cells {
            let idx = usize::try_from(rng.next_i32_bound(tile_count)).expect("non-negative");
            *cell = tiles[idx];
        }
        let flags = LevelFlags::build_for_generation(&map);
        bits.reset(width as usize, height as usize);
        bits.build_terrain_flags(&map);
        let (ex, ey) = match case % 8 {
            0 => (0, 0),
            1 => (width - 1, height - 1),
            2 => (2, height / 2),
            3 => (width - 2, 1),
            4 => (width / 2, 0),
            5 => (width - 1, height / 2),
            _ => (rng.next_i32_bound(width), rng.next_i32_bound(height)),
        };
        let entrance_cell = (ey * width + ex) as usize;
        let ent_bounds = Rect::new(
            (ex - 3).max(0),
            (ey - 3).max(0),
            (ex + 3).min(width - 1),
            (ey + 3).min(height - 1),
        );
        let legacy = EntranceExclusion::build(width, height, entrance_cell, ent_bounds, &flags);
        let mut flat = FlatExclusion::new(&bits, entrance_cell, ent_bounds);
        for y in 0..height {
            for x in 0..width {
                let cell = (y * width + x) as usize;
                assert_eq!(
                    flat.is_blocked(&map, &bits, Point::new(x, y), cell),
                    legacy.is_blocked(Point::new(x, y), cell),
                    "case={case} {width}x{height} ent=({ex},{ey}) pt=({x},{y})"
                );
            }
        }
    }
}
