//! Flat builder post-pass operations: `find_neighbours_flat`, `add_extra_connections_flat`,
//! zero-heap BFS `build_distance_map_flat`, and in-place active-order compaction.

#![allow(clippy::cast_possible_truncation)]

use crate::flat_abi::FlatRoomMeta;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_EDGES, MAX_FLAT_ROOMS};
use crate::rng::RandomStack;

use super::flat_core::{SmallU8Buf, flat_is_standard, flat_size_factor};
use super::flat_graph::{add_neighbour_flat, connect_rooms_flat};

pub(crate) struct SetupRoomsFlat {
    pub(crate) entrance: Option<u8>,
    pub(crate) exit: Option<u8>,
    pub(crate) shop: Option<u8>,
    pub(crate) main_path_rooms: SmallU8Buf<48>,
    pub(crate) multi_connections: SmallU8Buf<512>,
    pub(crate) single_connections: SmallU8Buf<48>,
}

impl SetupRoomsFlat {
    pub(crate) const fn new() -> Self {
        Self {
            entrance: None,
            exit: None,
            shop: None,
            main_path_rooms: SmallU8Buf::new(),
            multi_connections: SmallU8Buf::new(),
            single_connections: SmallU8Buf::new(),
        }
    }
}

#[inline]
pub(crate) fn selected_chance_flat(
    deck: &mut [f32],
    defaults: &[f32],
    rng: &mut RandomStack,
) -> usize {
    if let Some(i) = rng.chances(deck) {
        i
    } else {
        deck.copy_from_slice(defaults);
        rng.chances(deck)
            .expect("builder chance deck must contain positive weight")
    }
}

