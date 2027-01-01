//! Non-cosmetic Tier-1 region decorators reading `level.bits.empty` so
//! zero-map-write water and grass remain 100% bit-exact.

use crate::flat_engine::col_mask;
use crate::flat_engine::deco_halls::{MAX_VALID_6, decorate_halls_flat, skip_bound_n};
use crate::flat_engine::dispatch::FlatPaintDispatch;
use crate::flat_engine::painter_doors::merge_rooms_flat;
use crate::geometry::{Point, Rect, painter as draw, terrain};
use crate::level::Level;
use crate::painter::standard_can_merge;
use crate::rng::RandomStack;
use crate::room::{ConnectionRoomKind, QuestRoomKind, Room, RoomId, RoomKind, StandardRoomKind};

#[inline]
fn is_empty_bit(lv: &Level, cell: usize) -> bool {
    let (x, y) = lv.bits.cell_xy(cell);
    (lv.bits.empty[y] >> x) & 1 != 0
}

#[inline]
fn paint_tile(lv: &mut Level, cell: usize, tile: u8) {
    lv.map.cells[cell] = tile;
    let (x, y) = lv.bits.cell_xy(cell);
    lv.bits.paint_terrain(y, 1_u64 << x, tile);
}

const fn is_java_special_room(kind: RoomKind) -> bool {
    matches!(
        kind,
        RoomKind::Special(_)
            | RoomKind::Secret(_)
            | RoomKind::Quest(
                QuestRoomKind::MassGrave | QuestRoomKind::RotGarden | QuestRoomKind::AmbitiousImp
            )
    )
}

fn has_door_at(rooms: &[Room], room: RoomId, point: Point) -> bool {
    rooms[room]
        .connected
        .iter()
        .any(|c| c.door.is_some_and(|d| d.point == point))
}

pub(crate) fn decorate_region_flat(
    region: usize,
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    rng: &mut RandomStack,
) {
    match region {
        1 => decorate_prison_flat(lv, rooms, order, rng),
        2 => decorate_caves_flat(lv, rooms, order, rng),
        4 => decorate_halls_flat(lv, rooms, order, rng),
        _ => {}
    }
}

