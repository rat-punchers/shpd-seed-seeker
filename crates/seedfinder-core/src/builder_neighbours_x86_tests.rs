use super::*;
use crate::rng::JavaRandom;

#[target_feature(enable = "avx512f")]
pub(crate) unsafe fn find_neighbours_avx512(rooms: &mut [Room], order: &[RoomId]) {
    let _ = unsafe {
        scan_neighbours_avx512(&pack_rooms(rooms, order), order.len(), |i, j| {
            add_neighbour(rooms, order[i], order[j]);
            Ok::<(), ()>(())
        })
    };
}

#[target_feature(enable = "avx2")]
pub(crate) unsafe fn find_neighbours_avx2(rooms: &mut [Room], order: &[RoomId]) {
    let _ = unsafe {
        scan_neighbours_avx2(&pack_rooms(rooms, order), order.len(), |i, j| {
            add_neighbour(rooms, order[i], order[j]);
            Ok::<(), ()>(())
        })
    };
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn scalar_random_angle(to_center: f32, state: u64) -> (f32, u64) {
    const SCALE: f32 = 360.0_f32 / 16_777_216.0_f32;
    let states = [0, 1, 2, 3, 4]
        .map(|i| state.wrapping_mul(JUMP_32[i].0).wrapping_add(JUMP_32[i].1) & LCG_MASK);
    let [first, second, third, fourth, fifth] = states.map(|s| {
        let angle = ((s >> 24) as u32 as f32) * SCALE;
        (angle, (to_center - angle).abs())
    });
    let closer = |l: (f32, f32), r: (f32, f32)| if r.1 < l.1 { r } else { l };
    (
        closer(closer(closer(first, second), closer(third, fourth)), fifth).0,
        states[4],
    )
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn sse2_random_angle_matches_scalar_across_seeds_and_edge_cases() {
    const SCALE: f32 = 360.0_f32 / 16_777_216.0_f32;
    let mut rng = JavaRandom::new(0xA961_E51D);
    // 1,000 random cases + explicit tie, NaN, Inf, and extreme cases (<= 1,024).
    for i in 0..1000 {
        let state = (rng.next_i64() as u64) & LCG_MASK;
        let to_center = match i % 20 {
            0 => 0.0,
            1 => -0.0,
            2 => 360.0,
            3 => 180.0,
            4 => f32::NAN,
            5 => f32::INFINITY,
            6 => f32::NEG_INFINITY,
            7 => f32::MAX,
            8 => -f32::MAX,
            _ => rng.next_f32() * 360.0,
        };
        let expected = scalar_random_angle(to_center, state);
        let got_sse2 = random_angle_sse2(to_center, state);
        assert_eq!(got_sse2.0.to_bits(), expected.0.to_bits(), "sse2 case {i}");
        assert_eq!(got_sse2.1, expected.1, "sse2 state {i}");
        if let Some(got_dispatch) = random_angle_from_target_x86(to_center, state) {
            assert_eq!(got_dispatch.0.to_bits(), expected.0.to_bits());
            assert_eq!(got_dispatch.1, expected.1);
        }
    }
    // Exact midpoint ties between every ordered pair of lanes (i < j): earlier lane wins.
    let state = 0x1234_5678_9ABC_u64 & LCG_MASK;
    let angles = [0, 1, 2, 3, 4].map(|i| {
        let s = state.wrapping_mul(JUMP_32[i].0).wrapping_add(JUMP_32[i].1) & LCG_MASK;
        ((s >> 24) as u32 as f32) * SCALE
    });
    for i in 0..5 {
        for j in (i + 1)..5 {
            let mid = f32::midpoint(angles[i], angles[j]);
            let expected = scalar_random_angle(mid, state);
            let got = random_angle_sse2(mid, state);
            assert_eq!(got.0.to_bits(), expected.0.to_bits(), "tie ({i},{j})");
            assert_eq!(got.1, expected.1);
        }
    }
}
