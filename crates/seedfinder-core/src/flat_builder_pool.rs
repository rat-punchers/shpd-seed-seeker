//! Reusable `thread_local!` flat-builder pool and shared flat-attempt helpers.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_arguments
)]

use std::cell::Cell;

use crate::builder_simd::CollisionSoa;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_ROOMS};
use crate::java_math::f32_to_i32;
use crate::rng::RandomStack;
use crate::room::{Direction, Room, RoomId};

use super::flat_branch::place_room_flat;
use super::flat_core::{
    SmallU8Buf, create_connection_meta_flat, flat_is_shop, flat_is_standard, flat_size_factor,
    push_flat_room,
};
use super::flat_flush::flush_scratch_to_rooms;
use super::flat_graph::flat_max_connections;
use super::flat_post::{
    SetupRoomsFlat, add_extra_connections_flat, compact_scratch_to_active_order,
    find_neighbours_flat, selected_chance_flat, weight_rooms_flat,
};
use super::{
    PointF, RegularBuilder, add_extra_connections, angle_between_points, compact_to_active_order,
    find_neighbours, room_center_f,
};

pub(crate) struct FlatBuilderPool {
    pub(crate) scratch: Box<BuilderGraphScratch>,
    pub(crate) active_soa: CollisionSoa,
    pub(crate) loop_soa: CollisionSoa,
    pub(crate) colliding: Vec<u64>,
}

impl FlatBuilderPool {
    fn new() -> Self {
        Self {
            scratch: Box::new(BuilderGraphScratch::new()),
            active_soa: CollisionSoa::new(),
            loop_soa: CollisionSoa::new(),
            colliding: Vec::new(),
        }
    }
}

pub(crate) struct FlatPoolGuard(Option<FlatBuilderPool>);

impl FlatPoolGuard {
    pub(crate) fn acquire() -> Self {
        FLAT_POOL.with(|cell| Self(Some(cell.take().unwrap_or_else(FlatBuilderPool::new))))
    }

    #[inline]
    pub(crate) fn get_mut(&mut self) -> &mut FlatBuilderPool {
        self.0.as_mut().expect("flat builder pool present")
    }
}

impl Drop for FlatPoolGuard {
    fn drop(&mut self) {
        if let Some(pool) = self.0.take() {
            FLAT_POOL.with(|cell| cell.set(Some(pool)));
        }
    }
}

thread_local! {
    static FLAT_POOL: Cell<Option<FlatBuilderPool>> = const { Cell::new(None) };
}

pub(crate) enum FlatAttemptOutcome {
    Built,
    Failed,
    LegacyTail { active: SmallU8Buf<48> },
}

#[inline]
pub(crate) fn angle_between_flat(s: &BuilderGraphScratch, a: usize, b: usize) -> f32 {
    angle_between_points(
        room_center_f(s.rooms[a].bounds_rect()),
        room_center_f(s.rooms[b].bounds_rect()),
    )
}

#[inline]
pub(crate) fn loop_center_flat(s: &BuilderGraphScratch, loop_rooms: &[u8]) -> PointF {
    let mut center = PointF::default();
    for &r in loop_rooms {
        let b = s.rooms[usize::from(r)].bounds;
        center.x += b[0].wrapping_add(b[2]) as f32 / 2.0;
        center.y += b[1].wrapping_add(b[3]) as f32 / 2.0;
    }
    center.x /= loop_rooms.len() as f32;
    center.y /= loop_rooms.len() as f32;
    center
}

#[inline]
pub(crate) fn can_fit_branches_after_shop(
    s: &BuilderGraphScratch,
    setup: &SetupRoomsFlat,
    branch_chances: &[f32],
) -> bool {
    let max_t = branch_chances
        .iter()
        .enumerate()
        .rev()
        .find(|&(_, &w)| w > 0.0)
        .map_or(0, |(i, _)| i);
    let worst = usize::from(s.room_count)
        + (setup.multi_connections.len() + setup.single_connections.len()) * max_t;
    worst <= MAX_FLAT_ROOMS && branch_chances.len() <= 16
}

pub(crate) fn finish_flat_phase4(
    s: &mut BuilderGraphScratch,
    active: &SmallU8Buf<48>,
    extra_chance: f32,
    ent_mask: u64,
    rng: &mut RandomStack,
    edges_overflow: &mut bool,
) -> Result<FlatAttemptOutcome, FlatFallback> {
    if let Err(FlatFallback::UnsupportedField("nb_len > 16")) =
        find_neighbours_flat(s, active.as_slice())
    {
        return Ok(FlatAttemptOutcome::LegacyTail {
            active: active.clone(),
        });
    }
    add_extra_connections_flat(
        s,
        active.as_slice(),
        extra_chance,
        ent_mask,
        rng,
        edges_overflow,
    )?;
    compact_scratch_to_active_order(s, active.as_slice());
    Ok(FlatAttemptOutcome::Built)
}