pub(crate) fn weight_rooms_flat(
    rooms: &[FlatRoomMeta],
    weighted: &mut SmallU8Buf<512>,
) -> Result<(), FlatFallback> {
    let orig = weighted.len();
    for i in 0..orig {
        let r = weighted.as_slice()[i];
        let m = rooms[usize::from(r)];
        if flat_is_standard(m) {
            let f = flat_size_factor(m);
            for _ in 1..f.wrapping_mul(f) {
                weighted.try_push(r)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn find_neighbours_flat(
    s: &mut BuilderGraphScratch,
    active: &[u8],
) -> Result<(), FlatFallback> {
    #[cfg(target_arch = "x86_64")]
    if let Some(res) = crate::builder_neighbours_x86::try_find_neighbours_flat_x86(s, active) {
        return res;
    }
    #[cfg(target_arch = "aarch64")]
    if let Some(res) = crate::builder_neighbours_neon::try_find_neighbours_flat_neon(s, active) {
        return res;
    }
    let n = active.len();
    if n < 2 {
        return Ok(());
    }
    if n > MAX_FLAT_ROOMS {
        return Err(FlatFallback::RoomCapExceeded(n));
    }
    let (mut ls, mut ts, mut rs, mut bs) = (
        [0_i32; MAX_FLAT_ROOMS],
        [0_i32; MAX_FLAT_ROOMS],
        [0_i32; MAX_FLAT_ROOMS],
        [0_i32; MAX_FLAT_ROOMS],
    );
    for (idx, &id) in active.iter().enumerate() {
        let b = s.rooms[usize::from(id)].bounds;
        (ls[idx], ts[idx], rs[idx], bs[idx]) = (b[0], b[1], b[2], b[3]);
    }
    for i in 0..n - 1 {
        let first = usize::from(active[i]);
        let (al, at, ar, ab) = (ls[i], ts[i], rs[i], bs[i]);
        for j in i + 1..n {
            let (bl, bt, br, bb) = (ls[j], ts[j], rs[j], bs[j]);
            if al <= br && bl <= ar && at <= bb && bt <= ab {
                let (il, ir) = (al.max(bl), ar.min(br));
                let (it, ib) = (at.max(bt), ab.min(bb));
                if (il == ir && ib.wrapping_sub(it) >= 2) || (it == ib && ir.wrapping_sub(il) >= 2)
                {
                    let _ = add_neighbour_flat(s, first, usize::from(active[j]))?;
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn add_extra_connections_flat(
    s: &mut BuilderGraphScratch,
    active: &[u8],
    chance: f32,
    ent_mask: u64,
    rng: &mut RandomStack,
    edges_overflow: &mut bool,
) -> Result<(), FlatFallback> {
    for &r_u8 in active {
        let room = usize::from(r_u8);
        for ni in 0..usize::from(s.nb_len[room]) {
            let nb = usize::from(s.nb_list[room][ni]);
            if (s.conn_mask[nb] & (1_u64 << room)) == 0 && rng.float() < chance {
                let _ = connect_rooms_flat(s, room, nb, ent_mask, rng, edges_overflow)?;
            }
        }
    }
    Ok(())
}

/// Zero-heap BFS/SPFA shortest-path distance map over [`BuilderGraphScratch`].
/// Updates `dist_price_nb_conn` bits `0..8` on each room and returns exact `i32` distances.
#[must_use]
pub fn build_distance_map_flat(
    scratch: &mut BuilderGraphScratch,
    focus: usize,
    passable_only: bool,
) -> [i32; MAX_FLAT_ROOMS] {
    let n = usize::from(scratch.room_count).min(MAX_FLAT_ROOMS);
    let mut dist = [i32::MAX; MAX_FLAT_ROOMS];
    if focus >= n {
        return dist;
    }
    let mut pass_mask = [0_u64; MAX_FLAT_ROOMS];
    if passable_only {
        for edge in &scratch.edges[..usize::from(scratch.edge_count).min(MAX_FLAT_EDGES)] {
            if matches!(edge.door_type_u8(), 0 | 1 | 3 | 4) {
                let (r0, r1) = (usize::from(edge.r0()), usize::from(edge.r1()));
                if r0 < n && r1 < n {
                    pass_mask[r0] |= 1_u64 << r1;
                    pass_mask[r1] |= 1_u64 << r0;
                }
            }
        }
    }
    let mut queue = [0_u8; 64];
    let (mut head, mut tail) = (0_usize, 1_usize);
    queue[0] = focus as u8;
    let mut in_queue = 1_u64 << focus;
    dist[focus] = 0;
    while head != tail {
        let r = usize::from(queue[head & 63]);
        head += 1;
        in_queue &= !(1_u64 << r);
        let d = dist[r];
        let price = i32::from(((scratch.rooms[r].dist_price_nb_conn >> 8) & 0xFF) as u8);
        let allowed = if passable_only {
            pass_mask[r]
        } else {
            scratch.conn_mask[r]
        };
        for &e_u8 in &scratch.conn_list[r][..usize::from(scratch.conn_len[r])] {
            let e = usize::from(e_u8);
            if (allowed & (1_u64 << e)) == 0 {
                continue;
            }
            let cand = d.wrapping_add(price);
            if dist[e] > cand {
                dist[e] = cand;
                if (in_queue & (1_u64 << e)) == 0 {
                    queue[tail & 63] = e as u8;
                    tail += 1;
                    in_queue |= 1_u64 << e;
                }
            }
        }
    }
    for (i, &d) in dist[..n].iter().enumerate() {
        let packed = u8::try_from(d.clamp(0, 255)).unwrap_or(255);
        scratch.rooms[i].dist_price_nb_conn =
            (scratch.rooms[i].dist_price_nb_conn & !0xFF) | u32::from(packed);
    }
    dist
}

/// Compacts `scratch` into exact `active` room order in place (zero heap allocations).
pub(crate) fn compact_scratch_to_active_order(s: &mut BuilderGraphScratch, active: &[u8]) {
    let m = active.len();
    if m == usize::from(s.room_count)
        && active
            .iter()
            .enumerate()
            .all(|(i, &id)| usize::from(id) == i)
    {
        return;
    }
    let mut remap = [0xFF_u8; MAX_FLAT_ROOMS];
    for (new, &old) in active.iter().enumerate() {
        remap[usize::from(old)] = new as u8;
    }
    let mut rooms_t = [FlatRoomMeta::default(); MAX_FLAT_ROOMS];
    let mut nb_list_t = [[0_u8; 16]; MAX_FLAT_ROOMS];
    let mut conn_list_t = [[0_u8; 16]; MAX_FLAT_ROOMS];
    let mut nb_len_t = [0_u8; MAX_FLAT_ROOMS];
    let mut conn_len_t = [0_u8; MAX_FLAT_ROOMS];
    let mut nb_mask_t = [0_u64; MAX_FLAT_ROOMS];
    let mut conn_mask_t = [0_u64; MAX_FLAT_ROOMS];
    let mut dir_t = [[0_u8; 4]; MAX_FLAT_ROOMS];
    for (new, &old_u8) in active.iter().enumerate() {
        let old = usize::from(old_u8);
        rooms_t[new] = s.rooms[old];
        rooms_t[new].aux_index = new as u32;
        let nl = usize::from(s.nb_len[old]);
        nb_len_t[new] = nl as u8;
        for k in 0..nl {
            let mapped = remap[usize::from(s.nb_list[old][k])];
            nb_list_t[new][k] = mapped;
            nb_mask_t[new] |= 1_u64 << mapped;
        }
        let cl = usize::from(s.conn_len[old]);
        conn_len_t[new] = cl as u8;
        for k in 0..cl {
            let mapped = remap[usize::from(s.conn_list[old][k])];
            conn_list_t[new][k] = mapped;
            conn_mask_t[new] |= 1_u64 << mapped;
        }
        dir_t[new] = s.conn_dir_counts[old];
    }
    s.rooms[..m].copy_from_slice(&rooms_t[..m]);
    s.nb_list[..m].copy_from_slice(&nb_list_t[..m]);
    s.conn_list[..m].copy_from_slice(&conn_list_t[..m]);
    s.nb_len[..m].copy_from_slice(&nb_len_t[..m]);
    s.conn_len[..m].copy_from_slice(&conn_len_t[..m]);
    s.nb_mask[..m].copy_from_slice(&nb_mask_t[..m]);
    s.conn_mask[..m].copy_from_slice(&conn_mask_t[..m]);
    s.conn_dir_counts[..m].copy_from_slice(&dir_t[..m]);
    s.room_count = m as u8;
    let mut we = 0_usize;
    for re in 0..usize::from(s.edge_count).min(MAX_FLAT_EDGES) {
        let mut e = s.edges[re];
        let (r0, r1) = (remap[usize::from(e.r0())], remap[usize::from(e.r1())]);
        if r0 != 0xFF && r1 != 0xFF {
            e.rooms_packed = (e.rooms_packed & 0xFFFF_0000) | u32::from(r0) | (u32::from(r1) << 8);
            s.edges[we] = e;
            we += 1;
        }
    }
    s.edge_count = we as u16;
}
