//! Flat Wall-1 `FigureEightBuilder` attempt engine over
//! [`crate::flat_scratch::BuilderGraphScratch`].

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use crate::builder_simd::CollisionSoa;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_ROOMS};
use crate::rng::RandomStack;
use crate::room::{Direction, Room};

use super::flat_branch::{create_branches_flat, place_room_flat};
use super::flat_core::{SmallU8Buf, set_position_flat, set_size_flat};
use super::flat_graph::{entrance_mask_flat, flat_max_connections};
use super::flat_loop::{HalfCtx, build_loop_half};
use super::flat_pool::{
    FlatAttemptOutcome, can_fit_branches_after_shop, expand_loop_with_tunnels, finish_flat_phase4,
    loop_center_flat, setup_rooms_flat,
};
use super::flat_post::{SetupRoomsFlat, weight_rooms_flat};
use super::{FigureEightBuilder, room_center_f};

fn pick_landmark(
    builder: &mut FigureEightBuilder,
    s: &BuilderGraphScratch,
    setup: &mut SetupRoomsFlat,
) -> Result<Option<usize>, FlatFallback> {
    if builder.landmark_room.is_none() {
        for &r_u8 in setup.main_path_rooms.as_slice() {
            let r = usize::from(r_u8);
            let (mw, _, mh, _) = s.rooms[r].size_limits();
            let replace = builder.landmark_room.is_none_or(|lm| {
                let (lmw, _, lmh, _) = s.rooms[lm].size_limits();
                lmw.wrapping_mul(lmh) < mw.wrapping_mul(mh)
            });
            if flat_max_connections(s.rooms[r], Direction::All) >= 4 && replace {
                builder.landmark_room = Some(r);
            }
        }
        if !setup.multi_connections.is_empty() {
            let first = setup.multi_connections.remove(0);
            setup.main_path_rooms.try_push(first)?;
        }
    }
    let Some(lm) = builder.landmark_room else {
        return Ok(None);
    };
    if lm >= usize::from(s.room_count) {
        return Err(FlatFallback::RoomCapExceeded(lm + 1));
    }
    Ok(Some(lm))
}

