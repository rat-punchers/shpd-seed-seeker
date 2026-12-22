//! Flat Wall-1 `LoopBuilder` attempt engine over [`crate::flat_scratch::BuilderGraphScratch`].

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use crate::builder_simd::CollisionSoa;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_ROOMS};
use crate::rng::RandomStack;
use crate::room::Room;

use super::flat_branch::{create_branches_flat, place_room_flat};
use super::flat_core::{
    SmallU8Buf, create_connection_meta_flat, push_flat_room, set_position_flat, set_size_flat,
};
use super::flat_graph::{connect_rooms_flat, entrance_mask_flat};
use super::flat_pool::{
    FlatAttemptOutcome, angle_between_flat, can_fit_branches_after_shop, expand_loop_with_tunnels,
    finish_flat_phase4, loop_center_flat, place_room_auto_flat, setup_rooms_flat,
};
use super::flat_post::{SetupRoomsFlat, weight_rooms_flat};
use super::{FigureEightBuilder, LoopBuilder, room_center_f};

pub(crate) struct HalfCtx<'a> {
    pub(crate) s: &'a mut BuilderGraphScratch,
    pub(crate) active: &'a mut SmallU8Buf<48>,
    pub(crate) soa: &'a mut CollisionSoa,
    pub(crate) colliding: &'a mut Vec<u64>,
    pub(crate) ent_mask: u64,
    pub(crate) edges_overflow: &'a mut bool,
}

pub(crate) fn build_loop_half(
    builder: &FigureEightBuilder,
    c: &mut HalfCtx<'_>,
    loop_buf: &mut SmallU8Buf<48>,
    landmark: usize,
    initial_len: usize,
    start_angle: f32,
    depth: u32,
    rng: &mut RandomStack,
) -> Result<bool, FlatFallback> {
    let mut prev = landmark;
    let len = loop_buf.len();
    for idx in 1..len {
        let r_u8 = loop_buf.as_slice()[idx];
        let room = usize::from(r_u8);
        let target = start_angle + builder.target_angle(idx as f32 / len as f32);
        if !place_room_auto_flat(
            c.s,
            c.soa,
            c.colliding,
            prev,
            room,
            target,
            c.ent_mask,
            rng,
            c.edges_overflow,
        )? {
            return Ok(false);
        }
        prev = room;
        if room < initial_len {
            c.soa.set(room, c.s.rooms[room].bounds_rect());
        } else {
            c.active.try_push(r_u8)?;
            c.soa.push(c.s.rooms[room].bounds_rect());
        }
    }
    while !connect_rooms_flat(c.s, prev, landmark, c.ent_mask, rng, c.edges_overflow)? {
        let t_u8 = push_flat_room(c.s, create_connection_meta_flat(depth, rng))?;
        let t = usize::from(t_u8);
        let target = angle_between_flat(c.s, prev, landmark);
        if !place_room_auto_flat(
            c.s,
            c.soa,
            c.colliding,
            prev,
            t,
            target,
            c.ent_mask,
            rng,
            c.edges_overflow,
        )? {
            return Ok(false);
        }
        loop_buf.try_push(t_u8)?;
        c.active.try_push(t_u8)?;
        c.soa.push(c.s.rooms[t].bounds_rect());
        prev = t;
    }
    Ok(true)
}

