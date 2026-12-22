//! Tier-1 Halls decorator and exact 4-wide LCG jump-ahead bound skipper.

use crate::flat_engine::deco::merge_disconnected;
use crate::flat_engine::painter_doors::can_ever_merge_pair;
use crate::geometry::terrain;
use crate::level::Level;
use crate::rng::{FastBound, JUMP_32, JavaRandom, LCG_MASK, RandomStack};
use crate::room::{Room, RoomId, RoomKind, StandardRoomKind};

pub(crate) const MAX_VALID_80: u64 = 2_147_483_600;
pub(crate) const MAX_VALID_6: u64 = 2_147_483_646;

/// Advances `g` across `n` ignored `nextInt(bound)` draws for a non-power-of-two
/// bound whose acceptance ceiling is `max_valid = ((1 << 31) / bound) * bound`.
#[inline]
pub(crate) fn skip_bound_n(g: &mut JavaRandom, mut n: usize, max_valid: u64) {
    let mut s = g.state();
    let ((m1, a1), (m2, a2), (m3, a3), (m4, a4)) = (JUMP_32[0], JUMP_32[1], JUMP_32[2], JUMP_32[3]);
    while n >= 4 {
        let s1 = s.wrapping_mul(m1).wrapping_add(a1) & LCG_MASK;
        let s2 = s.wrapping_mul(m2).wrapping_add(a2) & LCG_MASK;
        let s3 = s.wrapping_mul(m3).wrapping_add(a3) & LCG_MASK;
        let s4 = s.wrapping_mul(m4).wrapping_add(a4) & LCG_MASK;
        let hi = (s1 >> 17).max(s2 >> 17).max(s3 >> 17).max(s4 >> 17);
        if hi < max_valid {
            s = s4;
            n -= 4;
        } else {
            break;
        }
    }
    g.set_state(s);
    for _ in 0..n {
        while u64::from(g.next_bits(31)) >= max_valid {}
    }
}

#[allow(clippy::cast_possible_truncation)]
fn scan_halls_deco<const HAS_BM: bool>(lv: &mut Level, rng: &mut RandomStack) {
    const { assert!(terrain::PASSABLE == 1) };
    let (w, h) = (lv.bits.width, lv.bits.height);
    let (b80, b20) = (FastBound::new(80), FastBound::new(20));
    let (mut prev_wd, mut left_wd) = (0_u64, false);
    let g = rng.current_generator();
    for y in 1..h - 1 {
        let emp = lv.bits.empty[y];
        let base = y * w;
        let x0 = usize::from(y == 1);
        let x1 = if y == h - 2 { w - 1 } else { w };
        let (mut cur_wd, mut x) = (0_u64, x0);
        while x < x1 {
            if ((emp >> x) & 1) != 0 {
                if HAS_BM {
                    let cell = base + x;
                    let cells = &lv.map.cells;
                    let cnt = i32::from(
                        (terrain::flags(cells[cell - w - 1]) & 1)
                            + (terrain::flags(cells[cell - w]) & 1)
                            + (terrain::flags(cells[cell - w + 1]) & 1)
                            + (terrain::flags(cells[cell - 1]) & 1)
                            + (terrain::flags(cells[cell + 1]) & 1)
                            + (terrain::flags(cells[cell + w - 1]) & 1)
                            + (terrain::flags(cells[cell + w]) & 1)
                            + (terrain::flags(cells[cell + w + 1]) & 1),
                    );
                    if g.next_i32_fast_bound(&b80) < cnt {
                        lv.bits.empty[y] &= !(1_u64 << x);
                    }
                    left_wd = false;
                    x += 1;
                } else {
                    let run = (!(emp >> x)).trailing_zeros().min((x1 - x) as u32) as usize;
                    skip_bound_n(g, run, MAX_VALID_80);
                    left_wd = false;
                    x += run;
                }
                continue;
            }
            let tile = lv.map.cells[base + x];
            if tile == terrain::WALL {
                if !left_wd && ((prev_wd >> x) & 1) == 0 {
                    if g.next_i32_fast_bound(&b20) == 0 {
                        cur_wd |= 1_u64 << x;
                        left_wd = true;
                    }
                } else {
                    left_wd = false;
                }
            } else if tile == terrain::REGION_DECO {
                let _ = g.next_bits(1);
                left_wd = false;
            } else {
                let is_wd = tile == terrain::WALL_DECO;
                cur_wd |= u64::from(is_wd) << x;
                left_wd = is_wd;
            }
            x += 1;
        }
        prev_wd = cur_wd;
    }
}

pub(crate) fn decorate_halls_flat(
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    rng: &mut RandomStack,
) {
    let is_bm = |k| {
        matches!(
            k,
            RoomKind::Standard(StandardRoomKind::Burned | StandardRoomKind::Minefield)
        )
    };
    let (mut has_disc, mut has_bm) = (false, false);
    for &room in order {
        let rk = rooms[room].kind;
        if matches!(rk, RoomKind::Quest(_)) {
            continue;
        }
        let rbm = is_bm(rk);
        for &nb in &rooms[room].neighbours {
            if rooms[room].connection_to(nb).is_none() {
                let nk = rooms[nb].kind;
                if !matches!(nk, RoomKind::Quest(_)) && can_ever_merge_pair(rk, nk, terrain::CHASM)
                {
                    has_disc = true;
                    has_bm |= rbm || is_bm(nk);
                }
            }
        }
    }
    if !has_disc {
        return;
    }
    if has_bm {
        scan_halls_deco::<true>(lv, rng);
    } else {
        scan_halls_deco::<false>(lv, rng);
    }
    merge_disconnected(lv, rooms, order, true, rng);
}
