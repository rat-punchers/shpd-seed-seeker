//! Lossless flat-vs-legacy fallback runners and multi-attempt retry driver
//! (`build_until_success_flat`) using 4-store `BuilderGraphScratch::reset_for_retry()`.

#![allow(clippy::too_many_arguments)]

use crate::builder_simd::CollisionSoa;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::rng::RandomStack;
use crate::room::{Room, RoomId};

use super::flat_abi::flush_scratch_to_rooms;
use super::flat_core::{flat_is_shop, flat_min_ov};
use super::flat_fig8::figure_eight_build_flat_attempt;
use super::flat_loop::loop_build_flat_attempt;
use super::flat_pool::{FlatAttemptOutcome, FlatPoolGuard, finish_legacy_tail};
use super::{FigureEightBuilder, LoopBuilder, RegularLevelBuilder};

pub(crate) enum BuilderMut<'a> {
    Loop(&'a mut LoopBuilder),
    FigureEight(&'a mut FigureEightBuilder),
}

impl BuilderMut<'_> {
    fn saved_landmark(&self) -> Option<RoomId> {
        match self {
            Self::Loop(_) => None,
            Self::FigureEight(b) => b.landmark_room,
        }
    }

    fn restore_landmark(&mut self, saved: Option<RoomId>) {
        if let Self::FigureEight(b) = self {
            b.landmark_room = saved;
        }
    }

    fn extra_chance(&self) -> f32 {
        match self {
            Self::Loop(b) => b.regular.extra_connection_chance,
            Self::FigureEight(b) => b.regular.extra_connection_chance,
        }
    }

    fn run_flat(
        &mut self,
        scratch: &mut BuilderGraphScratch,
        soa: (&mut CollisionSoa, &mut CollisionSoa, &mut Vec<u64>),
        depth: u32,
        rng: &mut RandomStack,
        hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
        shop_out: &mut Option<u8>,
    ) -> Result<FlatAttemptOutcome, FlatFallback> {
        let (active_soa, loop_soa, colliding) = soa;
        match self {
            Self::Loop(b) => loop_build_flat_attempt(
                b, scratch, active_soa, loop_soa, colliding, depth, rng, hook, shop_out,
            ),
            Self::FigureEight(b) => figure_eight_build_flat_attempt(
                b, scratch, active_soa, colliding, depth, rng, hook, shop_out,
            ),
        }
    }

    fn run_legacy(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        match self {
            Self::Loop(b) => b.build_legacy_with_shop_size_hook(rooms, depth, rng, hook),
            Self::FigureEight(b) => b.build_legacy_with_shop_size_hook(rooms, depth, rng, hook),
        }
    }
}

