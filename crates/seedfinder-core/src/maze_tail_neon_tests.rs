use super::{MazeGrid, skip_saturated};
use crate::maze::walled_border_cols;
use crate::rng::{FastBound, JavaRandom, LCG_MASK};

fn check(g: MazeGrid<'_>, rem: i32, act: bool, init: JavaRandom) {
    let (mut ng, mut rg) = (init.clone(), init);
    let got = skip_saturated(g, rem, act, &mut ng);
    let (mut left, mut exp) = (rem, None);
    while left > 0 {
        let (x, y) = loop {
            let (x, y) = (rg.next_i32_fast_bound(g.2), rg.next_i32_fast_bound(g.3));
            if (g.0[x as usize] >> y) & 1 != 0 {
                break (x, y);
            }
        };
        if act && (g.1[x as usize] >> y) & 1 != 0 {
            exp = Some((x, y, left));
            break;
        }
        rg.skip_maze_direction_draws();
        left -= 1;
    }
    assert_eq!(
        (got, ng),
        (exp, rg),
        "{}x{} act={act} rem={rem}",
        g.2.bound,
        g.3.bound
    );
}

#[test]
fn neon_maze_tail_matches_scalar_up_to_32x32_active_and_saturated() {
    const WS: [i32; 12] = [5, 8, 8, 16, 16, 17, 21, 22, 21, 25, 32, 32];
    const HS: [i32; 12] = [5, 8, 16, 16, 32, 19, 24, 24, 25, 29, 31, 32];
    let mut seed_rng = JavaRandom::new(0x4A2E_7A11);
    let mut cases = 0_usize;
    for (&w, &h) in WS.iter().zip(HS.iter()) {
        let mut cols = walled_border_cols(w, h);
        for c in &mut cols {
            *c |= seed_rng.next_i64().cast_unsigned() & ((1_u64 << h) - 1);
        }
        let mut valid = vec![0_u64; w as usize];
        valid[(w - 1) as usize] = 1_u64 << (h / 2);
        let (xb, yb) = (FastBound::new(w), FastBound::new(h));
        let g = (cols.as_slice(), valid.as_slice(), &xb, &yb);
        for act in [false, true] {
            for rem in [1, 7, 25, 300] {
                check(g, rem, act, JavaRandom::new(seed_rng.next_i64()));
                cases += 1;
            }
            for back in [3_usize, 129, 250] {
                let mut rej = (0x7FFF_FFFF_u64 << 17) | 0x1234;
                for _ in 0..back {
                    rej = rej.wrapping_sub(11).wrapping_mul(0xDFE0_5BCB_1365) & LCG_MASK;
                }
                check(g, 200, act, JavaRandom::from_raw_state(rej));
                cases += 1;
            }
        }
    }
    assert!(cases <= 1_024);
}
