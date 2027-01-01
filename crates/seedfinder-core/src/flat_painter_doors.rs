//! Tier-1 zero-`dyn` room normalization, 3-bit `merge_class` merging, and
//! bitboard-adjacency single-pass door painting (`<= 64` rooms, `<= 64×64` map).

use crate::flat_engine::dispatch::FlatPaintDispatch;
use crate::flat_scratch::{FlatFallback, MAX_FLAT_GRID_EXTENT};
use crate::flat_tables::{
    MERGE_CLASS_CHASM_CONN, MERGE_CLASS_HALLWAY, MERGE_CLASS_NEVER, ROOM_FLAG_MERGE_CLASS_MASK,
    ROOM_FLAG_MERGE_CLASS_SHIFT, ROOM_FLAGS, flat_room_kind_and_role,
};
use crate::geometry::{Point, Rect, terrain};
use crate::level::{Feeling, Level};
use crate::painter::PaintError;
use crate::rng::RandomStack;
use crate::room::{DoorType, Room, RoomId, RoomKind, SizeCategory, place_doors_in_order};

pub(crate) const MAX_DOOR_ROOMS: usize = 64;

/// Returns the map size and normalizes the rooms only when they fit the
/// flat painter. The fallback painter needs the original bounds on failure.
pub(crate) fn normalize_rooms_flat(
    rooms: &mut [Room],
    feeling: Feeling,
) -> Result<(i32, i32), FlatFallback> {
    if rooms.is_empty() {
        return Err(FlatFallback::CorruptState("empty rooms"));
    }
    if rooms.len() > MAX_DOOR_ROOMS {
        return Err(FlatFallback::RoomCapExceeded(rooms.len()));
    }
    let pad = if feeling == Feeling::Chasm { 2 } else { 1 };
    let (mut lo_x, mut lo_y, mut hi_x, mut hi_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for r in &*rooms {
        lo_x = lo_x.min(r.bounds.left);
        lo_y = lo_y.min(r.bounds.top);
        hi_x = hi_x.max(r.bounds.right);
        hi_y = hi_y.max(r.bounds.bottom);
    }
    let (min_x, min_y) = (lo_x.wrapping_sub(pad), lo_y.wrapping_sub(pad));
    let width = hi_x.wrapping_sub(min_x).max(0).wrapping_add(pad + 1);
    let height = hi_y.wrapping_sub(min_y).max(0).wrapping_add(pad + 1);
    let ok =
        (3..=MAX_FLAT_GRID_EXTENT).contains(&width) && (3..=MAX_FLAT_GRID_EXTENT).contains(&height);
    if !ok {
        return Err(FlatFallback::GridExtentExceeded { width, height });
    }
    for r in rooms {
        r.shift(min_x.wrapping_neg(), min_y.wrapping_neg());
    }
    Ok((width, height))
}

#[inline]
pub(crate) fn place_doors_flat(
    rooms: &mut [Room],
    room: RoomId,
    rng: &mut RandomStack,
) -> Result<(), PaintError> {
    place_doors_in_order(rooms, &[room], rng)
        .map_err(|(room, neighbour)| PaintError::NoDoorCandidate { room, neighbour })
}

#[inline]
pub(crate) const fn can_ever_merge_pair(a_kind: RoomKind, b_kind: RoomKind, t: u8) -> bool {
    let a = (ROOM_FLAGS[flat_room_kind_and_role(a_kind).0 as usize] & ROOM_FLAG_MERGE_CLASS_MASK)
        >> ROOM_FLAG_MERGE_CLASS_SHIFT;
    let b = (ROOM_FLAGS[flat_room_kind_and_role(b_kind).0 as usize] & ROOM_FLAG_MERGE_CLASS_MASK)
        >> ROOM_FLAG_MERGE_CLASS_SHIFT;
    if a == MERGE_CLASS_NEVER || b == MERGE_CLASS_NEVER {
        return false;
    }
    if (a == MERGE_CLASS_CHASM_CONN || b == MERGE_CLASS_CHASM_CONN) && t != terrain::CHASM {
        return false;
    }
    !((a == MERGE_CLASS_HALLWAY || b == MERGE_CLASS_HALLWAY) && a != b)
}

/// Static-dispatch `merge_rooms` with 3-bit `merge_class` pre-filter from [`ROOM_FLAGS`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn merge_rooms_flat<D: FlatPaintDispatch>(
    lv: &mut Level,
    rooms: &[Room],
    room: RoomId,
    nb: RoomId,
    start: Option<Point>,
    t: u8,
    dispatch: &mut D,
    rng: &mut RandomStack,
) -> bool {
    let ok = can_ever_merge_pair(rooms[room].kind, rooms[nb].kind, t);
    if start.is_some() && !ok {
        return false;
    }
    let inter = rooms[room].bounds.intersect(rooms[nb].bounds);
    let vert = if inter.left == inter.right {
        true
    } else if inter.top == inter.bottom {
        false
    } else {
        return false;
    };
    let center = start.unwrap_or_else(|| inter.center_with(|b| rng.int_bound(b)));
    if !ok {
        return false;
    }
    let (fixed, init, lo_lim, hi_lim) = if vert {
        (inter.left, center.y, inter.top, inter.bottom)
    } else {
        (inter.top, center.x, inter.left, inter.right)
    };
    let mk = |c| {
        if vert {
            Point::new(fixed, c)
        } else {
            Point::new(c, fixed)
        }
    };
    let (mut lo, mut hi) = (init, init);
    while lo > lo_lim
        && dispatch.can_merge(lv, rooms, nb, room, mk(lo), t)
        && dispatch.can_merge(lv, rooms, room, nb, mk(lo), t)
    {
        lo = lo.wrapping_sub(1);
    }
    while hi < hi_lim
        && dispatch.can_merge(lv, rooms, nb, room, mk(hi), t)
        && dispatch.can_merge(lv, rooms, room, nb, mk(hi), t)
    {
        hi = hi.wrapping_add(1);
    }
    if hi.wrapping_sub(lo) < 3 {
        return false;
    }
    let open = if vert {
        Rect::new(fixed, lo.wrapping_add(1), fixed.wrapping_add(1), hi)
    } else {
        Rect::new(lo.wrapping_add(1), fixed, hi, fixed.wrapping_add(1))
    };
    dispatch.merge(lv, rooms, room, nb, open, t);
    true
}

