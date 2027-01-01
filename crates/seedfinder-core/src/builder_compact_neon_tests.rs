use super::*;
use crate::builder_simd::{FILTER_OUT_SLACK, filter_and_distance_keys_scalar};
use crate::builder_sort::sort_collision_keys;
use crate::rng::RandomStack;

#[test]
fn neon_compact_filter_matches_scalar_all_dirs_lengths_and_contacts() {
    const DIRS: [Direction; 4] = [
        Direction::Left,
        Direction::Top,
        Direction::Right,
        Direction::Bottom,
    ];
    let (mut rng, mut soa) = (
        RandomStack::with_base_seed(0xC04F_AC71),
        CollisionSoa::new(),
    );
    let (mut saw_in, mut saw_half, mut saw_sliv, mut saw_full) = (false, 0_u8, 0_u8, 0_u8);
    let [mut ref_full, mut ref_half, mut got_buf] =
        std::array::from_fn(|_| vec![0_u64; CAP + FILTER_OUT_SLACK]);
    for case in 0..256_usize {
        let (len, rad) = (
            case % (CAP + 1),
            [1, 16, 32, 127, rng.int_range(4, 40)][case % 5],
        );
        let mc = 127 - rad;
        let mut pick = || if mc == 0 { 0 } else { rng.int_range(-mc, mc) };
        let start = Point::new(pick(), pick());
        let space = Rect::new(start.x - rad, start.y - rad, start.x + rad, start.y + rad);
        let touch: [(i32, i32, i32, i32); 7] = [
            (0, -3, 5, 4),
            (-5, -3, 0, 4),
            (-4, 0, 4, 5),
            (-4, -5, 4, 0),
            (0, 0, 5, 5),
            (-4, -2, 0, 2),
            (-2, -4, 2, 0),
        ];
        let rects: Vec<Rect> = (0..len)
            .map(|i| match (i, case % 8) {
                (0, idx @ 0..=6) => {
                    let (dl, dt, dr, db) = touch[idx];
                    Rect::new(start.x + dl, start.y + dt, start.x + dr, start.y + db)
                }
                (1, 5) => Rect::new(start.x, start.y - 2, start.x + 4, start.y + 2),
                (1, 6) => Rect::new(start.x - 2, start.y, start.x + 2, start.y + 4),
                _ => {
                    let (rx, ry) = (rng.int_range(-200, 200), rng.int_range(-200, 200));
                    Rect::new(rx, ry, rx + rng.int_range(1, 80), ry + rng.int_range(1, 80))
                }
            })
            .collect();
        soa.fill_from_iter(rects.into_iter());
        let exp_full = filter_and_distance_keys_scalar(&soa, start, space, &mut ref_full);
        saw_in |= exp_full.is_none();
        for (di, &dir) in DIRS.iter().enumerate() {
            let got = filter(&soa, start, rad, space, dir, &mut got_buf);
            assert_eq!(got.is_some(), exp_full.is_some(), "case={case} dir={dir:?}");
            if let Some((kept, eff)) = got {
                if eff == space {
                    saw_full |= 1 << di;
                    let ek = exp_full.unwrap();
                    assert_eq!((kept, &got_buf[..kept]), (ek, &ref_full[..ek]));
                } else if eff.is_empty() {
                    saw_sliv |= 1 << di;
                    assert_eq!(kept, 0);
                } else {
                    saw_half |= 1 << di;
                    assert_eq!(eff, half_space_for_dir(space, start, dir as u8));
                    let ek =
                        filter_and_distance_keys_scalar(&soa, start, eff, &mut ref_half).unwrap();
                    sort_collision_keys(&mut got_buf[..kept]);
                    sort_collision_keys(&mut ref_half[..ek]);
                    assert_eq!((kept, &got_buf[..kept]), (ek, &ref_half[..ek]));
                }
            }
        }
    }
    assert!(saw_in && saw_half == 0xF && saw_sliv == 0xF && saw_full == 0xF);
}
