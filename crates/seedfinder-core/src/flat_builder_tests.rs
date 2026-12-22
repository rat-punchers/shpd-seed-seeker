//! Differential parity tests across `1,024` real regular floors (Sewers/Prison/Caves/City/Halls,
//! both `LoopBuilder` and `FigureEightBuilder`, including retry-heavy and shop floors).

use crate::flat_scratch::BuilderGraphScratch;
use crate::geometry::Point;
use crate::level_prelude::{Feeling, LimitedDrops};
use crate::painter::build_room_distance_map;
use crate::quests::QuestState;
use crate::regular_level::init_regular_rooms;
use crate::rng::{RandomStack, seed_for_depth};
use crate::room::{Door, Room};
use crate::run::initialize_run;

use super::{Builder, BuilderKind, RegularLevelBuilder, build_distance_map_flat};

const REAL_DEPTHS: [u32; 20] = [
    1, 2, 3, 4, 6, 7, 8, 9, 11, 12, 13, 14, 16, 17, 18, 19, 21, 22, 23, 24,
];
const FEELINGS: [Feeling; 5] = [
    Feeling::None,
    Feeling::Large,
    Feeling::Chasm,
    Feeling::Dark,
    Feeling::Secrets,
];

pub(super) fn assert_rooms_bit_exact(actual: &[Room], expected: &[Room], ctx: &str) {
    assert_eq!(actual.len(), expected.len(), "room count ({ctx})");
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(a.kind, e.kind, "room[{i}].kind ({ctx})");
        assert_eq!(a.size_category, e.size_category, "room[{i}].cat ({ctx})");
        assert_eq!(
            a.minimum_dimension_override, e.minimum_dimension_override,
            "room[{i}].min_ov ({ctx})"
        );
        assert_eq!(a.bounds, e.bounds, "room[{i}].bounds ({ctx})");
        assert_eq!(
            &*a.neighbours, &*e.neighbours,
            "room[{i}].neighbours ({ctx})"
        );
        assert_eq!(&*a.connected, &*e.connected, "room[{i}].connected ({ctx})");
        assert_eq!(a.price, e.price, "room[{i}].price ({ctx})");
    }
}

fn run_legacy_until_success(
    builder: &mut RegularLevelBuilder,
    initial: &[Room],
    depth: u32,
    rng: &mut RandomStack,
    hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> (Vec<Room>, u32) {
    let mut rooms = Vec::with_capacity(initial.len());
    let mut attempts = 0_u32;
    loop {
        attempts = attempts.wrapping_add(1);
        rooms.clear();
        rooms.extend_from_slice(initial);
        for r in &mut rooms {
            r.neighbours.clear();
            r.connected.clear();
        }
        if builder.build_legacy_with_shop_size_hook(&mut rooms, depth, rng, hook) {
            return (rooms, attempts);
        }
    }
}

#[test]
fn flat_builder_1024_floor_differential_parity() {
    let mut scratch = BuilderGraphScratch::new();
    let mut flat_rooms = Vec::new();
    let (mut loop_cases, mut fig8_cases, mut retried_cases, mut shop_cases) = (0_u32, 0_u32, 0, 0);

    for case in 0_usize..1_024 {
        let depth = REAL_DEPTHS[case % REAL_DEPTHS.len()];
        let feeling = FEELINGS[(case / REAL_DEPTHS.len()) % FEELINGS.len()];
        let seed_u64 = ((case as u64) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) & 0x7FFF_FFFF_FFFF;
        let seed = i64::try_from(seed_u64).unwrap();
        let mut run = initialize_run(seed);
        let mut limited = LimitedDrops::default();
        let mut quests = QuestState::new();
        let mut rng = RandomStack::with_base_seed(seed);
        rng.push(seed_for_depth(seed, depth, 0));

        let mut flat_b = RegularLevelBuilder::for_regular_level(&mut rng);
        let mut legacy_b = flat_b.clone();
        let initial = init_regular_rooms(
            &mut run,
            &mut limited,
            &mut quests,
            depth,
            feeling,
            &mut rng,
        )
        .expect("init_regular_rooms")
        .rooms;
        if initial.iter().any(Room::is_shop) {
            shop_cases += 1;
        }
        match flat_b.kind() {
            BuilderKind::Loop => loop_cases += 1,
            BuilderKind::FigureEight => fig8_cases += 1,
        }

        let (mut flat_rng, mut legacy_rng) = (rng.clone(), rng.clone());
        let (mut f_calls, mut l_calls) = (0_u32, 0_u32);
        let shop_dim = 7 + i32::try_from(case % 4).unwrap();
        let (flat_att, stayed_flat) = flat_b.build_until_success_with_scratch(
            &initial,
            &mut scratch,
            &mut flat_rooms,
            depth,
            &mut flat_rng,
            &mut |r, _| {
                f_calls += 1;
                r.set_shop_minimum_dimension(shop_dim);
            },
        );
        let (mut leg_rooms, leg_att) = run_legacy_until_success(
            &mut legacy_b,
            &initial,
            depth,
            &mut legacy_rng,
            &mut |r, _| {
                l_calls += 1;
                r.set_shop_minimum_dimension(shop_dim);
            },
        );
        if flat_att > 1 {
            retried_cases += 1;
        }

        let ctx = format!("case={case} depth={depth} feeling={feeling:?}");
        assert_eq!(flat_att, leg_att, "attempts ({ctx})");
        assert_eq!(f_calls, l_calls, "shop calls ({ctx})");
        assert_eq!(
            flat_rng.current_generator().state(),
            legacy_rng.current_generator().state(),
            "rng ({ctx})"
        );
        assert_rooms_bit_exact(&flat_rooms, &leg_rooms, &ctx);

        if stayed_flat {
            let entrance = leg_rooms.iter().position(Room::is_entrance).unwrap();
            for room in &mut leg_rooms {
                for conn in &mut room.connected {
                    conn.door = Some(Door::new(Point::new(0, 0)));
                }
            }
            build_room_distance_map(&mut leg_rooms, entrance);
            let flat_dist = build_distance_map_flat(&mut scratch, entrance, true);
            for (i, room) in leg_rooms.iter().enumerate() {
                assert_eq!(flat_dist[i], room.distance, "dist[{i}] ({ctx})");
            }
        }

        if case < 128 {
            let mut single_flat = RegularLevelBuilder::for_regular_level(&mut rng.clone());
            let mut single_legacy = single_flat.clone();
            let (mut sf, mut sl) = (initial.clone(), initial.clone());
            let (mut sfr, mut slr) = (rng.clone(), rng.clone());
            let ok_f =
                single_flat.build_with_shop_size_hook(&mut sf, depth, &mut sfr, &mut |r, _| {
                    r.set_shop_minimum_dimension(shop_dim);
                });
            let ok_l = single_legacy.build_legacy_with_shop_size_hook(
                &mut sl,
                depth,
                &mut slr,
                &mut |r, _| r.set_shop_minimum_dimension(shop_dim),
            );
            assert_eq!(ok_f, ok_l, "single ok ({ctx})");
            assert_eq!(
                sfr.current_generator().state(),
                slr.current_generator().state(),
                "single rng ({ctx})"
            );
            if ok_f {
                assert_rooms_bit_exact(&sf, &sl, &format!("single {ctx}"));
            }
        }
    }

    assert!(loop_cases >= 300 && fig8_cases >= 300 && retried_cases > 0 && shop_cases > 0);
}