#[inline]
fn bfs_hits_u64(adj: &[u64; MAX_DOOR_ROOMS], start: usize, mask: u64, min_hits: u32) -> bool {
    let mut visited = 1_u64 << start;
    if (visited & mask).count_ones() >= min_hits {
        return true;
    }
    let mut frontier = visited;
    while frontier != 0 {
        let u = frontier.trailing_zeros() as usize;
        frontier &= frontier - 1;
        let next = adj[u] & !visited;
        visited |= next;
        if (visited & mask).count_ones() >= min_hits {
            return true;
        }
        frontier |= next;
    }
    false
}

/// Single-pass Tier-1 door painter with `passable_adj: [u64; 64]` bitboard reachability.
#[allow(clippy::manual_midpoint, clippy::too_many_lines)]
pub(crate) fn paint_doors_flat<D: FlatPaintDispatch>(
    lv: &mut Level,
    rooms: &mut [Room],
    order: &[RoomId],
    dispatch: &mut D,
    rng: &mut RandomStack,
) {
    debug_assert!(rooms.len() <= MAX_DOOR_ROOMS);
    #[allow(clippy::cast_precision_loss)]
    let mut hc = if lv.depth > 1 {
        (lv.depth as f32 / 20.0_f32).min(1.0)
    } else {
        0.0
    };
    if lv.feeling == Feeling::Secrets {
        hc = (0.5_f32 + hc) / 2.0_f32;
    }
    let (mut adj, mut non_conn) = ([0_u64; MAX_DOOR_ROOMS], 0_u64);
    for (idx, room) in rooms.iter().enumerate() {
        if !matches!(room.kind, RoomKind::Connection(_)) {
            non_conn |= 1_u64 << idx;
        }
        for c in &room.connected {
            if c.door.is_some_and(|d| {
                matches!(
                    d.door_type,
                    DoorType::Empty | DoorType::Tunnel | DoorType::Unlocked | DoorType::Regular
                )
            }) {
                adj[idx] |= 1_u64 << c.room;
            }
        }
    }
    // A room ID is in 0..64. Keep the merge partners in one cache line.
    let mut merges = [u8::MAX; MAX_DOOR_ROOMS];
    let hide_entrance = (lv.depth == 1 && lv.intro) || (lv.depth == 2 && !lv.guide_searching_found);
    for &room in order {
        for ci in 0..rooms[room].connected.len() {
            let edge = rooms[room].connected[ci];
            let nb = edge.room;
            if usize::from(merges[room]) == nb || usize::from(merges[nb]) == room {
                continue;
            }
            let mut door = edge.door.unwrap();
            if merges[room] == u8::MAX
                && merges[nb] == u8::MAX
                && merge_rooms_flat(
                    lv,
                    rooms,
                    room,
                    nb,
                    Some(door.point),
                    terrain::EMPTY,
                    dispatch,
                    rng,
                )
            {
                if rooms[room].size_category == Some(SizeCategory::Normal) {
                    merges[room] = u8::try_from(nb).unwrap();
                }
                if rooms[nb].size_category == Some(SizeCategory::Normal) {
                    merges[nb] = u8::try_from(room).unwrap();
                }
                continue;
            }
            let original = door.door_type;
            if original == DoorType::Regular {
                let mut next = DoorType::Unlocked;
                if rng.float() < hc {
                    adj[room] &= !(1_u64 << nb);
                    adj[nb] &= !(1_u64 << room);
                    let keep = if lv.feeling == Feeling::Secrets {
                        bfs_hits_u64(&adj, room, non_conn, 2) && bfs_hits_u64(&adj, nb, non_conn, 2)
                    } else {
                        bfs_hits_u64(&adj, room, 1_u64 << nb, 1)
                    };
                    if keep {
                        next = DoorType::Hidden;
                    } else {
                        adj[room] |= 1_u64 << nb;
                        adj[nb] |= 1_u64 << room;
                    }
                }
                door.door_type = next;
            }
            if hide_entrance
                && door.door_type == DoorType::Unlocked
                && (rooms[room].is_entrance() || rooms[nb].is_entrance())
            {
                adj[room] &= !(1_u64 << nb);
                adj[nb] &= !(1_u64 << room);
                door.door_type = DoorType::Hidden;
            }
            if original != door.door_type {
                // We already have the forward edge. Only find the reverse once.
                rooms[room].connected[ci].door = Some(door);
                rooms[nb]
                    .connection_to_mut(room)
                    .unwrap()
                    .door
                    .as_mut()
                    .unwrap()
                    .door_type = door.door_type;
            }
            let cell = lv.point_to_cell(door.point);
            let tile = match door.door_type {
                DoorType::Empty => Some(terrain::EMPTY),
                DoorType::Tunnel => Some(lv.tunnel_tile()),
                DoorType::Water => Some(terrain::WATER),
                DoorType::Regular => None,
                DoorType::Unlocked => Some(terrain::DOOR),
                DoorType::Hidden => Some(terrain::SECRET_DOOR),
                DoorType::Barricade => Some(terrain::BARRICADE),
                DoorType::Locked => Some(terrain::LOCKED_DOOR),
                DoorType::Crystal => Some(terrain::CRYSTAL_DOOR),
                DoorType::Wall => Some(terrain::WALL),
            };
            if let Some(t) = tile {
                lv.map.cells[cell] = t;
            }
        }
    }
}
