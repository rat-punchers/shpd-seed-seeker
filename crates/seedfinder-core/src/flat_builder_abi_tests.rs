//! `FlatBuilderGraph` WGSL ABI round-trip, `FlatFallback` (`>48` rooms), and zero-heap
//! `InlineRoomIds` / `InlineConnections` / `SmallDoors` unit tests.

use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_ROOMS};
use crate::geometry::Point;
use crate::level_prelude::{Feeling, LimitedDrops};
use crate::quests::QuestState;
use crate::regular_level::init_regular_rooms;
use crate::rng::RandomStack;
use crate::room::{
    ConnectionRoomKind, Door, DoorType, InlineConnections, InlineRoomIds, Room, RoomConnection,
    SmallDoors, create_entrance_room, create_exit_room, create_standard_room, room_doors,
};
use crate::run::initialize_run;

use super::flat_tests::assert_rooms_bit_exact;
use super::{
    BUILDER_KIND_FIGURE_EIGHT, BUILDER_KIND_LOOP, Builder, BuilderKind, FigureEightBuilder,
    GRAPH_STATUS_BUILD_FAILED, GRAPH_STATUS_NEEDS_CPU_FALLBACK, GRAPH_STATUS_OK, LoopBuilder,
    RegularLevelBuilder, build_distance_map_flat, export_flat_builder_graph_from_rooms,
    rooms_from_flat_builder_graph,
};

#[test]
fn flat_builder_graph_abi_round_trip_and_fallback_flags() {
    let mut scratch = BuilderGraphScratch::new();
    let (mut out, mut decoded) = (Vec::new(), Vec::new());
    let (mut saw_loop, mut saw_fig8) = (false, false);

    for seed in 1_i64..40 {
        let depth = if seed % 2 == 0 { 6 } else { 11 };
        let mut run = initialize_run(seed * 7919);
        let mut limited = LimitedDrops::default();
        let mut quests = QuestState::new();
        let mut rng = RandomStack::with_base_seed(seed * 7919);
        let mut builder = RegularLevelBuilder::for_regular_level(&mut rng);
        let init = init_regular_rooms(
            &mut run,
            &mut limited,
            &mut quests,
            depth,
            Feeling::None,
            &mut rng,
        )
        .unwrap();
        let (attempts, stayed_flat) = builder.build_until_success_with_scratch(
            &init.rooms,
            &mut scratch,
            &mut out,
            depth,
            &mut rng,
            &mut |r, _| r.set_shop_minimum_dimension(8),
        );
        if !stayed_flat {
            continue;
        }
        let entrance = out.iter().position(Room::is_entrance).unwrap();
        let dist = build_distance_map_flat(&mut scratch, entrance, false);
        let state = rng.current_generator().state();
        let graph = builder.export_flat_graph(&scratch, state, depth, true, false, attempts);
        assert_eq!(graph.status_flags, GRAPH_STATUS_OK);
        assert_eq!(graph.edge_header[1], u32::try_from(entrance).unwrap());
        assert_eq!(graph.edge_header[3], attempts);
        assert_eq!(graph.room_count as usize, out.len());
        match builder.kind() {
            BuilderKind::Loop => {
                assert_eq!(graph.builder_kind, BUILDER_KIND_LOOP);
                saw_loop = true;
            }
            BuilderKind::FigureEight => {
                assert_eq!(graph.builder_kind, BUILDER_KIND_FIGURE_EIGHT);
                saw_fig8 = true;
            }
        }
        rooms_from_flat_builder_graph(&graph, &mut decoded).expect("ABI decode");
        assert_rooms_bit_exact(&decoded, &out, "FlatBuilderGraph round-trip");
        for (i, r) in decoded.iter().enumerate() {
            assert_eq!(r.distance, dist[i].clamp(0, 255));
        }
        let fb = builder.export_flat_graph(&scratch, state, depth, true, true, attempts);
        assert_ne!(fb.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK, 0);
        let fail = builder.export_flat_graph(&scratch, state, depth, false, false, attempts);
        assert_ne!(fail.status_flags & GRAPH_STATUS_BUILD_FAILED, 0);
        if saw_loop && saw_fig8 {
            break;
        }
    }
    assert!(saw_loop && saw_fig8);
}

