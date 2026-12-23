//! Flat graph adjacency and connection operations over
//! [`crate::flat_scratch::BuilderGraphScratch`] (zero heap allocs, zero `unsafe`).

#![allow(clippy::cast_possible_truncation)]

use crate::flat_abi::{FlatDoor, FlatRoomMeta};
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_EDGES};
use crate::flat_tables::{
    QUEST_KIND_BASE, ROOM_FLAG_BLACKSMITH_TOP_CAP, ROOM_FLAG_CONNECT_POINT_USES_RNG,
    ROOM_FLAG_IS_MASS_GRAVE, ROOM_FLAG_MAX_CONN_ONE, ROOM_FLAG_MAX_CONN_TWO, ROOM_FLAGS,
    SECRET_KIND_BASE, SPECIAL_KIND_BASE, flat_room_has_ordinary_connect_points,
};
use crate::geometry::Rect;
use crate::rng::RandomStack;
use crate::room::{
    Direction, DoorType, QuestRoomKind, SecretRoomKind, SpecialRoomKind,
    can_connect_point_for_kind, room_kind_from_flat,
};

const KIND_DEMON_SPAWNER: u8 = SPECIAL_KIND_BASE + SpecialRoomKind::DemonSpawner as u8;
const KIND_RAT_KING: u8 = SECRET_KIND_BASE + SecretRoomKind::RatKing as u8;
const KIND_BLACKSMITH: u8 = QUEST_KIND_BASE + QuestRoomKind::Blacksmith as u8;

#[inline]
pub(crate) const fn flat_max_connections(m: FlatRoomMeta, dir: Direction) -> i32 {
    let fl = ROOM_FLAGS[m.flat_kind() as usize];
    if (fl & ROOM_FLAG_MAX_CONN_ONE) != 0 {
        1
    } else if (fl & ROOM_FLAG_MAX_CONN_TWO) != 0 {
        2
    } else if (fl & ROOM_FLAG_BLACKSMITH_TOP_CAP) != 0 && matches!(dir, Direction::Top) {
        1
    } else if matches!(dir, Direction::All) {
        16
    } else {
        4
    }
}

#[inline]
const fn dir_idx(dir: Direction) -> usize {
    (dir as usize).saturating_sub(1)
}

#[inline]
fn pair_dirs(a: Rect, b: Rect) -> Option<(Direction, Direction)> {
    let i = a.intersect(b);
    if i.width() == 0 && i.left == a.left {
        Some((Direction::Left, Direction::Right))
    } else if i.height() == 0 && i.top == a.top {
        Some((Direction::Top, Direction::Bottom))
    } else if i.width() == 0 && i.right == a.right {
        Some((Direction::Right, Direction::Left))
    } else if i.height() == 0 && i.bottom == a.bottom {
        Some((Direction::Bottom, Direction::Top))
    } else {
        None
    }
}

#[inline]
pub(crate) fn entrance_mask_flat(s: &BuilderGraphScratch) -> u64 {
    let mut mask = 0_u64;
    for (i, room) in s.rooms.iter().enumerate().take(usize::from(s.room_count)) {
        if room.is_entrance() {
            mask |= 1_u64 << i;
        }
    }
    mask
}

#[inline]
pub(crate) fn add_neighbour_flat(
    s: &mut BuilderGraphScratch,
    a: usize,
    b: usize,
) -> Result<bool, FlatFallback> {
    let bit_b = 1_u64 << b;
    if (s.nb_mask[a] & bit_b) != 0 {
        return Ok(true);
    }
    let inter = s.rooms[a].bounds_rect().intersect(s.rooms[b].bounds_rect());
    if !((inter.width() == 0 && inter.height() >= 2) || (inter.height() == 0 && inter.width() >= 2))
    {
        return Ok(false);
    }
    let (la, lb) = (usize::from(s.nb_len[a]), usize::from(s.nb_len[b]));
    if la >= 16 || lb >= 16 {
        return Err(FlatFallback::UnsupportedField("nb_len > 16"));
    }
    s.nb_mask[a] |= bit_b;
    s.nb_mask[b] |= 1_u64 << a;
    s.nb_list[a][la] = b as u8;
    s.nb_list[b][lb] = a as u8;
    s.nb_len[a] = (la + 1) as u8;
    s.nb_len[b] = (lb + 1) as u8;
    Ok(true)
}

