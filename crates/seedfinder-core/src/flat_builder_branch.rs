//! Flat builder setup (`u64` dedup), `place_room_flat`, and `create_branches_flat`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use crate::builder_simd::CollisionSoa;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::geometry::Rect;
use crate::rng::RandomStack;
use crate::room::{Direction, Room, SpecialRoomKind};

use super::flat_core::{
    SmallU8Buf, create_connection_meta_flat, flat_is_connection, flat_is_secret, flat_is_shop,
    flat_is_standard, flat_min_ov, flat_set_shop_min_ov, flat_size_factor, maze_connection_meta,
    push_flat_room, set_size_with_limit_flat,
};
use super::flat_graph::{clear_connections_flat, connect_rooms_flat, flat_max_connections};
use super::flat_post::selected_chance_flat;
use super::{
    PointF, angle_toward_center, apply_place_bounds, compute_place_start, find_free_space_soa_dir,
    random_angle_from_target, room_center_f,
};

#[inline]
pub(crate) fn place_room_flat(
    s: &mut BuilderGraphScratch,
    soa: &CollisionSoa,
    colliding: &mut Vec<u64>,
    previous: usize,
    previous_bounds: Rect,
    previous_center: PointF,
    next: usize,
    max_size: i32,
    angle: f32,
    ent_mask: u64,
    rng: &mut RandomStack,
    shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    edges_overflow: &mut bool,
) -> Result<bool, FlatFallback> {
    let (angle, dir, start, slope_or_inv, is_fast) =
        compute_place_start(previous_bounds, previous_center, angle);
    let space = find_free_space_soa_dir(start, soa, max_size, dir, rng, colliding);
    if flat_is_shop(s.rooms[next]) {
        let mut tmp = Room::special(SpecialRoomKind::Shop);
        tmp.bounds = s.rooms[next].bounds_rect();
        tmp.minimum_dimension_override = flat_min_ov(s.rooms[next]);
        shop_size_hook(&mut tmp, rng);
        if let Some(dim) = tmp.minimum_dimension_override {
            flat_set_shop_min_ov(&mut s.rooms[next], dim);
        }
    }
    if !set_size_with_limit_flat(
        &mut s.rooms[next],
        space.width().wrapping_add(1),
        space.height().wrapping_add(1),
        rng,
    ) {
        return Ok(false);
    }
    let mut next_bounds = s.rooms[next].bounds_rect();
    apply_place_bounds(
        previous_bounds,
        previous_center,
        space,
        dir,
        angle,
        slope_or_inv,
        is_fast,
        &mut next_bounds,
    );
    s.rooms[next].set_bounds_rect(next_bounds);
    connect_rooms_flat(s, next, previous, ent_mask, rng, edges_overflow)
}

#[inline]
fn rollback_branch(
    s: &mut BuilderGraphScratch,
    failed_room: usize,
    connecting: &mut SmallU8Buf<48>,
    active: &mut SmallU8Buf<48>,
    active_soa: &mut CollisionSoa,
    saved: (usize, u8, u16, bool),
    edges_overflow: &mut bool,
) {
    clear_connections_flat(s, failed_room);
    for &c in connecting.as_slice() {
        clear_connections_flat(s, usize::from(c));
    }
    active.truncate(saved.0);
    active_soa.truncate(saved.0);
    s.room_count = saved.1;
    s.edge_count = saved.2;
    *edges_overflow = saved.3;
    connecting.clear();
}

