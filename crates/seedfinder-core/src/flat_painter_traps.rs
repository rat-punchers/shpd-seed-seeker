//! Phase 4C Tier-1 bitboard trap painter using `TRAP_TABLES_PACKED`,
//! `TRAP_THRESH_24BIT`, and lazy `valid_open_space` construction.

use crate::flat_engine::dispatch::FlatPaintDispatch;
use crate::flat_tables::{REGION_CONFIGS, TRAP_TABLES_PACKED, TRAP_THRESH_24BIT, unpack_trap};
use crate::geometry::{GridMap, Point, Rect, terrain};
use crate::level::{Feeling, Level, PlacedTrap};
use crate::rng::RandomStack;
use crate::room::{Room, RoomId, RoomKind, StandardRoomKind};
use crate::trap_pool::{TrapPool, TrapScratch};

#[inline]
const fn transpose_8x8(mut x: u64) -> u64 {
    let mut t = (x ^ (x >> 7)) & 0x00AA_00AA_00AA_00AA;
    x ^= t ^ (t << 7);
    t = (x ^ (x >> 14)) & 0x0000_CCCC_0000_CCCC;
    x ^= t ^ (t << 14);
    t = (x ^ (x >> 28)) & 0x0000_0000_F0F0_F0F0;
    x ^ t ^ (t << 28)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
fn build_open_pool(lv: &Level, vc: &TrapPool, vo: &mut TrapPool, prior: &[u16], circle: [i32; 4]) {
    const { assert!(terrain::PASSABLE == 1) };
    let (w, h, cells) = (lv.bits.width, lv.bits.height, &lv.map.cells);
    let mut pass = [0_u64; 64];
    for (row_out, row_tiles) in pass[..h].iter_mut().zip(cells.chunks_exact(w)) {
        let mut bits = 0_u64;
        for (x, &tile) in row_tiles.iter().enumerate() {
            bits |= u64::from(terrain::flags(tile) & terrain::PASSABLE) << x;
        }
        *row_out = bits;
    }
    for &pc in prior {
        let (px, py) = lv.bits.cell_xy(usize::from(pc));
        pass[py] |= 1_u64 << px;
    }
    let mut open = [0_u64; 64];
    for (slot, win) in open[1..h - 1].iter_mut().zip(pass[..h].windows(3)) {
        let p = win[1];
        *slot = ((p << 1) | (p >> 1)) & (win[0] | win[2]);
    }
    vo.begin(cells.len());
    for &cu in vc.items() {
        let (x, y) = lv.bits.cell_xy(cu as usize);
        if ((open[y] >> x) & 1) != 0 {
            vo.push(cu);
        }
    }
    vo.finalize();
    for &pc in prior {
        let p = usize::from(pc);
        vo.remove_first(p);
        for d in circle {
            vo.remove_first((p as i32 + d) as usize);
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]
pub(crate) fn paint_traps_flat<D: FlatPaintDispatch>(
    region: usize,
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    mut count: i32,
    d: &D,
    scratch: &mut TrapScratch,
    rng: &mut RandomStack,
) {
    let cfg = &REGION_CONFIGS[region];
    let (off, len) = if lv.depth == 1 {
        (
            usize::from(cfg.trap_offset_d1),
            usize::from(cfg.trap_len_d1),
        )
    } else {
        (usize::from(cfg.trap_offset), usize::from(cfg.trap_len))
    };
    let table = &TRAP_TABLES_PACKED[off..off + len];
    let thresh = &TRAP_THRESH_24BIT[off..off + len];
    let (w, map_len) = (lv.bits.width, lv.map.cells.len());
    let (vc, vo) = (&mut scratch.valid_cells, &mut scratch.valid_open_space);
    vc.begin(map_len);
    for &room in order {
        let bounds = rooms[room].bounds;
        if bounds.left > bounds.right || bounds.top > bounds.bottom {
            continue;
        }
        let pd = matches!(
            rooms[room].kind,
            RoomKind::Standard(StandardRoomKind::Burned)
        );
        if !pd && !d.can_place_trap(lv, rooms, room, Point::new(bounds.left, bounds.top)) {
            continue;
        }
        let (x0, x1) = (bounds.left as usize, bounds.right as usize);
        let (y0, y1) = (bounds.top as usize, bounds.bottom as usize);
        let mut xb = x0;
        while xb <= x1 {
            let cols_n = (x1 - xb + 1).min(8);
            let stripe_mask = (1_u64 << cols_n) - 1;
            let mut col_bits = [0_u64; 8];
            let mut yb = y0;
            while yb <= y1 {
                let rows_n = (y1 - yb + 1).min(8);
                let mut blk = 0_u64;
                for (r, &row) in lv.bits.empty[yb..yb + rows_n].iter().enumerate() {
                    blk |= ((row >> xb) & stripe_mask) << (r * 8);
                }
                if blk != 0 {
                    let tr = transpose_8x8(blk);
                    let y_off = yb - y0;
                    for (c, slot) in col_bits.iter_mut().enumerate().take(cols_n) {
                        *slot |= ((tr >> (c * 8)) & 0xFF) << y_off;
                    }
                }
                yb += 8;
            }
            for (col, &bits) in col_bits.iter().enumerate().take(cols_n) {
                let (x, mut mask) = (xb + col, bits);
                if pd {
                    while mask != 0 {
                        let y = y0 + mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        if d.can_place_trap(lv, rooms, room, Point::new(x as i32, y as i32)) {
                            vc.push((y * w + x) as u32);
                        }
                    }
                } else {
                    while mask != 0 {
                        let y = y0 + mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        vc.push((y * w + x) as u32);
                    }
                }
            }
            xb += 8;
        }
    }
    count = count.min(i32::try_from(vc.items().len() / 5).unwrap_or(i32::MAX));
    let total = if lv.feeling == Feeling::Traps {
        count.wrapping_mul(5)
    } else {
        count
    };
    if total <= 0 {
        vc.cleanup();
        return;
    }
    vc.finalize();
    let circle = [-lv.width(), 1, lv.width(), -1];
    let needs_open = table.iter().any(|&p| (p & (1 << 8)) != 0);
    let (mut open_built, mut prior, mut plen) = (false, [0_u16; 128], 0_usize);
    let (rev_ch, mut rev_inc) = (rng.trinket.reveal_chance(), 0.0_f32);
    for idx in 0..total {
        let u = rng.current_generator().next_bits(24);
        let class = thresh
            .iter()
            .fold(0_usize, |acc, &t| acc + usize::from(u >= t))
            .min(thresh.len() - 1);
        let spec = unpack_trap(table[class]);
        if !open_built && needs_open && (spec.avoids_closed_spaces || plen == prior.len()) {
            open_built = true;
            build_open_pool(lv, vc, vo, &prior[..plen], circle);
        }
        let cell = if spec.avoids_closed_spaces && !vo.is_empty() {
            let c = vo.select(rng.int_bound(vo.len() as i32) as usize) as usize;
            vo.remove_first(c);
            vc.remove_first(c);
            c
        } else {
            let c = vc.select(rng.int_bound(vc.len() as i32) as usize) as usize;
            vc.remove_first(c);
            if open_built {
                vo.remove_first(c);
            }
            c
        };
        if open_built {
            for d in circle {
                vo.remove_first((cell as i32 + d) as usize);
            }
        } else if needs_open {
            prior[plen] = cell as u16;
            plen += 1;
        }
        rev_inc += rev_ch;
        let visible = if idx >= count || rev_inc >= 1.0 {
            rev_inc -= 1.0;
            true
        } else {
            !spec.can_be_hidden
        };
        lv.set_trap(PlacedTrap {
            spec,
            cell,
            visible,
            active: true,
        });
        lv.map.cells[cell] = if visible {
            terrain::TRAP
        } else {
            terrain::SECRET_TRAP
        };
        let (tx, ty) = lv.bits.cell_xy(cell);
        lv.bits.empty[ty] &= !(1_u64 << tx);
    }
    vc.cleanup();
    if open_built {
        vo.cleanup();
    }
}

pub(crate) fn build_empty_rows(map: &GridMap, empty: &mut [u64; 64]) {
    let (w, h) = (
        usize::try_from(map.width).unwrap(),
        usize::try_from(map.height).unwrap(),
    );
    for (y, slot) in empty.iter_mut().enumerate().take(h) {
        let mut bits = 0_u64;
        for (x, &tile) in map.cells[y * w..y * w + w].iter().enumerate() {
            bits |= u64::from(tile == terrain::EMPTY) << x;
        }
        *slot = bits;
    }
    empty[h..].fill(0);
}

#[inline]
pub(crate) fn clear_empty_rect(empty: &mut [u64; 64], rect: Rect) {
    if rect.left >= rect.right || rect.top >= rect.bottom {
        return;
    }
    let (x0, span) = (
        usize::try_from(rect.left).unwrap(),
        usize::try_from(rect.right - rect.left).unwrap(),
    );
    let mask = if span >= 64 {
        u64::MAX
    } else {
        ((1_u64 << span) - 1) << x0
    };
    let (y0, y1) = (
        usize::try_from(rect.top).unwrap(),
        usize::try_from(rect.bottom).unwrap(),
    );
    for row in &mut empty[y0..y1] {
        *row &= !mask;
    }
}