#[inline]
fn can_connect_dir(s: &BuilderGraphScratch, r: usize, dir: Direction) -> bool {
    let m = s.rooms[r];
    if (ROOM_FLAGS[m.flat_kind() as usize] & ROOM_FLAG_IS_MASS_GRAVE) != 0
        && dir != Direction::Bottom
    {
        return false;
    }
    let total = i32::from(s.conn_len[r]);
    if total >= flat_max_connections(m, Direction::All) {
        return false;
    }
    if dir == Direction::All {
        return true;
    }
    let max_dir = flat_max_connections(m, dir);
    total < max_dir || i32::from(s.conn_dir_counts[r][dir_idx(dir)]) < max_dir
}

fn pair_disallowed(s: &BuilderGraphScratch, a: usize, b: usize, ent_mask: u64) -> bool {
    let (ma, mb) = (s.rooms[a], s.rooms[b]);
    let fka = ma.flat_kind();
    if (fka == KIND_RAT_KING && mb.is_entrance())
        || ((fka == KIND_BLACKSMITH || fka == KIND_DEMON_SPAWNER) && mb.is_exit())
        || (ma.is_exit() && mb.is_entrance())
        || (ma.is_entrance() && mb.is_exit())
    {
        return true;
    }
    if (ROOM_FLAGS[fka as usize] & ROOM_FLAG_IS_MASS_GRAVE) != 0 {
        let mut frontier = 1_u64 << b;
        if (frontier & ent_mask) != 0 {
            return true;
        }
        for _ in 0..3 {
            let mut next = 0_u64;
            while frontier != 0 {
                let u = frontier.trailing_zeros() as usize;
                frontier &= frontier - 1;
                next |= s.conn_mask[u];
            }
            if (next & ent_mask) != 0 {
                return true;
            }
            frontier = next;
        }
    }
    false
}

#[inline]
fn pair_has_connect_point(ma: FlatRoomMeta, mb: FlatRoomMeta, rng: &mut RandomStack) -> bool {
    let (ba, bb) = (ma.bounds_rect(), mb.bounds_rect());
    let inter = ba.intersect(bb);
    if flat_room_has_ordinary_connect_points(ma.flat_kind(), ma.role())
        && flat_room_has_ordinary_connect_points(mb.flat_kind(), mb.role())
        && !ba.is_empty()
        && !bb.is_empty()
    {
        return (inter.width() == 0 && inter.height() >= 2)
            || (inter.height() == 0 && inter.width() >= 2);
    }
    let ka = room_kind_from_flat(ma.flat_kind(), ma.role()).expect("valid flat room kind");
    let kb = room_kind_from_flat(mb.flat_kind(), mb.role()).expect("valid flat room kind");
    inter.points().any(|p| {
        can_connect_point_for_kind(ka, ba, p, rng) && can_connect_point_for_kind(kb, bb, p, rng)
    })
}

fn can_connect_directed(
    s: &BuilderGraphScratch,
    a: usize,
    b: usize,
    ent_mask: u64,
    rng: &mut RandomStack,
) -> bool {
    if pair_disallowed(s, a, b, ent_mask) || !pair_has_connect_point(s.rooms[a], s.rooms[b], rng) {
        return false;
    }
    pair_dirs(s.rooms[a].bounds_rect(), s.rooms[b].bounds_rect())
        .is_some_and(|(da, db)| can_connect_dir(s, a, da) && can_connect_dir(s, b, db))
}

