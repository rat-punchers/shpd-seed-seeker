//! Core ABI layout, Pod round-trip, and scratchpad tests for `flat_abi` / `flat_scratch`.

#[path = "flat_abi_conv_tests.rs"]
mod conv;
#[path = "flat_abi_lut_tests.rs"]
mod luts;
#[path = "flat_abi_room_tests.rs"]
mod rooms;

use core::mem::{align_of, offset_of, size_of};

use bytemuck::{Pod, Zeroable, bytes_of, bytes_of_mut, from_bytes};

use crate::flat_abi::{
    FlatBuilderGraph, FlatDoor, FlatFloorScratch, FlatGridBuilderJobIn, FlatGridBuilderJobOut,
    FlatMazeJob, FlatPatchJob, FlatPreflightQuery, FlatRoomMeta, FlatRunState, FlatSeedBatchHeader,
    FlatWorldItem, FlatWorldOut, U64LoHi,
};
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::room::{DoorType, Room, SpecialRoomKind, StandardRoomKind};

pub(crate) fn assert_pod_roundtrip<T: Pod + PartialEq + core::fmt::Debug>(val: &T) {
    let raw = bytes_of(val);
    assert_eq!(raw.len(), size_of::<T>());
    let mut copy = T::zeroed();
    bytes_of_mut(&mut copy).copy_from_slice(raw);
    let view: &T = from_bytes(bytes_of(&copy));
    assert_eq!(view, val);
}

#[test]
fn flat_abi_exact_sizes_alignments_and_offsets_match_locks() {
    assert_eq!((size_of::<U64LoHi>(), align_of::<U64LoHi>()), (8, 8));
    assert_eq!(
        (
            size_of::<FlatSeedBatchHeader>(),
            align_of::<FlatSeedBatchHeader>()
        ),
        (32, 16)
    );
    assert_eq!(
        (
            size_of::<FlatPreflightQuery>(),
            align_of::<FlatPreflightQuery>()
        ),
        (256, 16)
    );
    assert_eq!(
        (size_of::<FlatRunState>(), align_of::<FlatRunState>()),
        (1_312, 16)
    );
    assert_eq!(
        (size_of::<FlatRoomMeta>(), align_of::<FlatRoomMeta>()),
        (32, 16)
    );
    assert_eq!((size_of::<FlatDoor>(), align_of::<FlatDoor>()), (16, 16));
    assert_eq!(
        (
            size_of::<FlatBuilderGraph>(),
            align_of::<FlatBuilderGraph>()
        ),
        (3_888, 16)
    );
    assert_eq!(
        (
            size_of::<FlatFloorScratch>(),
            align_of::<FlatFloorScratch>()
        ),
        (9_408, 16)
    );
    assert_eq!(
        (size_of::<FlatWorldItem>(), align_of::<FlatWorldItem>()),
        (16, 16)
    );
    assert_eq!(
        (size_of::<FlatWorldOut>(), align_of::<FlatWorldOut>()),
        (4_544, 16)
    );
    assert_eq!(
        (
            size_of::<FlatGridBuilderJobIn>(),
            align_of::<FlatGridBuilderJobIn>()
        ),
        (128, 16)
    );
    assert_eq!(
        (
            size_of::<FlatGridBuilderJobOut>(),
            align_of::<FlatGridBuilderJobOut>()
        ),
        (512, 16)
    );
    assert_eq!(
        (size_of::<FlatPatchJob>(), align_of::<FlatPatchJob>()),
        (544, 16)
    );
    assert_eq!(
        (size_of::<FlatMazeJob>(), align_of::<FlatMazeJob>()),
        (256, 16)
    );

    // #44 Lock #1: FlatWorldOut ring_gems: [u32; 4] -> zero hidden padding
    assert_eq!(offset_of!(FlatWorldOut, quests_summary), 368);
    assert_eq!(offset_of!(FlatWorldOut, ring_gems), 384);
    assert_eq!(offset_of!(FlatWorldOut, initial_artifact_seed), 400);
    assert_eq!(offset_of!(FlatWorldOut, artifact_dropped_count), 408);
    assert_eq!(offset_of!(FlatWorldOut, _pad_hdr), 412);
    assert_eq!(offset_of!(FlatWorldOut, artifact_dropped), 416);
    assert_eq!(offset_of!(FlatWorldOut, items), 448);

    // #44 Lock #2: FlatFloorScratch 9 separate bitboards + exact 512B aux block
    assert_eq!(offset_of!(FlatFloorScratch, map_u32), 32);
    assert_eq!(offset_of!(FlatFloorScratch, empty_rows), 4_128);
    assert_eq!(offset_of!(FlatFloorScratch, passable_rows), 4_640);
    assert_eq!(offset_of!(FlatFloorScratch, solid_rows), 5_152);
    assert_eq!(offset_of!(FlatFloorScratch, open_space_rows), 5_664);
    assert_eq!(offset_of!(FlatFloorScratch, heap_rows), 6_176);
    assert_eq!(offset_of!(FlatFloorScratch, mob_rows), 6_688);
    assert_eq!(offset_of!(FlatFloorScratch, trap_rows), 7_200);
    assert_eq!(offset_of!(FlatFloorScratch, destructive_trap_rows), 7_712);
    assert_eq!(offset_of!(FlatFloorScratch, plant_rows), 8_224);
    assert_eq!(offset_of!(FlatFloorScratch, entrance_los_17x17), 8_736);
    assert_eq!(offset_of!(FlatFloorScratch, entrance_excl_17x17), 8_816);
    assert_eq!(offset_of!(FlatFloorScratch, bridge_rects), 8_896);
    assert_eq!(offset_of!(FlatFloorScratch, primary_heap_cells), 9_024);
    assert_eq!(offset_of!(FlatFloorScratch, aux_meta), 9_088);
    assert_eq!(offset_of!(FlatFloorScratch, patch_rows_scratch), 9_152);

    // #44 Lock #3: FlatBuilderGraph insertion-ordered nb_id lists
    assert_eq!(offset_of!(FlatBuilderGraph, rooms), 32);
    assert_eq!(offset_of!(FlatBuilderGraph, nb_mask), 1_568);
    assert_eq!(offset_of!(FlatBuilderGraph, conn_mask), 1_952);
    assert_eq!(offset_of!(FlatBuilderGraph, nb_list_u32), 2_336);
    assert_eq!(offset_of!(FlatBuilderGraph, conn_list_u32), 3_104);
    assert_eq!(offset_of!(FlatBuilderGraph, edge_header), 3_872);
}