fn visit_chasm_pairs(
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    mut f: impl FnMut(&mut Level, RoomKind, usize) -> bool,
) -> bool {
    let w = lv.bits.width;
    for &room in order {
        let kind = rooms[room].kind;
        if is_java_special_room(kind) {
            continue;
        }
        let b = rooms[room].bounds;
        for y in (b.top + 1..b.bottom).rev() {
            let start = lv.point_to_cell(Point::new(b.left + 1, y));
            let end = lv.point_to_cell(Point::new(b.right, y));
            for cell in start..end {
                if lv.map.cells[cell] == terrain::CHASM
                    && lv.map.cells[cell - w] == terrain::CHASM
                    && f(lv, kind, cell)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn decorate_prison_flat(lv: &mut Level, rooms: &[Room], order: &[RoomId], rng: &mut RandomStack) {
    if !visit_chasm_pairs(lv, rooms, order, |_, _, _| true) {
        return;
    }
    let (w, h) = (lv.bits.width, lv.bits.height);
    let rm = if w == 64 { u64::MAX } else { (1_u64 << w) - 1 };
    let mut empty = 0_u64;
    if h == 3 {
        empty = u64::from((lv.bits.empty[1] & rm & !1_u64 & !(1_u64 << (w - 1))).count_ones());
    } else if h > 3 {
        empty += u64::from((lv.bits.empty[1] & rm & !1_u64).count_ones());
        for &row in &lv.bits.empty[2..h - 2] {
            empty += u64::from((row & rm).count_ones());
        }
        empty += u64::from((lv.bits.empty[h - 2] & rm & !(1_u64 << (w - 1))).count_ones());
    }
    rng.current_generator().advance(empty);
    visit_chasm_pairs(lv, rooms, order, |lv, kind, cell| {
        let chance = match kind {
            RoomKind::Standard(StandardRoomKind::Fissure) => 3,
            RoomKind::Standard(StandardRoomKind::ChasmBridge)
            | RoomKind::Entrance(StandardRoomKind::ChasmBridge)
            | RoomKind::Exit(StandardRoomKind::ChasmBridge) => 5,
            _ => 15,
        };
        if rng.int_bound(chance) == 0 {
            paint_tile(lv, cell, terrain::REGION_DECO_ALT);
        }
        false
    });
}

struct DecoMergeDispatch(bool);

impl FlatPaintDispatch for DecoMergeDispatch {
    fn paint_room(&mut self, _: &mut Level, _: &mut [Room], _: RoomId, _: &mut RandomStack) {}

    fn can_merge(&self, lv: &Level, rooms: &[Room], r: RoomId, _: RoomId, p: Point, t: u8) -> bool {
        let inside = || lv.point_to_cell(rooms[r].point_inside(p, 1));
        match rooms[r].kind {
            RoomKind::Standard(k) | RoomKind::Entrance(k) | RoomKind::Exit(k) => match k {
                StandardRoomKind::Ruins if self.0 => true,
                StandardRoomKind::RegionDecoBridge if !self.0 => {
                    lv.map.cells[inside()] != terrain::REGION_DECO_ALT
                }
                StandardRoomKind::CavesFissure if !self.0 => {
                    t == terrain::CHASM || lv.map.cells[inside()] != terrain::CHASM
                }
                StandardRoomKind::Burned | StandardRoomKind::Minefield => {
                    is_empty_bit(lv, inside())
                }
                _ => standard_can_merge(lv, rooms, r, p),
            },
            RoomKind::Quest(QuestRoomKind::RitualSite) if !self.0 => {
                standard_can_merge(lv, rooms, r, p)
            }
            RoomKind::Connection(ConnectionRoomKind::Walkway | ConnectionRoomKind::RingBridge) => {
                t == terrain::CHASM
            }
            RoomKind::Connection(ConnectionRoomKind::Bridge) if self.0 => t == terrain::CHASM,
            _ => false,
        }
    }

    fn merge(&mut self, lv: &mut Level, _: &[Room], _: RoomId, _: RoomId, o: Rect, t: u8) {
        draw::fill_rect(&mut lv.map, o, t);
        let x0 = usize::try_from(o.left).unwrap();
        let x1 = usize::try_from(o.right - 1).unwrap();
        let mask = col_mask(x0, x1);
        for y in o.top..o.bottom {
            lv.bits.paint_terrain(usize::try_from(y).unwrap(), mask, t);
        }
    }
}

pub(crate) fn merge_disconnected(
    lv: &mut Level,
    rooms: &[Room],
    order: &[RoomId],
    halls: bool,
    rng: &mut RandomStack,
) {
    let mut dispatch = DecoMergeDispatch(halls);
    for &room in order {
        for &nb in &rooms[room].neighbours {
            if rooms[room].connection_to(nb).is_none() {
                let tile = if rng.int_bound(3) == 0 {
                    terrain::REGION_DECO
                } else {
                    terrain::CHASM
                };
                merge_rooms_flat(lv, rooms, room, nb, None, tile, &mut dispatch, rng);
            }
        }
    }
}

fn decorate_caves_flat(lv: &mut Level, rooms: &[Room], order: &[RoomId], rng: &mut RandomStack) {
    merge_disconnected(lv, rooms, order, false, rng);
    let (wi, w) = (lv.width(), lv.bits.width);
    for &room in order {
        if !rooms[room].is_standard()
            || matches!(rooms[room].kind, RoomKind::Quest(QuestRoomKind::Blacksmith))
            || rooms[room].width() <= 4
            || rooms[room].height() <= 4
        {
            continue;
        }
        let b = rooms[room].bounds;
        let sq = rooms[room].width().wrapping_mul(rooms[room].height());
        let corners = [
            (Point::new(b.left + 1, b.top + 1), [-1, -wi, 1, wi]),
            (Point::new(b.right - 1, b.top + 1), [1, -wi, -1, wi]),
            (Point::new(b.left + 1, b.bottom - 1), [-1, wi, 1, -wi]),
            (Point::new(b.right - 1, b.bottom - 1), [1, wi, -1, -wi]),
        ];
        for (corner, offs) in corners {
            if rng.int_bound(sq) <= 8 {
                continue;
            }
            let cell = lv.point_to_cell(corner);
            let ci = i32::try_from(cell).expect("map fits i32");
            let [fw, sw, fo, so] = offs.map(|d| usize::try_from(ci + d).unwrap());
            if terrain::flags(lv.map.cells[cell]) & terrain::SOLID == 0
                && lv.map.cells[fw] == terrain::WALL
                && !has_door_at(rooms, room, lv.map.cell_to_point(fw))
                && lv.map.cells[sw] == terrain::WALL
                && !has_door_at(rooms, room, lv.map.cell_to_point(sw))
                && lv.map.cells[fo] != terrain::TRAP
                && lv.map.cells[so] != terrain::TRAP
            {
                paint_tile(lv, cell, terrain::WALL);
                lv.remove_trap(cell);
            }
        }
    }
    let Some(bs) = rooms
        .iter()
        .find(|r| matches!(r.kind, RoomKind::Quest(QuestRoomKind::Blacksmith)))
    else {
        return;
    };
    let h = lv.bits.height;
    let top = usize::try_from(bs.bounds.top.max(1)).unwrap();
    let bottom = usize::try_from(bs.bounds.bottom).unwrap().min(h - 2);
    let left = usize::try_from(bs.bounds.left.max(0)).unwrap();
    let right = usize::try_from(bs.bounds.right).unwrap().min(w - 1);
    let pre_mask = (1_u64 << left) - 1;
    let in_mask = if right - left + 1 >= 64 {
        u64::MAX
    } else {
        ((1_u64 << (right - left + 1)) - 1) << left
    };
    let mut skip_before = 0_usize;
    for (idx, &row) in lv.bits.empty[1..top].iter().enumerate() {
        let emp = if idx == 0 { row & !1_u64 } else { row };
        skip_before += emp.count_ones() as usize;
    }
    let g = rng.current_generator();
    skip_bound_n(g, skip_before, MAX_VALID_6);
    for y in top..=bottom {
        let emp = if y == 1 {
            lv.bits.empty[y] & !1_u64
        } else {
            lv.bits.empty[y]
        };
        skip_bound_n(g, (emp & pre_mask).count_ones() as usize, MAX_VALID_6);
        let mut inside = emp & in_mask;
        let base = y * w;
        while inside != 0 {
            let x = inside.trailing_zeros() as usize;
            inside &= inside - 1;
            let cell = base + x;
            let wc = i32::from(lv.map.cells[cell + 1] == terrain::WALL)
                + i32::from(lv.map.cells[cell - 1] == terrain::WALL)
                + i32::from(lv.map.cells[cell + w] == terrain::WALL)
                + i32::from(lv.map.cells[cell - w] == terrain::WALL);
            if g.next_i32_bound(6) <= wc {
                paint_tile(lv, cell, terrain::EMPTY_DECO);
            }
        }
        if y < bottom {
            let post = emp & !(pre_mask | in_mask);
            skip_bound_n(g, post.count_ones() as usize, MAX_VALID_6);
        }
    }
}