pub(crate) fn create_branches_flat<F>(
    s: &mut BuilderGraphScratch,
    active: &mut SmallU8Buf<48>,
    active_soa: &mut CollisionSoa,
    colliding: &mut Vec<u64>,
    branchable: &mut SmallU8Buf<512>,
    rooms_to_branch: &[u8],
    connection_chances: &[f32],
    depth: u32,
    ent_mask: u64,
    rng: &mut RandomStack,
    edges_overflow: &mut bool,
    mut branch_center: F,
) -> Result<bool, FlatFallback>
where
    F: FnMut(u8) -> Option<PointF>,
{
    if connection_chances.len() > 16 {
        return Err(FlatFallback::UnsupportedField("branch_tunnel_chances > 16"));
    }
    let mut deck_buf = [0.0_f32; 16];
    let deck = &mut deck_buf[..connection_chances.len()];
    deck.copy_from_slice(connection_chances);
    let mut connecting = SmallU8Buf::<48>::new();
    let (mut room_idx, mut failed) = (0_usize, 0_i32);
    while room_idx < rooms_to_branch.len() {
        if failed > 100 {
            return Ok(false);
        }
        let room_u8 = rooms_to_branch[room_idx];
        let room = usize::from(room_u8);
        connecting.clear();
        let saved = (active.len(), s.room_count, s.edge_count, *edges_overflow);
        let mut current = loop {
            let bound = i32::try_from(branchable.len()).unwrap_or(i32::MAX);
            let idx = usize::try_from(rng.int_bound(bound)).unwrap_or(0);
            let cand = branchable.as_slice()[idx];
            if !(flat_is_secret(s.rooms[room]) && flat_is_connection(s.rooms[usize::from(cand)])) {
                break cand;
            }
        };
        let n_conn = selected_chance_flat(deck, connection_chances, rng);
        deck[n_conn] -= 1.0;
        for _ in 0..n_conn {
            let meta = if flat_is_secret(s.rooms[room]) {
                maze_connection_meta()
            } else {
                create_connection_meta_flat(depth, rng)
            };
            let tunnel_u8 = push_flat_room(s, meta)?;
            let (tunnel, cur) = (usize::from(tunnel_u8), usize::from(current));
            let prev_b = s.rooms[cur].bounds_rect();
            let prev_c = room_center_f(prev_b);
            let (_, mw, _, mh) = s.rooms[tunnel].size_limits();
            let to_c = angle_toward_center(branch_center(current), prev_c);
            let mut tries = 3;
            let placed = loop {
                let target = random_angle_from_target(to_c, rng);
                let ok = place_room_flat(
                    s,
                    active_soa,
                    colliding,
                    cur,
                    prev_b,
                    prev_c,
                    tunnel,
                    mw.max(mh),
                    target,
                    ent_mask,
                    rng,
                    &mut |_, _| {},
                    edges_overflow,
                )?;
                tries -= 1;
                if ok || tries <= 0 {
                    break ok;
                }
            };
            if !placed {
                rollback_branch(
                    s,
                    tunnel,
                    &mut connecting,
                    active,
                    active_soa,
                    saved,
                    edges_overflow,
                );
                break;
            }
            connecting.try_push(tunnel_u8)?;
            active.try_push(tunnel_u8)?;
            active_soa.push(s.rooms[tunnel].bounds_rect());
            current = tunnel_u8;
        }
        if connecting.len() != n_conn {
            failed = failed.wrapping_add(1);
            continue;
        }
        let room_slot = if room < active.len() && active.as_slice()[room] == room_u8 {
            Some(room)
        } else {
            active.as_slice().iter().position(|&c| c == room_u8)
        };
        let cur = usize::from(current);
        let prev_b = s.rooms[cur].bounds_rect();
        let prev_c = room_center_f(prev_b);
        let (_, mw, _, mh) = s.rooms[room].size_limits();
        let to_c = angle_toward_center(branch_center(current), prev_c);
        let mut tries = 10;
        let placed = loop {
            let target = random_angle_from_target(to_c, rng);
            let ok = place_room_flat(
                s,
                active_soa,
                colliding,
                cur,
                prev_b,
                prev_c,
                room,
                mw.max(mh),
                target,
                ent_mask,
                rng,
                &mut |_, _| {},
                edges_overflow,
            )?;
            if let Some(slot) = room_slot {
                active_soa.set(slot, s.rooms[room].bounds_rect());
            }
            tries -= 1;
            if ok || tries <= 0 {
                break ok;
            }
        };
        if !placed {
            rollback_branch(
                s,
                room,
                &mut connecting,
                active,
                active_soa,
                saved,
                edges_overflow,
            );
            failed = failed.wrapping_add(1);
            continue;
        }
        for &c in connecting.as_slice() {
            if rng.int_bound(3) <= 1 {
                branchable.try_push(c)?;
            }
        }
        if flat_max_connections(s.rooms[room], Direction::All) > 1 && rng.int_bound(3) == 0 {
            if flat_is_standard(s.rooms[room]) {
                let f = flat_size_factor(s.rooms[room]);
                for _ in 0..f.wrapping_mul(f) {
                    branchable.try_push(room_u8)?;
                }
            } else {
                branchable.try_push(room_u8)?;
            }
        }
        room_idx += 1;
    }
    Ok(true)
}