#[test]
fn flat_abi_bytemuck_bytes_roundtrip_for_all_structs() {
    let mut u = U64LoHi::from_u64(0x1234_5678_9ABC_DEF0);
    assert_eq!(u.to_u64(), 0x1234_5678_9ABC_DEF0);
    assert_pod_roundtrip(&u);
    u = U64LoHi::from_i64(-987_654_321_012_345);
    assert_eq!(u.to_i64(), -987_654_321_012_345);

    let mut hdr = FlatSeedBatchHeader::zeroed();
    hdr.start_seed = U64LoHi::from_u64(42);
    hdr.count = 1024;
    assert_pod_roundtrip(&hdr);

    let mut pq = FlatPreflightQuery::zeroed();
    pq.flags = 0x5A;
    pq.vault_slot_masks[3][2] = 0xDEAD_BEEF;
    assert_pod_roundtrip(&pq);

    let mut run = FlatRunState::zeroed();
    run.dungeon_seed = U64LoHi::from_i64(777);
    run.category_probs[5] = 2.5;
    run.deck_probs[154] = 1.0;
    assert_pod_roundtrip(&run);

    let door = FlatDoor::new(7, 11, 2, 9, DoorType::Locked, FlatDoor::FLAG_LOCKED);
    assert_eq!(
        (door.r0(), door.r1(), door.door_type_u8(), door.flags()),
        (2, 9, DoorType::Locked as u8, 1)
    );
    assert_pod_roundtrip(&door);

    let mut graph = FlatBuilderGraph::zeroed();
    graph.depth = 14;
    graph.curve_intensity = 0.75;
    assert_pod_roundtrip(&graph);

    let mut floor = FlatFloorScratch::new_zeroed();
    floor.clear_for_floor(32, 32, 3, 2).unwrap();
    floor.map_u8_mut()[35] = 29;
    assert_eq!(floor.map_u8()[35], 29);
    assert_eq!(floor.map_u32[8], 29_u32 << 24);
    FlatFloorScratch::set_bit(&mut floor.heap_rows, 5, 7);
    assert!(FlatFloorScratch::test_bit(&floor.heap_rows, 5, 7));
    assert!(!FlatFloorScratch::test_bit(&floor.mob_rows, 5, 7));
    assert_pod_roundtrip(&floor);

    let mut wo = FlatWorldOut::zeroed();
    wo.seed = U64LoHi::from_u64(12345);
    assert_pod_roundtrip(&wo);

    assert_pod_roundtrip(&FlatGridBuilderJobIn::zeroed());
    assert_pod_roundtrip(&FlatGridBuilderJobOut::zeroed());
    let mut pj = FlatPatchJob::zeroed();
    pj.fill = 0.30;
    assert_pod_roundtrip(&pj);
    assert_pod_roundtrip(&FlatMazeJob::zeroed());
}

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

    let abi = scratch.export_abi(0xABCD, 2, 1, 0.5, 0.25, 1, 0, 1, 3);
    assert_eq!(abi.room_count, 4);
    assert_eq!(abi.edge_header, [2, 0, 1, 3]);
    assert_eq!(abi.nb_list_u32[0][0].to_le_bytes(), [3, 1, 0, 0]);
    assert_eq!(abi.conn_list_u32[0][0].to_le_bytes(), [3, 1, 0, 0]);
    assert_eq!(abi.nb_mask[0].to_u64(), (1 << 3) | (1 << 1));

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
