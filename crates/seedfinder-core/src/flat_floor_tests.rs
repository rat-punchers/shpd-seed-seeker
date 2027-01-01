//! Bit-exact parity of the Tier-1 floor engine at every region and boss
//! boundary, and its fallback on oversized floors.

use crate::challenges::Challenges;
use crate::flat_engine::painter_doors::{MAX_DOOR_ROOMS, normalize_rooms_flat};
use crate::flat_scratch::FlatFallback;
use crate::geometry::Rect;
use crate::level::Feeling;
use crate::main_world::{generate_main_world, generate_main_world_reference};
use crate::room::{ConnectionRoomKind, Room};
use crate::seed::DungeonSeed;

#[test]
fn flat_matches_canonical_at_all_region_and_boss_boundaries() {
    for value in (0_u64..10).map(|v| v * 37 + 3) {
        let seed = DungeonSeed::new(value).unwrap();
        for depth in [1_u8, 4, 5, 6, 9, 10, 14, 15, 19, 20, 21, 24] {
            assert_eq!(
                generate_main_world(seed, depth).unwrap(),
                generate_main_world_reference(seed, depth, Challenges::NONE, None).unwrap(),
                "seed {seed} depth {depth}"
            );
        }
    }
}

#[test]
fn oversized_or_overfull_floors_leave_the_flat_path() {
    let mk = |rect| {
        let mut r = Room::connection(ConnectionRoomKind::Tunnel);
        r.bounds = rect;
        r
    };
    let mut wide = [mk(Rect::new(0, 0, 64, 5))];
    assert!(matches!(
        normalize_rooms_flat(&mut wide, Feeling::None),
        Err(FlatFallback::GridExtentExceeded { width: 67, .. })
    ));
    assert_eq!(wide[0].bounds, Rect::new(0, 0, 64, 5));
    let mut too_many: Vec<Room> = (0..=MAX_DOOR_ROOMS)
        .map(|_| mk(Rect::new(0, 0, 4, 4)))
        .collect();
    assert_eq!(
        normalize_rooms_flat(&mut too_many, Feeling::None),
        Err(FlatFallback::RoomCapExceeded(MAX_DOOR_ROOMS + 1))
    );
    assert!(too_many.iter().all(|r| r.bounds == Rect::new(0, 0, 4, 4)));
}
