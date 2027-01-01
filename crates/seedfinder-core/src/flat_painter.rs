//! Fused Tier-1 `RegularPainter` operating directly on `GridMap<u8>` +
//! `FloorBitboards` with zero `dyn` dispatch and zero `LevelFlags` allocation.

use crate::flat_engine::col_mask;
use crate::flat_engine::deco::decorate_region_flat;
use crate::flat_engine::dispatch::FlatPaintDispatch;
use crate::flat_engine::painter_doors::{MAX_DOOR_ROOMS, paint_doors_flat, place_doors_flat};
use crate::flat_engine::painter_traps::{TrapScratch, paint_traps_flat};
use crate::flat_gpu_luts::HIGH_GRASS_THRESH_24BIT;
use crate::flat_tables::{
    REGION_CONFIGS, ROOM_FLAG_AQUARIUM, ROOM_FLAG_POINT_DEP_GRASS, ROOM_FLAGS,
    flat_room_kind_and_role,
};
use crate::geometry::{Point, terrain};
use crate::level::{Feeling, Level};
use crate::painter::{PaintError, generate_patch_bits_into};
use crate::rng::RandomStack;
use crate::room::{Room, RoomId, RoomKind};

pub use crate::flat_engine::FlatPaintError;

/// Room interiors determine direct prizes before the child terrain stream.
/// The caller retains the exact paint order for shared doors and decoration.
pub(crate) fn paint_interiors<D: FlatPaintDispatch>(
    lv: &mut Level,
    rooms: &mut [Room],
    dispatch: &mut D,
    rng: &mut RandomStack,
    order_buf: &mut [usize; MAX_DOOR_ROOMS],
) -> Result<(), FlatPaintError> {
    let n = rooms.len();
    lv.room_order.clear();
    lv.room_order.extend(0..n);
    rng.shuffle_list(&mut lv.room_order);
    order_buf[..n].copy_from_slice(&lv.room_order);
    let order = &order_buf[..n];

    for &room in order {
        if rooms[room].connected.is_empty() && matches!(rooms[room].kind, RoomKind::Special(_)) {
            return Err(PaintError::SpecialRoomWithoutConnections { room }.into());
        }
        place_doors_flat(rooms, room, rng)?;
        dispatch.paint_room(lv, rooms, room, rng);
        #[cfg(debug_assertions)]
        for entry in &rooms[room].connected {
            let rev = rooms[entry.room].connection_to(room).and_then(|c| c.door);
            debug_assert_eq!(entry.door, rev, "asymmetric room door after paint_room");
        }
    }
    Ok(())
}

