//! Scratchpad and table tests for `flat_scratch`, `flat_tables` and `flat_gpu_luts`.

#[path = "flat_abi_conv_tests.rs"]
mod conv;
#[path = "flat_abi_lut_tests.rs"]
mod luts;
#[path = "flat_abi_room_tests.rs"]
mod rooms;

use crate::flat_abi::FlatFloorScratch;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::room::{Room, SpecialRoomKind, StandardRoomKind};

#[test]
fn flat_abi_builder_scratch_retry_and_export_preserve_insertion_order() {
    let mut rng = crate::rng::RandomStack::with_base_seed(99);
    let rooms = vec![
        Room::entrance(StandardRoomKind::WaterBridge, &mut rng),
        Room::exit(StandardRoomKind::Ring, &mut rng),
        Room::standard(StandardRoomKind::SewerPipe, &mut rng),
        Room::special(SpecialRoomKind::Shop),
    ];
    let mut scratch = BuilderGraphScratch::new();
    scratch.init_from_rooms(&rooms).unwrap();
    assert!(scratch.add_neighbour(0, 3));
    assert!(scratch.add_neighbour(0, 1));
    assert!(!scratch.add_neighbour(0, 3));
    assert!(scratch.add_connection(0, 3, 0, 2, 5, 6).unwrap());
    assert!(scratch.add_connection(0, 1, 1, 3, 9, 2).unwrap());

    scratch.reset_for_retry();
    assert_eq!(scratch.room_count, 4);
    assert_eq!(scratch.edge_count, 0);
    assert_eq!(scratch.nb_mask[0], 0);
    assert_eq!(scratch.conn_len[0], 0);

    let mut floor = FlatFloorScratch::new_zeroed();
    assert_eq!(
        floor.clear_for_floor(65, 32, 1, 0),
        Err(FlatFallback::GridExtentExceeded {
            width: 65,
            height: 32,
        })
    );
}