pub(crate) fn figure_eight_build_flat_attempt(
    builder: &mut FigureEightBuilder,
    s: &mut BuilderGraphScratch,
    active_soa: &mut CollisionSoa,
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
    let Some(landmark) = pick_landmark(builder, s, &mut setup)? else {
        return Ok(FlatAttemptOutcome::Failed);
    };
    let landmark_u8 = landmark as u8;
    setup.main_path_rooms.remove_first(landmark_u8);
    setup.multi_connections.remove_first(landmark_u8);
    let mut start_angle = rng.float_between(0.0, 360.0);
    let mut on_first = setup.main_path_rooms.len() / 2;
    if setup.main_path_rooms.len() % 2 == 1 {
        on_first += usize::try_from(rng.int_bound(2)).unwrap_or(0);
    }
    let mut deck_buf = [0.0_f32; 16];
    let deck = &mut deck_buf[..builder.regular.path_tunnel_chances.len()];
    deck.copy_from_slice(&builder.regular.path_tunnel_chances);
    let mut first_temp = SmallU8Buf::<48>::new();
    first_temp.try_push(landmark_u8)?;
    first_temp.extend_from_slice(&setup.main_path_rooms.as_slice()[..on_first])?;
    first_temp.insert(first_temp.len().div_ceil(2), entrance_u8)?;
    let mut first_loop = SmallU8Buf::<48>::new();
    expand_loop_with_tunnels(
        s,
        first_temp.as_slice(),
        &mut first_loop,
        deck,
        &builder.regular.path_tunnel_chances,
        depth,
        rng,
    )?;
    let mut second_temp = SmallU8Buf::<48>::new();
    second_temp.try_push(landmark_u8)?;
    second_temp.extend_from_slice(&setup.main_path_rooms.as_slice()[on_first..])?;
    if let Some(exit) = setup.exit {
        second_temp.insert(second_temp.len().div_ceil(2), exit)?;
    }
    let mut second_loop = SmallU8Buf::<48>::new();
    expand_loop_with_tunnels(
        s,
        second_temp.as_slice(),
        &mut second_loop,
        deck,
        &builder.regular.path_tunnel_chances,
        depth,
        rng,
    )?;
    set_size_flat(&mut s.rooms[landmark], rng);
    set_position_flat(&mut s.rooms[landmark], 0, 0);
    active_soa.fill_from_iter(
        active
            .as_slice()
            .iter()
            .map(|&id| s.rooms[usize::from(id)].bounds_rect()),
    );
    let mut edges_overflow = false;
    {
        let mut hc = HalfCtx {
            s,
            active: &mut active,
            soa: active_soa,
            colliding,
            ent_mask,
            edges_overflow: &mut edges_overflow,
        };
        if !build_loop_half(
            builder,
            &mut hc,
            &mut first_loop,
            landmark,
            initial_len,
            start_angle,
            depth,
            rng,
        )? {
            return Ok(FlatAttemptOutcome::Failed);
        }
        start_angle += 180.0;
        if !build_loop_half(
            builder,
            &mut hc,
            &mut second_loop,
            landmark,
            initial_len,
            start_angle,
            depth,
            rng,
        )? {
            return Ok(FlatAttemptOutcome::Failed);
        }
    }
    if let Some(shop_u8) = setup.shop {
        if !can_fit_branches_after_shop(s, &setup, &builder.regular.branch_tunnel_chances) {
            return Err(FlatFallback::RoomCapExceeded(MAX_FLAT_ROOMS + 1));
        }
        let shop = usize::from(shop_u8);
        let ent_b = s.rooms[entrance].bounds_rect();
        let ent_c = room_center_f(ent_b);
        let (_, mw, _, mh) = s.rooms[shop].size_limits();
        let mut tries = 10;
        let placed = loop {
            let target = rng.float_bound(360.0);
            let ok = place_room_flat(
                s,
                active_soa,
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
            active_soa.set(shop, s.rooms[shop].bounds_rect());
            tries -= 1;
            if ok || tries < 0 {
                break ok;
            }
        };
        if !placed {
            return Ok(FlatAttemptOutcome::Failed);
        }
    }
    let first_c = loop_center_flat(s, first_loop.as_slice());
    let second_c = loop_center_flat(s, second_loop.as_slice());
    builder.first_loop_center = Some(first_c);
    builder.second_loop_center = Some(second_c);
    let mut branchable = SmallU8Buf::<512>::new();
    branchable.extend_from_slice(first_loop.as_slice())?;
    branchable.extend_from_slice(second_loop.as_slice())?;
    branchable.remove_first(landmark_u8);
    let mut to_branch = SmallU8Buf::<48>::new();
    to_branch.extend_from_slice(setup.multi_connections.as_slice())?;
    to_branch.extend_from_slice(setup.single_connections.as_slice())?;
    weight_rooms_flat(&s.rooms, &mut branchable)?;
    let first_mask = first_loop
        .as_slice()
        .iter()
        .fold(0_u64, |m, &id| m | (1_u64 << id));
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
        move |r| {
            Some(if (first_mask >> r) & 1 != 0 {
                first_c
            } else {
                second_c
            })
        },
    )? {
        return Ok(FlatAttemptOutcome::Failed);
    }
    builder.first_loop.clear();
    builder
        .first_loop
        .extend(first_loop.as_slice().iter().map(|&id| usize::from(id)));
    builder.second_loop.clear();
    builder
        .second_loop
        .extend(second_loop.as_slice().iter().map(|&id| usize::from(id)));
    finish_flat_phase4(
        s,
        &active,
        builder.regular.extra_connection_chance,
        ent_mask,
        rng,
        &mut edges_overflow,
    )
}