/// Paints normalized rooms directly onto a sized `flat_mode` [`Level`], building
/// `level.bits` terrain flags in one pass with zero `LevelFlags` allocation.
pub(crate) fn paint_regular_floor_flat<D: FlatPaintDispatch>(
    region: usize,
    lv: &mut Level,
    rooms: &mut [Room],
    trap_count: i32,
    dispatch: &mut D,
    trap_scratch: &mut TrapScratch,
    rng: &mut RandomStack,
) -> Result<(), FlatPaintError> {
    let mut order_buf = [0_usize; MAX_DOOR_ROOMS];
    paint_interiors(lv, rooms, dispatch, rng, &mut order_buf)?;
    let order = &order_buf[..rooms.len()];
    paint_doors_flat(lv, rooms, order, dispatch, rng);

    let child_seed = rng.long();
    rng.push(child_seed);
    let cfg = &REGION_CONFIGS[region];
    lv.bits.begin_terrain(&lv.map);
    let wf = if lv.feeling == Feeling::Water {
        cfg.water_feeling_fill
    } else {
        cfg.water_fill
    };
    if wf > 0.0 {
        let sm = i32::try_from(cfg.water_smoothness).expect("smoothness fits i32");
        paint_water_flat(lv, rooms, order, wf, sm, dispatch, rng);
    }
    let gf = if lv.feeling == Feeling::Grass {
        cfg.grass_feeling_fill
    } else {
        cfg.grass_fill
    };
    if gf > 0.0 {
        let sm = i32::try_from(cfg.grass_smoothness).expect("smoothness fits i32");
        paint_grass_flat(lv, rooms, order, gf, sm, dispatch, rng);
    }
    if trap_count > 0 {
        paint_traps_flat(
            region,
            lv,
            rooms,
            order,
            trap_count,
            dispatch,
            trap_scratch,
            rng,
        );
    }
    decorate_region_flat(region, lv, rooms, order, rng);
    rng.pop();

    lv.bits.finish_terrain();
    #[cfg(test)]
    {
        let mut rescanned = lv.bits.clone();
        rescanned.build_terrain_flags(&lv.map);
        assert_eq!(
            lv.bits, rescanned,
            "terrain update drift at depth {}",
            lv.depth
        );
    }
    Ok(())
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_arguments
)]
fn paint_water_flat<D: FlatPaintDispatch>(
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    fill: f32,
    smooth: i32,
    d: &D,
    rng: &mut RandomStack,
) {
    let (w, h) = (lv.bits.width, lv.bits.height);
    let mut rows = [0_u64; 64];
    generate_patch_bits_into(
        &mut rows[..h],
        lv.width(),
        lv.height(),
        fill,
        smooth,
        true,
        rng,
    );
    for &room in order {
        let b = rooms[room].bounds;
        if b.left > b.right || b.top > b.bottom {
            continue;
        }
        let flags = ROOM_FLAGS[flat_room_kind_and_role(rooms[room].kind).0 as usize];
        let pd = (flags & ROOM_FLAG_POINT_DEP_GRASS) != 0;
        if !pd && !d.can_place_water(lv, rooms, room, Point::new(b.left, b.top)) {
            continue;
        }
        let (x0, x1) = (b.left as usize, b.right as usize);
        let (y0, y1) = (b.top as usize, b.bottom as usize);
        let cm = col_mask(x0, x1);
        if pd {
            for (off, &r) in rows[y0..=y1].iter().enumerate() {
                let y = y0 + off;
                let (mut hit, mut clr) = (lv.bits.empty[y] & r & cm, 0_u64);
                while hit != 0 {
                    let x = hit.trailing_zeros() as usize;
                    hit &= hit - 1;
                    if d.can_place_water(lv, rooms, room, Point::new(x as i32, y as i32)) {
                        clr |= 1_u64 << x;
                    }
                }
                lv.bits.empty[y] &= !clr;
            }
        } else if (flags & ROOM_FLAG_AQUARIUM) != 0 {
            for (off, &r) in rows[y0..=y1].iter().enumerate() {
                let y = y0 + off;
                let mut hit = lv.bits.empty[y] & r & cm;
                lv.bits.empty[y] &= !hit;
                lv.bits.mark_painted(y, hit);
                while hit != 0 {
                    let x = hit.trailing_zeros() as usize;
                    hit &= hit - 1;
                    lv.map.cells[y * w + x] = terrain::WATER;
                }
            }
        } else {
            for (e, &r) in lv.bits.empty[y0..=y1].iter_mut().zip(&rows[y0..=y1]) {
                *e &= !(r & cm);
            }
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_arguments
)]
fn paint_grass_flat<D: FlatPaintDispatch>(
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    fill: f32,
    smooth: i32,
    d: &D,
    rng: &mut RandomStack,
) {
    let (w, h) = (lv.bits.width, lv.bits.height);
    let mut rows = [0_u64; 64];
    generate_patch_bits_into(
        &mut rows[..h],
        lv.width(),
        lv.height(),
        fill,
        smooth,
        true,
        rng,
    );
    let (ex, ey, inside) = lv.entrance().map_or((0, 0, false), |ec| {
        let (x, y) = lv.bits.cell_xy(ec);
        (x, y, x >= 8 && x + 8 < w && y >= 8 && y + 8 < h)
    });
    let (lx0, lx1, ly0, ly1) = if inside {
        (ex - 8, ex + 8, ey - 8, ey + 8)
    } else {
        (0, w - 1, ey.saturating_sub(9), (ey + 9).min(h - 1))
    };
    let (mut clr, mut skip) = ([0_u64; 64], 0_u64);
    let prng = rng.current_generator();
    for &room in order {
        let b = rooms[room].bounds;
        if b.left > b.right || b.top > b.bottom {
            continue;
        }
        let id = flat_room_kind_and_role(rooms[room].kind).0 as usize;
        let pd = (ROOM_FLAGS[id] & ROOM_FLAG_POINT_DEP_GRASS) != 0;
        if !pd && !d.can_place_grass(lv, rooms, room, Point::new(b.left, b.top)) {
            continue;
        }
        let (x0, x1) = (b.left as usize, b.right as usize);
        let (y0, y1) = (b.top as usize, b.bottom as usize);
        let cm = col_mask(x0, x1);
        let in_box = x1 >= lx0 && x0 <= lx1 && y1 >= ly0 && y0 <= ly1;
        if !pd && !in_box {
            for y in y0..=y1 {
                let hit = lv.bits.empty[y] & rows[y] & cm;
                clr[y] |= hit;
                skip += u64::from((hit & !(lv.bits.heap[y] | lv.bits.mob[y])).count_ones());
            }
            continue;
        }
        let mut cols = 0_u64;
        for (&e, &r) in lv.bits.empty[y0..=y1].iter().zip(&rows[y0..=y1]) {
            cols |= e & r & cm;
        }
        while cols != 0 {
            let x = cols.trailing_zeros() as usize;
            cols &= cols - 1;
            let (xb, in_lx) = (1_u64 << x, x >= lx0 && x <= lx1);
            for y in y0..=y1 {
                if (lv.bits.empty[y] & rows[y] & xb) == 0
                    || (pd && !d.can_place_grass(lv, rooms, room, Point::new(x as i32, y as i32)))
                {
                    continue;
                }
                clr[y] |= xb;
                if ((lv.bits.heap[y] | lv.bits.mob[y]) & xb) != 0 {
                    continue;
                }
                if !(in_lx && y >= ly0 && y <= ly1) {
                    skip += 1;
                    continue;
                }
                if skip > 0 {
                    prng.advance(skip);
                    skip = 0;
                }
                let m3 = 0b111_u64 << (x - 1);
                let c = (rows[y - 1] & m3).count_ones()
                    + (rows[y] & m3).count_ones()
                    + (rows[y + 1] & m3).count_ones();
                let tile = if prng.next_bits(24) < HIGH_GRASS_THRESH_24BIT[c as usize] {
                    terrain::HIGH_GRASS
                } else {
                    terrain::GRASS
                };
                lv.map.cells[y * w + x] = tile;
                lv.bits.mark_painted(y, xb);
            }
        }
    }
    if skip > 0 {
        prng.advance(skip);
    }
    for (e, &c) in lv.bits.empty[..h].iter_mut().zip(&clr[..h]) {
        *e &= !c;
    }
}