pub(crate) fn finish_legacy_tail(
    s: &BuilderGraphScratch,
    active: &[u8],
    rooms: &mut Vec<Room>,
    extra_chance: f32,
    rng: &mut RandomStack,
) {
    flush_scratch_to_rooms(s, rooms);
    for room in rooms.iter_mut() {
        room.neighbours.clear();
    }
    let active_ids: Vec<RoomId> = active.iter().map(|&id| usize::from(id)).collect();
    find_neighbours(rooms, &active_ids);
    add_extra_connections(rooms, &active_ids, extra_chance, rng);
    let mut remap = Vec::new();
    compact_to_active_order(rooms, &active_ids, &mut remap);
}

pub(crate) fn setup_rooms_flat(
    regular: &RegularBuilder,
    s: &mut BuilderGraphScratch,
    active: &[u8],
    rng: &mut RandomStack,
    setup: &mut SetupRoomsFlat,
) -> Result<(), FlatFallback> {
    for &r in active {
        let m = &mut s.rooms[usize::from(r)];
        m.bounds = [0; 4];
        if m.is_entrance() {
            setup.entrance = Some(r);
        } else if m.is_exit() {
            setup.exit = Some(r);
        } else if flat_is_shop(*m) && flat_max_connections(*m, Direction::All) == 1 {
            setup.shop = Some(r);
        } else if flat_max_connections(*m, Direction::All) > 1 {
            setup.multi_connections.try_push(r)?;
        } else if flat_max_connections(*m, Direction::All) == 1 {
            setup.single_connections.try_push(r)?;
        }
    }
    weight_rooms_flat(&s.rooms, &mut setup.multi_connections)?;
    rng.shuffle_list(setup.multi_connections.as_mut_slice());
    let (mut seen, mut w) = (0_u64, 0_usize);
    let sl = setup.multi_connections.as_mut_slice();
    for r in 0..sl.len() {
        let id = sl[r];
        let bit = 1_u64 << id;
        if (seen & bit) == 0 {
            seen |= bit;
            sl[w] = id;
            w += 1;
        }
    }
    setup.multi_connections.truncate(w);
    rng.shuffle_list(setup.multi_connections.as_mut_slice());
    let jitter = rng
        .chances(&regular.path_length_jitter_chances)
        .map_or(-1, |i| i32::try_from(i).unwrap_or(i32::MAX));
    let mut rem =
        f32_to_i32(setup.multi_connections.len() as f32 * regular.path_length).wrapping_add(jitter);
    let mut taken = 0_usize;
    while rem > 0 && taken < setup.multi_connections.len() {
        let r = setup.multi_connections.as_slice()[taken];
        taken += 1;
        let m = s.rooms[usize::from(r)];
        rem = rem.wrapping_sub(if flat_is_standard(m) {
            flat_size_factor(m)
        } else {
            1
        });
        setup.main_path_rooms.try_push(r)?;
    }
    if taken > 0 {
        setup.multi_connections.drain_prefix(taken);
    }
    Ok(())
}

pub(crate) fn expand_loop_with_tunnels(
    s: &mut BuilderGraphScratch,
    src: &[u8],
    dst: &mut SmallU8Buf<48>,
    deck: &mut [f32],
    defaults: &[f32],
    depth: u32,
    rng: &mut RandomStack,
) -> Result<(), FlatFallback> {
    for &r_u8 in src {
        dst.try_push(r_u8)?;
        let t_cnt = selected_chance_flat(deck, defaults, rng);
        deck[t_cnt] -= 1.0;
        for _ in 0..t_cnt {
            dst.try_push(push_flat_room(s, create_connection_meta_flat(depth, rng))?)?;
        }
    }
    Ok(())
}

#[inline]
pub(crate) fn place_room_auto_flat(
    s: &mut BuilderGraphScratch,
    soa: &CollisionSoa,
    colliding: &mut Vec<u64>,
    previous: usize,
    next: usize,
    angle: f32,
    ent_mask: u64,
    rng: &mut RandomStack,
    edges_overflow: &mut bool,
) -> Result<bool, FlatFallback> {
    let pb = s.rooms[previous].bounds_rect();
    let (_, mw, _, mh) = s.rooms[next].size_limits();
    place_room_flat(
        s,
        soa,
        colliding,
        previous,
        pb,
        room_center_f(pb),
        next,
        mw.max(mh),
        angle,
        ent_mask,
        rng,
        &mut |_, _| {},
        edges_overflow,
    )
}