pub(crate) fn connect_rooms_flat(
    s: &mut BuilderGraphScratch,
    a: usize,
    b: usize,
    ent_mask: u64,
    rng: &mut RandomStack,
    edges_overflow: &mut bool,
) -> Result<bool, FlatFallback> {
    let (ma, mb) = (s.rooms[a], s.rooms[b]);
    let uses_rng = ((ROOM_FLAGS[ma.flat_kind() as usize] | ROOM_FLAGS[mb.flat_kind() as usize])
        & ROOM_FLAG_CONNECT_POINT_USES_RNG)
        != 0;
    if (s.nb_mask[a] & (1_u64 << b)) == 0 && !add_neighbour_flat(s, a, b)? {
        return Ok(false);
    }
    if (s.conn_mask[a] & (1_u64 << b)) != 0 {
        return Ok(false);
    }
    let (ba, bb) = (ma.bounds_rect(), mb.bounds_rect());
    let Some((da, db)) = pair_dirs(ba, bb) else {
        if uses_rng {
            let _ = can_connect_directed(s, a, b, ent_mask, rng)
                && can_connect_directed(s, b, a, ent_mask, rng);
        }
        return Ok(false);
    };
    let ok = if uses_rng {
        can_connect_directed(s, a, b, ent_mask, rng) && can_connect_directed(s, b, a, ent_mask, rng)
    } else {
        !pair_disallowed(s, a, b, ent_mask)
            && !pair_disallowed(s, b, a, ent_mask)
            && can_connect_dir(s, a, da)
            && can_connect_dir(s, b, db)
            && pair_has_connect_point(ma, mb, rng)
    };
    if !ok {
        return Ok(false);
    }
    let (la, lb) = (usize::from(s.conn_len[a]), usize::from(s.conn_len[b]));
    if la >= 16 || lb >= 16 {
        return Err(FlatFallback::UnsupportedField("conn_len > 16"));
    }
    s.conn_mask[a] |= 1_u64 << b;
    s.conn_mask[b] |= 1_u64 << a;
    s.conn_list[a][la] = b as u8;
    s.conn_list[b][lb] = a as u8;
    s.conn_len[a] = (la + 1) as u8;
    s.conn_len[b] = (lb + 1) as u8;
    s.conn_dir_counts[a][dir_idx(da)] += 1;
    s.conn_dir_counts[b][dir_idx(db)] += 1;
    let ei = usize::from(s.edge_count);
    if ei < MAX_FLAT_EDGES {
        s.edges[ei] = FlatDoor::new(0, 0, a as u8, b as u8, DoorType::Empty, 0);
        s.edge_count += 1;
    } else {
        *edges_overflow = true;
    }
    Ok(true)
}

fn remove_u8_ordered(list: &mut [u8; 16], len: &mut u8, target: u8) {
    let mut w = 0_usize;
    for r in 0..usize::from(*len) {
        if list[r] != target {
            list[w] = list[r];
            w += 1;
        }
    }
    *len = w as u8;
}

pub(crate) fn clear_connections_flat(s: &mut BuilderGraphScratch, room: usize) {
    let (target, bit) = (room as u8, !(1_u64 << room));
    for i in 0..usize::from(s.nb_len[room]) {
        let nb = usize::from(s.nb_list[room][i]);
        s.nb_mask[nb] &= bit;
        remove_u8_ordered(&mut s.nb_list[nb], &mut s.nb_len[nb], target);
    }
    s.nb_mask[room] = 0;
    s.nb_len[room] = 0;
    for i in 0..usize::from(s.conn_len[room]) {
        let peer = usize::from(s.conn_list[room][i]);
        s.conn_mask[peer] &= bit;
        remove_u8_ordered(&mut s.conn_list[peer], &mut s.conn_len[peer], target);
        let mut counts = [0_u8; 4];
        let bp = s.rooms[peer].bounds_rect();
        for k in 0..usize::from(s.conn_len[peer]) {
            let other = usize::from(s.conn_list[peer][k]);
            if let Some((dp, _)) = pair_dirs(bp, s.rooms[other].bounds_rect()) {
                counts[dir_idx(dp)] += 1;
            }
        }
        s.conn_dir_counts[peer] = counts;
    }
    s.conn_mask[room] = 0;
    s.conn_len[room] = 0;
    s.conn_dir_counts[room] = [0; 4];
}