pub(crate) fn run_single_flat(
    mut builder: BuilderMut<'_>,
    rooms: &mut Vec<Room>,
    depth: u32,
    rng: &mut RandomStack,
    hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> bool {
    let (saved_rng, saved_lm) = (rng.current_generator().state(), builder.saved_landmark());
    let mut guard = FlatPoolGuard::acquire();
    let pool = guard.get_mut();
    if pool.scratch.init_from_rooms(rooms).is_err() {
        drop(guard);
        return builder.run_legacy(rooms, depth, rng, hook);
    }
    let mut shop_out = None;
    let soa = (
        &mut pool.active_soa,
        &mut pool.loop_soa,
        &mut pool.colliding,
    );
    match builder.run_flat(&mut pool.scratch, soa, depth, rng, hook, &mut shop_out) {
        Ok(FlatAttemptOutcome::Built) => {
            flush_scratch_to_rooms(&pool.scratch, rooms);
            true
        }
        Ok(FlatAttemptOutcome::Failed) => {
            if let Some(idx) = shop_out.map(usize::from).filter(|&i| i < rooms.len()) {
                rooms[idx].minimum_dimension_override = flat_min_ov(pool.scratch.rooms[idx]);
            }
            false
        }
        Ok(FlatAttemptOutcome::LegacyTail { active }) => {
            finish_legacy_tail(
                &pool.scratch,
                active.as_slice(),
                rooms,
                builder.extra_chance(),
                rng,
            );
            true
        }
        Err(_) => {
            rng.current_generator().set_state(saved_rng);
            builder.restore_landmark(saved_lm);
            drop(guard);
            builder.run_legacy(rooms, depth, rng, hook)
        }
    }
}

pub(crate) fn run_single_with_scratch(
    mut builder: BuilderMut<'_>,
    scratch: &mut BuilderGraphScratch,
    depth: u32,
    rng: &mut RandomStack,
    hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> Result<bool, FlatFallback> {
    let (saved_rng, saved_lm) = (rng.current_generator().state(), builder.saved_landmark());
    let mut guard = FlatPoolGuard::acquire();
    let pool = guard.get_mut();
    let mut shop_out = None;
    let soa = (
        &mut pool.active_soa,
        &mut pool.loop_soa,
        &mut pool.colliding,
    );
    match builder.run_flat(scratch, soa, depth, rng, hook, &mut shop_out) {
        Ok(FlatAttemptOutcome::Built) => Ok(true),
        Ok(FlatAttemptOutcome::Failed) => Ok(false),
        Ok(FlatAttemptOutcome::LegacyTail { .. }) => {
            Err(FlatFallback::UnsupportedField("nb_len > 16"))
        }
        Err(err) => {
            rng.current_generator().set_state(saved_rng);
            builder.restore_landmark(saved_lm);
            Err(err)
        }
    }
}

/// Runs the full retry loop using 4-store `BuilderGraphScratch::reset_for_retry()`,
/// flushing into `out_rooms` only once on success. Returns `(attempts, stayed_flat)`.
pub(crate) fn build_until_success_flat(
    builder: &mut RegularLevelBuilder,
    initial_rooms: &[Room],
    scratch: &mut BuilderGraphScratch,
    out_rooms: &mut Vec<Room>,
    depth: u32,
    rng: &mut RandomStack,
    hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> (u32, bool) {
    let mut guard = FlatPoolGuard::acquire();
    let pool = guard.get_mut();
    build_until_success_flat_with_soa(
        builder,
        Some(initial_rooms),
        None,
        scratch,
        &mut pool.active_soa,
        &mut pool.loop_soa,
        &mut pool.colliding,
        out_rooms,
        depth,
        rng,
        hook,
    )
}

/// Same as [`build_until_success_flat`], reusing caller-owned SIMD collision
/// buffers with zero TLS `mem::take`. When `initial_rooms` is `None`, `scratch`
/// is already preloaded and `fallback_init` is materialized only on fallback.
pub(crate) fn build_until_success_flat_with_soa(
    builder: &mut RegularLevelBuilder,
    initial_rooms: Option<&[Room]>,
    mut fallback_init: Option<&mut Vec<Room>>,
    scratch: &mut BuilderGraphScratch,
    active_soa: &mut CollisionSoa,
    loop_soa: &mut CollisionSoa,
    colliding: &mut Vec<u64>,
    out_rooms: &mut Vec<Room>,
    depth: u32,
    rng: &mut RandomStack,
    hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> (u32, bool) {
    let mut b = match builder {
        RegularLevelBuilder::Loop(l) => BuilderMut::Loop(l),
        RegularLevelBuilder::FigureEight(f) => BuilderMut::FigureEight(f),
    };
    let mut attempts = 0_u32;
    let mut flat_ok = match initial_rooms {
        Some(src) => scratch.init_from_rooms(src).is_ok(),
        None => true,
    };
    let shop_init = flat_ok
        .then(|| {
            (0..usize::from(scratch.base_room_count))
                .find(|&i| flat_is_shop(scratch.rooms[i]))
                .map(|i| {
                    (
                        i,
                        scratch.rooms[i].kind_cat_flags,
                        scratch.rooms[i].dims_packed,
                    )
                })
        })
        .flatten();
    let mut fallback_ready = false;
    loop {
        attempts = attempts.wrapping_add(1);
        if flat_ok {
            if let Some((i, kcf, dims)) = shop_init {
                scratch.rooms[i].kind_cat_flags = kcf;
                scratch.rooms[i].dims_packed = dims;
            }
            let (saved_rng, saved_lm) = (rng.current_generator().state(), b.saved_landmark());
            let mut shop_out = None;
            let soa = (&mut *active_soa, &mut *loop_soa, &mut *colliding);
            match b.run_flat(scratch, soa, depth, rng, hook, &mut shop_out) {
                Ok(FlatAttemptOutcome::Built) => {
                    flush_scratch_to_rooms(scratch, out_rooms);
                    return (attempts, true);
                }
                Ok(FlatAttemptOutcome::Failed) => continue,
                Ok(FlatAttemptOutcome::LegacyTail { active }) => {
                    let extra = b.extra_chance();
                    finish_legacy_tail(scratch, active.as_slice(), out_rooms, extra, rng);
                    return (attempts, false);
                }
                Err(_) => {
                    rng.current_generator().set_state(saved_rng);
                    b.restore_landmark(saved_lm);
                    flat_ok = false;
                }
            }
        }
        let src: &[Room] = if let Some(s) = initial_rooms {
            s
        } else {
            let buf = fallback_init.as_deref_mut().expect("fallback_init buffer");
            if !fallback_ready {
                if let Some((i, kcf, dims)) = shop_init {
                    scratch.rooms[i].kind_cat_flags = kcf;
                    scratch.rooms[i].dims_packed = dims;
                }
                scratch.reset_for_retry();
                flush_scratch_to_rooms(scratch, buf);
                fallback_ready = true;
            }
            buf.as_slice()
        };
        clone_rooms_cleared(out_rooms, src);
        if b.run_legacy(out_rooms, depth, rng, hook) {
            return (attempts, false);
        }
    }
}

fn clone_rooms_cleared(dst: &mut Vec<Room>, src: &[Room]) {
    let common = dst.len().min(src.len());
    for i in 0..common {
        dst[i].clone_from(&src[i]);
        dst[i].neighbours.clear();
        dst[i].connected.clear();
    }
    dst.truncate(src.len());
    for room in &src[common..] {
        let mut copy = room.clone();
        copy.neighbours.clear();
        copy.connected.clear();
        dst.push(copy);
    }
}