pub(crate) fn loop_build_flat_attempt(
    builder: &mut LoopBuilder,
    s: &mut BuilderGraphScratch,
    active_soa: &mut CollisionSoa,
    loop_soa: &mut CollisionSoa,
    colliding: &mut Vec<u64>,
    depth: u32,
    rng: &mut RandomStack,
    shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    shop_out: &mut Option<u8>,
) -> Result<FlatAttemptOutcome, FlatFallback> {
    if builder.regular.path_tunnel_chances.len() > 16 {
        return Err(FlatFallback::UnsupportedField("path_tunnel_chances > 16"));
    }
    s.reset_for_retry();
    let initial_len = usize::from(s.base_room_count);
    let mut active = SmallU8Buf::<48>::new();
    for i in 0..initial_len {
        active.try_push(i as u8)?;
    }
    let mut setup = SetupRoomsFlat::new();
    setup_rooms_flat(&builder.regular, s, active.as_slice(), rng, &mut setup)?;
    *shop_out = setup.shop;
    let Some(entrance_u8) = setup.entrance else {
        return Ok(FlatAttemptOutcome::Failed);
    };
    let entrance = usize::from(entrance_u8);
    let ent_mask = entrance_mask_flat(s);
    let mut edges_overflow = false;
    set_size_flat(&mut s.rooms[entrance], rng);
    set_position_flat(&mut s.rooms[entrance], 0, 0);
    let start_angle = rng.float_between(0.0, 360.0);
    setup.main_path_rooms.insert(0, entrance_u8)?;
    if let Some(exit) = setup.exit {
        setup
            .main_path_rooms
            .insert(setup.main_path_rooms.len().div_ceil(2), exit)?;
    }
    let mut loop_rooms = SmallU8Buf::<48>::new();
    let mut deck_buf = [0.0_f32; 16];
    let deck = &mut deck_buf[..builder.regular.path_tunnel_chances.len()];
    deck.copy_from_slice(&builder.regular.path_tunnel_chances);
    expand_loop_with_tunnels(
        s,
        setup.main_path_rooms.as_slice(),
        &mut loop_rooms,
        deck,
        &builder.regular.path_tunnel_chances,
        depth,
        rng,
    )?;
    active_soa.fill_from_iter(
        active
            .as_slice()
            .iter()
            .map(|&id| s.rooms[usize::from(id)].bounds_rect()),
    );
    let mut prev = entrance;
    let loop_len = loop_rooms.len();
    for idx in 1..loop_len {
        let r_u8 = loop_rooms.as_slice()[idx];
        let room = usize::from(r_u8);
        let target = start_angle + builder.target_angle(idx as f32 / loop_len as f32);
        if !place_room_auto_flat(
            s,
            active_soa,
            colliding,
            prev,
            room,
            target,
            ent_mask,
            rng,
            &mut edges_overflow,
        )? {
            return Ok(FlatAttemptOutcome::Failed);
        }
        prev = room;
        if room < initial_len {
            active_soa.set(room, s.rooms[room].bounds_rect());
        } else {
            active.try_push(r_u8)?;
            active_soa.push(s.rooms[room].bounds_rect());
        }
    }
    let mut loop_soa_ready = false;
    while !connect_rooms_flat(s, prev, entrance, ent_mask, rng, &mut edges_overflow)? {
        if !loop_soa_ready {
            loop_soa.fill_from_iter(
                loop_rooms
                    .as_slice()
                    .iter()
                    .map(|&id| s.rooms[usize::from(id)].bounds_rect()),
            );
            loop_soa_ready = true;
        }
        let t_u8 = push_flat_room(s, create_connection_meta_flat(depth, rng))?;
        let t = usize::from(t_u8);
        let target = angle_between_flat(s, prev, entrance);
        if !place_room_auto_flat(
            s,
            loop_soa,
            colliding,
            prev,
            t,
            target,
            ent_mask,
            rng,
            &mut edges_overflow,
        )? {
            return Ok(FlatAttemptOutcome::Failed);
        }
        loop_rooms.try_push(t_u8)?;
        active.try_push(t_u8)?;
        let bounds = s.rooms[t].bounds_rect();
        loop_soa.push(bounds);
        active_soa.push(bounds);
        prev = t;
    }
    if let Some(shop_u8) = setup.shop {
        if !can_fit_branches_after_shop(s, &setup, &builder.regular.branch_tunnel_chances) {
            return Err(FlatFallback::RoomCapExceeded(MAX_FLAT_ROOMS + 1));
        }
        let shop = usize::from(shop_u8);
        if !loop_soa_ready {
            loop_soa.fill_from_iter(
                loop_rooms
                    .as_slice()
                    .iter()
                    .map(|&id| s.rooms[usize::from(id)].bounds_rect()),
            );
        }
        let ent_b = s.rooms[entrance].bounds_rect();
        let ent_c = room_center_f(ent_b);
        let (_, mw, _, mh) = s.rooms[shop].size_limits();
        let mut tries = 10;
        let placed = loop {
            let target = rng.float_bound(360.0);
            let ok = place_room_flat(
                s,
                loop_soa,
                colliding,
                entrance,
                ent_b,
                ent_c,
                shop,
                mw.max(mh),
                target,
                ent_mask,
                rng,
                shop_size_hook,
                &mut edges_overflow,
            )?;
            tries -= 1;
            if ok || tries < 0 {
                break ok;
            }
        };
        if !placed {
            return Ok(FlatAttemptOutcome::Failed);
        }
        active_soa.set(shop, s.rooms[shop].bounds_rect());
    }
    let center = loop_center_flat(s, loop_rooms.as_slice());
    builder.loop_center = Some(center);
    let mut branchable = SmallU8Buf::<512>::new();
    branchable.extend_from_slice(loop_rooms.as_slice())?;
    let mut to_branch = SmallU8Buf::<48>::new();
    to_branch.extend_from_slice(setup.multi_connections.as_slice())?;
    to_branch.extend_from_slice(setup.single_connections.as_slice())?;
    weight_rooms_flat(&s.rooms, &mut branchable)?;
    if !create_branches_flat(
        s,
        &mut active,
        active_soa,
        colliding,
        &mut branchable,
        to_branch.as_slice(),
        &builder.regular.branch_tunnel_chances,
        depth,
        ent_mask,
        rng,
        &mut edges_overflow,
        move |_| Some(center),
    )? {
        return Ok(FlatAttemptOutcome::Failed);
    }
    finish_flat_phase4(
        s,
        &active,
        builder.regular.extra_connection_chance,
        ent_mask,
        rng,
        &mut edges_overflow,
    )
}
