use super::*;

fn scalar_ref(rows: &mut [u64], w: i32, h: i32, mut diff: i32, rng: &mut JavaRandom) {
    let (len, growing) = (w * h, diff < 0);
    let (xb, yb) = (FastBound::new(w - 2), FastBound::new(h - 2));
    while diff != 0 {
        let mut tries = 0;
        let (x, y) = loop {
            let x = rng.next_i32_fast_bound(&xb) + 1;
            let y = rng.next_i32_fast_bound(&yb) + 1;
            tries += 1;
            if (((rows[y as usize] >> x) & 1) != 0) == growing || tries * 10 >= len {
                break (x as usize, y as usize);
            }
        };
        for row in &mut rows[(y - 1)..=(y + 1)] {
            for nx in (x - 1)..=(x + 1) {
                if diff != 0 && (((*row >> nx) & 1) != 0) != growing {
                    *row ^= 1_u64 << nx;
                    diff += if growing { 1 } else { -1 };
                }
            }
        }
    }
}

#[test]
fn neon_correct_fill_matches_scalar_across_dims_dirs_and_rejections() {
    const DIMS: [(i32, i32); 11] = [
        (3, 3),
        (4, 4),
        (5, 5),
        (6, 6),
        (10, 10),
        (10, 13),
        (18, 18),
        (19, 34),
        (34, 28),
        (64, 64),
        (18, 126),
    ];
    let mut rng = JavaRandom::new(0x4E04_F111);
    let mut tall = vec![0; 127];
    assert!(!try_correct_fill_neon(&mut tall, 10, 127, -20, &mut rng));
    assert!(!try_correct_fill_neon(
        &mut tall[..10],
        10,
        10,
        -15,
        &mut rng
    ));
    let mut cases = 0_usize;
    let check = |init: Vec<u64>, w: i32, h: i32, d: i32, g: JavaRandom| {
        let (mut nr, mut rr, mut ng, mut rg) = (init.clone(), init, g.clone(), g);
        assert!(try_correct_fill_neon(&mut nr, w, h, d, &mut ng));
        scalar_ref(&mut rr, w, h, d, &mut rg);
        assert_eq!((nr, ng), (rr, rg), "patch_fill {w}x{h} diff={d}");
    };
    for &(w, h) in &DIMS {
        let mask = if w == 64 { u64::MAX } else { (1_u64 << w) - 1 };
        let total = w * h;
        for raw in [-300, -140, -64, -36, -16, 16, 36, 64, 140, 300] {
            let init: Vec<u64> = (0..h as usize)
                .map(|_| match cases % 4 {
                    0 => 0,
                    1 => mask,
                    _ => rng.next_i64().cast_unsigned() & mask,
                })
                .collect();
            let filled: i32 = init.iter().map(|r| r.count_ones() as i32).sum();
            let diff = if raw < 0 {
                raw.max(filled - total)
            } else {
                raw.min(filled)
            };
            if diff.unsigned_abs() >= 16 {
                check(init, w, h, diff, JavaRandom::new(rng.next_i64()));
                cases += 1;
            }
        }
        for back in [1_usize, 2, 7, 16, 31, 63, 64] {
            let mut prev = (((1_u64 << 31) - 1) << 17) | 0x3333;
            for _ in 0..back {
                prev = prev.wrapping_sub(0xB).wrapping_mul(0xDFE0_5BCB_1365) & LCG_MASK;
            }
            if total >= 16 {
                check(
                    vec![0; h as usize],
                    w,
                    h,
                    -total.min(48),
                    JavaRandom::from_raw_state(prev),
                );
                cases += 1;
            }
        }
    }
    assert!(cases > 100 && cases <= 1_024);
}