#[test]
fn flat_fallback_over_48_rooms_matches_legacy_bit_exact() {
    for is_fig8 in [false, true] {
        let mut rng = RandomStack::with_base_seed(if is_fig8 { 2026 } else { 1013 });
        let mut initial = vec![
            create_entrance_room(1, &mut rng),
            create_exit_room(1, &mut rng),
        ];
        for _ in 2..(MAX_FLAT_ROOMS + 2) {
            let mut r = create_standard_room(1, &mut rng);
            assert!(r.set_size_category_for_value(3, &mut rng));
            initial.push(r);
        }
        let mut builder = if is_fig8 {
            RegularLevelBuilder::FigureEight(
                FigureEightBuilder::default().set_loop_shape(2, 0.5, 0.0),
            )
        } else {
            RegularLevelBuilder::Loop(LoopBuilder::default().set_loop_shape(2, 0.4, 0.2))
        };
        let mut scratch = BuilderGraphScratch::new();
        assert_eq!(
            scratch.init_from_rooms(&initial),
            Err(FlatFallback::RoomCapExceeded(MAX_FLAT_ROOMS + 2))
        );

        let (mut fb, mut lb) = (builder.clone(), builder.clone());
        let (mut fr, mut lr) = (rng.clone(), rng.clone());
        let (mut f_rooms, mut l_rooms) = (initial.clone(), initial.clone());
        let ok_f = fb.build_with_shop_size_hook(&mut f_rooms, 1, &mut fr, &mut |_, _| {});
        let ok_l = lb.build_legacy_with_shop_size_hook(&mut l_rooms, 1, &mut lr, &mut |_, _| {});
        assert_eq!(ok_f, ok_l);
        assert_eq!(
            fr.current_generator().state(),
            lr.current_generator().state()
        );
        if ok_f {
            assert_rooms_bit_exact(&f_rooms, &l_rooms, "over-48 fallback");
        }

        let mut out = Vec::new();
        let (_, stayed_flat) = builder.build_until_success_with_scratch(
            &initial,
            &mut scratch,
            &mut out,
            1,
            &mut rng,
            &mut |_, _| {},
        );
        assert!(!stayed_flat);
        let bk = if is_fig8 {
            BUILDER_KIND_FIGURE_EIGHT
        } else {
            BUILDER_KIND_LOOP
        };
        let graph = export_flat_builder_graph_from_rooms(&out, 0, 1, bk, 0.0, 0.0, true, 1);
        assert_ne!(graph.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK, 0);
    }
}

#[test]
fn inline_room_ids_connections_and_small_doors_unit() {
    let mut ids = InlineRoomIds::new();
    for i in 0..35_usize {
        ids.push(if i == 33 { 70 } else { i });
    }
    assert_eq!(ids.len(), 35);
    assert!(ids.contains(&0) && ids.contains(&31) && ids.contains(&70) && !ids.contains(&63));
    assert_eq!(ids.pop(), Some(34));
    ids.retain(|&id| id % 2 == 0);
    assert!(ids.contains(&70) && !ids.contains(&1));
    let mut ids2 = InlineRoomIds::new();
    ids2.clone_from(&ids);
    assert_eq!(&*ids2, &*ids);
    ids.clear();
    assert!(ids.is_empty());

    let mut conns = InlineConnections::new();
    for i in 0..20_usize {
        let px = i32::try_from(i).unwrap();
        conns.push(RoomConnection {
            room: i,
            door: Some(Door {
                point: Point::new(px, 0),
                door_type: DoorType::Regular,
                type_locked: false,
            }),
        });
    }
    assert_eq!(conns.len(), 20);
    assert!(conns.contains_room(19) && !conns.contains_room(25));
    conns[0].door.as_mut().unwrap().type_locked = true;
    assert!(conns[0].door.unwrap().type_locked);
    conns.retain(|c| c.room < 4);
    assert_eq!(conns.len(), 4);

    let mut rooms = vec![Room::connection(ConnectionRoomKind::Tunnel); 5];
    for i in 1..5 {
        let px = i32::try_from(i).unwrap();
        rooms[0].connected.push(RoomConnection {
            room: i,
            door: Some(Door::new(Point::new(px, 2))),
        });
    }
    let doors: SmallDoors = room_doors(&rooms, 0);
    let copied = doors;
    assert_eq!(copied.len(), 4);
    assert_eq!(copied.into_iter().collect::<Vec<_>>(), &*doors);
}
