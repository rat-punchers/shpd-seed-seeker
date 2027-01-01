//! Tier-1 bitboard trap painter using `TRAP_TABLES_PACKED`,
//! `TRAP_THRESH_24BIT`, and lazy `valid_open_space` construction.

use crate::flat_engine::col_mask;
use crate::flat_engine::dispatch::FlatPaintDispatch;
use crate::flat_tables::{REGION_CONFIGS, TRAP_TABLES_PACKED, TRAP_THRESH_24BIT, unpack_trap};
use crate::geometry::{Point, terrain};
use crate::level::{Feeling, Level, PlacedTrap};
use crate::rng::RandomStack;
use crate::room::{Room, RoomId, RoomKind, StandardRoomKind};

#[path = "flat_trap_pool.rs"]
mod pool;
pub(crate) use pool::TrapScratch;

fn build_open_pool(lv: &Level, scratch: &mut TrapScratch, prior: &[(u8, u8)]) {
    let h = lv.bits.height;
    let mut pass = lv.bits.passable;
    // Previously picked traps occupied passable EMPTY cells at pool creation.
    for &(x, y) in prior {
        pass[usize::from(y)] |= 1_u64 << x;
    }
    let mut open = [0_u64; 64];
    for (slot, win) in open[1..h - 1].iter_mut().zip(pass[..h].windows(3)) {
        let p = win[1];
        *slot = ((p << 1) | (p >> 1)) & (win[0] | win[2]);
    }
    let cols = pool::columns(&open, lv.bits.width, h);
    let vo = &mut scratch.valid_open_space;
    vo.filter(&scratch.valid_cells, &cols);
    // Already selected cells were removed from valid_cells. Replay only
    // neighbour removals. Removing first occurrences commutes across cells.
    for &(x, y) in prior {
        vo.remove_neighbours(usize::from(x), usize::from(y));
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
    dispatch: &D,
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
    let w = lv.bits.width;
    let cols = pool::columns(&lv.bits.empty, w, lv.bits.height);
    let vc = &mut scratch.valid_cells;
    vc.clear();
    for &room in order {
        let bounds = rooms[room].bounds;
        if bounds.left > bounds.right || bounds.top > bounds.bottom {
            continue;
        }
        let pd = matches!(
            rooms[room].kind,
            RoomKind::Standard(StandardRoomKind::Burned)
        );
        if !pd && !dispatch.can_place_trap(lv, rooms, room, Point::new(bounds.left, bounds.top)) {
            continue;
        }
        let (x0, x1) = (bounds.left as usize, bounds.right as usize);
        let (y0, y1) = (bounds.top as usize, bounds.bottom as usize);
        let mask = col_mask(y0, y1);
        let columns = cols[x0..=x1].iter().map(|&bits| bits & mask);
        if pd {
            vc.append(
                x0,
                columns.enumerate().map(|(dx, mut candidates)| {
                    let mut allowed = 0;
                    while candidates != 0 {
                        let y = candidates.trailing_zeros();
                        candidates &= candidates - 1;
                        if dispatch.can_place_trap(
                            lv,
                            rooms,
                            room,
                            Point::new((x0 + dx) as i32, y as i32),
                        ) {
                            allowed |= 1_u64 << y;
                        }
                    }
                    allowed
                }),
            );
        } else {
            vc.append(x0, columns);
        }
    }
    count = count.min((vc.len / 5) as i32);
    let total = if lv.feeling == Feeling::Traps {
        count.wrapping_mul(5)
    } else {
        count
    };
    if total <= 0 {
        return;
    }
    // The regular trap count tops out at seven on depth 24, multiplied by
    // five on Traps floors. Never replay more than this many prior picks.
    let (mut open_built, mut prior) = (false, [(0, 0); 35]);
    let (rev_ch, mut rev_inc) = (rng.trinket.reveal_chance(), 0.0_f32);
    for idx in 0..total {
        let roll = rng.current_generator().next_bits(24);
        let class = thresh
            .iter()
            .fold(0_usize, |acc, &t| acc + usize::from(roll >= t))
            .min(thresh.len() - 1);
        let spec = unpack_trap(table[class]);
        if !open_built && spec.avoids_closed_spaces {
            build_open_pool(lv, scratch, &prior[..idx as usize]);
            open_built = true;
        }
        let (vc, vo) = (&mut scratch.valid_cells, &mut scratch.valid_open_space);
        let pool = if spec.avoids_closed_spaces && vo.len != 0 {
            &*vo
        } else {
            &*vc
        };
        let (x, y) = pool.select(rng.int_bound(pool.len as i32) as u32);
        vc.remove_first(x, y);
        if open_built {
            vo.remove_first(x, y);
            vo.remove_neighbours(x, y);
        } else {
            prior[idx as usize] = (x as u8, y as u8);
        }
        let cell = y * w + x;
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
        let tile = if visible {
            terrain::TRAP
        } else {
            terrain::SECRET_TRAP
        };
        lv.map.cells[cell] = tile;
        lv.bits.paint_terrain(y, 1_u64 << x, tile);
    }
}
