//! Exact room-placement builders used by v3.3.8 regular Sewer levels.
//!
//! This is a direct, draw-for-draw port of `Builder`, `RegularBuilder`,
//! `LoopBuilder`, and `FigureEightBuilder`.  Java's room list contains object
//! identities and can hold not-yet-positioned initial rooms. During a build we
//! therefore keep an explicit `active` list of [`RoomId`] values. Newly
//! allocated tunnel rooms only enter that list at the same point Java calls
//! `rooms.add`, and successful builds are compacted back into exact Java list
//! order before being returned.

// These routines deliberately retain the shape, sentinel comparisons, and
// integer formulas of their Java sources so operation and RNG ordering remain
// auditable against upstream.
#![allow(
    clippy::float_cmp,
    clippy::manual_div_ceil,
    clippy::manual_range_contains,
    clippy::missing_panics_doc,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use std::borrow::Cow;

use crate::builder_simd::{
    CollisionSoa, FILTER_OUT_SLACK, MAX_EXACTLY_ORDERED_SQUARE,
    filter_and_distance_keys_half_space_soa, filter_and_distance_keys_soa, sort_collision_keys,
};
use crate::flat_abi::FlatBuilderGraph;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::geometry::{Point, Rect};
use crate::java_math::{f32_to_i32, round_f32, round_f64};
use crate::rng::{JUMP_32, LCG_MASK, RandomStack};
use crate::room::{
    ConnectionRoomKind, Direction, Room, RoomId, add_neighbour, clear_all_connections,
    clear_connections, connect_rooms, create_connection_room,
};

#[path = "flat_builder_abi.rs"]
pub(crate) mod flat_abi;
#[cfg(test)]
#[path = "flat_builder_abi_tests.rs"]
mod flat_abi_tests;
#[path = "flat_builder_branch.rs"]
pub(crate) mod flat_branch;
#[path = "flat_builder_core.rs"]
pub(crate) mod flat_core;
#[path = "flat_builder_driver.rs"]
pub(crate) mod flat_driver;
#[path = "flat_builder_fig8.rs"]
pub(crate) mod flat_fig8;
#[path = "flat_builder_graph.rs"]
pub(crate) mod flat_graph;
#[path = "flat_builder_loop.rs"]
pub(crate) mod flat_loop;
#[path = "flat_builder_pool.rs"]
pub(crate) mod flat_pool;
#[path = "flat_builder_post.rs"]
pub(crate) mod flat_post;
#[cfg(test)]
#[path = "flat_builder_tests.rs"]
mod flat_tests;

pub use flat_abi::{
    BUILDER_KIND_FIGURE_EIGHT, BUILDER_KIND_LOOP, GRAPH_STATUS_BUILD_FAILED,
    GRAPH_STATUS_NEEDS_CPU_FALLBACK, GRAPH_STATUS_OK, export_flat_builder_graph,
    export_flat_builder_graph_from_rooms, flush_scratch_to_rooms, rooms_from_flat_builder_graph,
};
pub use flat_post::build_distance_map_flat;

const ANGLE_FACTOR: f64 = 180.0 / std::f64::consts::PI;
const DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0;

const DEFAULT_PATH_LENGTH_JITTER: &[f32] = &[0.0, 0.0, 0.0, 1.0];
const DEFAULT_PATH_TUNNEL: &[f32] = &[2.0, 2.0, 1.0];
const DEFAULT_BRANCH_TUNNEL: &[f32] = &[1.0, 1.0, 0.0];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PointF {
    x: f32,
    y: f32,
}

impl PointF {
    const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Shared parameters and branch logic from Java's abstract `RegularBuilder`.
#[derive(Clone, Debug, PartialEq)]
pub struct RegularBuilder {
    pub path_variance: f32,
    pub path_length: f32,
    pub path_length_jitter_chances: Cow<'static, [f32]>,
    pub path_tunnel_chances: Cow<'static, [f32]>,
    pub branch_tunnel_chances: Cow<'static, [f32]>,
    pub extra_connection_chance: f32,
}

impl Default for RegularBuilder {
    fn default() -> Self {
        Self {
            path_variance: 45.0,
            path_length: 0.25,
            path_length_jitter_chances: Cow::Borrowed(DEFAULT_PATH_LENGTH_JITTER),
            path_tunnel_chances: Cow::Borrowed(DEFAULT_PATH_TUNNEL),
            branch_tunnel_chances: Cow::Borrowed(DEFAULT_BRANCH_TUNNEL),
            extra_connection_chance: 0.30,
        }
    }
}

impl RegularBuilder {
    #[must_use]
    pub fn set_path_variance(mut self, variance: f32) -> Self {
        self.path_variance = variance;
        self
    }

    #[must_use]
    pub fn set_path_length(mut self, length: f32, jitter: &[f32]) -> Self {
        self.path_length = length;
        self.path_length_jitter_chances = Cow::Owned(jitter.to_vec());
        self
    }

    #[must_use]
    pub fn set_tunnel_length(mut self, path: &[f32], branch: &[f32]) -> Self {
        self.path_tunnel_chances = Cow::Owned(path.to_vec());
        self.branch_tunnel_chances = Cow::Owned(branch.to_vec());
        self
    }

    #[must_use]
    pub fn set_extra_connection_chance(mut self, chance: f32) -> Self {
        self.extra_connection_chance = chance;
        self
    }

    fn setup_rooms_into(
        &self,
        rooms: &mut [Room],
        active: &[RoomId],
        rng: &mut RandomStack,
        setup: &mut SetupRooms,
    ) {
        setup.clear();
        for &room in active {
            rooms[room].set_empty();
        }

        for &room in active {
            if rooms[room].is_entrance() {
                setup.entrance = Some(room);
            } else if rooms[room].is_exit() {
                setup.exit = Some(room);
            } else if rooms[room].is_shop() && rooms[room].max_connections(Direction::All) == 1 {
                setup.shop = Some(room);
            } else if rooms[room].max_connections(Direction::All) > 1 {
                setup.multi_connections.push(room);
            } else if rooms[room].max_connections(Direction::All) == 1 {
                setup.single_connections.push(room);
            }
        }

        weight_rooms(rooms, &mut setup.multi_connections);
        rng.shuffle_list(&mut setup.multi_connections);
        deduplicate_in_place(&mut setup.multi_connections);
        rng.shuffle_list(&mut setup.multi_connections);

        #[allow(clippy::cast_precision_loss)]
        let multi_count = setup.multi_connections.len() as f32;
        let jitter = rng
            .chances(&self.path_length_jitter_chances)
            .map_or(-1, |index| i32::try_from(index).unwrap_or(i32::MAX));
        let mut rooms_on_main_path =
            f32_to_i32(multi_count * self.path_length).wrapping_add(jitter);

        let mut taken = 0_usize;
        while rooms_on_main_path > 0 && taken < setup.multi_connections.len() {
            let room = setup.multi_connections[taken];
            taken += 1;
            if rooms[room].is_standard() {
                rooms_on_main_path = rooms_on_main_path.wrapping_sub(rooms[room].size_factor());
            } else {
                rooms_on_main_path = rooms_on_main_path.wrapping_sub(1);
            }
            setup.main_path_rooms.push(room);
        }
        if taken > 0 {
            setup.multi_connections.drain(..taken);
        }
    }
}

#[derive(Debug, Default)]
struct SetupRooms {
    entrance: Option<RoomId>,
    exit: Option<RoomId>,
    shop: Option<RoomId>,
    main_path_rooms: Vec<RoomId>,
    multi_connections: Vec<RoomId>,
    single_connections: Vec<RoomId>,
}

impl SetupRooms {
    fn clear(&mut self) {
        self.entrance = None;
        self.exit = None;
        self.shop = None;
        self.main_path_rooms.clear();
        self.multi_connections.clear();
        self.single_connections.clear();
    }
}

#[derive(Default)]
struct BuilderScratch {
    active: Vec<RoomId>,
    active_soa: CollisionSoa,
    loop_soa: CollisionSoa,
    colliding: Vec<u64>,
    setup: SetupRooms,
    loop_rooms: Vec<RoomId>,
    tunnel_deck: Vec<f32>,
    branchable: Vec<RoomId>,
    rooms_to_branch: Vec<RoomId>,
    chance_deck: Vec<f32>,
    connecting_this_branch: Vec<RoomId>,
    rooms_to_loop: Vec<RoomId>,
    first_temp: Vec<RoomId>,
    second_temp: Vec<RoomId>,
    remap: Vec<usize>,
}

struct ScratchGuard(BuilderScratch);

impl ScratchGuard {
    fn acquire() -> Self {
        BUILDER_SCRATCH.with(|cell| Self(cell.take()))
    }
}

impl Drop for ScratchGuard {
    fn drop(&mut self) {
        let scratch = std::mem::take(&mut self.0);
        BUILDER_SCRATCH.with(|cell| cell.set(scratch));
    }
}

thread_local! {
    static BUILDER_SCRATCH: std::cell::Cell<BuilderScratch> =
        const { std::cell::Cell::new(BuilderScratch {
            active: Vec::new(),
            active_soa: CollisionSoa::new(),
            loop_soa: CollisionSoa::new(),
            colliding: Vec::new(),
            setup: SetupRooms {
                entrance: None,
                exit: None,
                shop: None,
                main_path_rooms: Vec::new(),
                multi_connections: Vec::new(),
                single_connections: Vec::new(),
            },
            loop_rooms: Vec::new(),
            tunnel_deck: Vec::new(),
            branchable: Vec::new(),
            rooms_to_branch: Vec::new(),
            chance_deck: Vec::new(),
            connecting_this_branch: Vec::new(),
            rooms_to_loop: Vec::new(),
            first_temp: Vec::new(),
            second_temp: Vec::new(),
            remap: Vec::new(),
        }) };
}

/// Common interface for concrete regular builders.
pub trait Builder {
    /// Positions and connects `rooms`, returning `false` exactly where the
    /// Java builder returns `null`. Callers retry with the same already-drawn
    /// initial room objects and the continuing RNG stream.
    fn build_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool;

    /// Builds without a dynamic shop-content owner. This is exact for floors
    /// without a shop and remains the convenient entry point for isolated
    /// builder tests.
    fn build(&mut self, rooms: &mut Vec<Room>, depth: u32, rng: &mut RandomStack) -> bool {
        self.build_with_shop_size_hook(rooms, depth, rng, &mut |_, _| {})
    }
}

/// `Builder.findNeighbours` over an explicit Java room-list order.
pub fn find_neighbours(rooms: &mut [Room], order: &[RoomId]) {
    #[cfg(target_arch = "x86_64")]
    if crate::builder_simd_x86::try_find_neighbours_x86(rooms, order) {
        return;
    }
    #[cfg(target_arch = "aarch64")]
    if crate::builder_neighbours_neon::try_find_neighbours_neon(rooms, order) {
        return;
    }
    for first_index in 0..order.len().saturating_sub(1) {
        let first = order[first_index];
        let a = rooms[first].bounds;
        for &second in &order[first_index + 1..] {
            let b = rooms[second].bounds;
            if a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom {
                let il = a.left.max(b.left);
                let ir = a.right.min(b.right);
                let it = a.top.max(b.top);
                let ib = a.bottom.min(b.bottom);
                if (il == ir && ib.wrapping_sub(it) >= 2) || (it == ib && ir.wrapping_sub(il) >= 2)
                {
                    add_neighbour(rooms, first, second);
                }
            }
        }
    }
}

/// `Builder.findFreeSpace`. Since v4.0.0 the closest-collision scan resets
/// `inside` and the `curDiff` point for every room and ranks rooms by the
/// Euclidean `Point.length()` of that point in `float` arithmetic.
pub fn find_free_space(
    start: Point,
    rooms: &[Room],
    collision: &[RoomId],
    max_size: i32,
    rng: &mut RandomStack,
) -> Rect {
    find_free_space_inner(start, rooms, CollisionBounds::Ids(collision), max_size, rng)
}

/// The collision list of one `findFreeSpace` call: either Java's room-id list
/// resolved through the room table on the fly, or a dense pre-copied bounds
/// snapshot when the caller retries several placements against an unchanged
/// list.
#[derive(Clone, Copy)]
enum CollisionBounds<'a> {
    Ids(&'a [RoomId]),
    #[cfg(test)]
    Rects(&'a [Rect]),
}

impl CollisionBounds<'_> {
    fn len(self) -> usize {
        match self {
            Self::Ids(ids) => ids.len(),
            #[cfg(test)]
            Self::Rects(rects) => rects.len(),
        }
    }
}

fn find_free_space_inner(
    start: Point,
    rooms: &[Room],
    collision: CollisionBounds<'_>,
    max_size: i32,
    rng: &mut RandomStack,
) -> Rect {
    let space = Rect::new(
        start.x.wrapping_sub(max_size),
        start.y.wrapping_sub(max_size),
        start.x.wrapping_add(max_size),
        start.y.wrapping_add(max_size),
    );
    // Copying the rectangles up front lets ordering and clipping use a dense
    // array instead of striding through the much larger `Room` structs.
    // Only rectangles that
    // intersect the initial `space` are kept: every effect a rectangle has in
    // any pass — the `curDiff` sum, the `inside` flag, closest-collision
    // tracking, and the tie-break draw — is gated on intersecting the current
    // `space`, and `space` only shrinks, so rectangles outside the initial
    // window can never contribute. Empty bounds never intersect anything, so
    // this subsumes the non-empty filter Java's per-pass retests imply. This
    // function runs thousands of times per generated seed, so the copy lives
    // in a per-thread buffer that is allocated once and reused, rather than
    // in per-call stack or heap storage.
    COLLIDING_SCRATCH.with(|scratch| {
        let mut colliding = scratch.borrow_mut();
        // Grow-only: the surviving prefix is fully overwritten below, so
        // stale entries past it never get read.
        if colliding.len() < collision.len() {
            colliding.resize(collision.len(), Collision::default());
        }
        let kept = match collision {
            // Native searches benefit from skipping the unplaced rooms.
            // WASM keeps the predicated loop, which benchmarks faster there.
            CollisionBounds::Ids(ids) => {
                filter_collisions::<{ cfg!(not(target_arch = "wasm32")) }>(
                    ids.iter().map(|&room| rooms[room].bounds),
                    space,
                    &mut colliding,
                )
            }
            #[cfg(test)]
            CollisionBounds::Rects(rects) => {
                filter_collisions::<false>(rects.iter().copied(), space, &mut colliding)
            }
        };
        free_space_from_collisions(start, &mut colliding[..kept], space, rng)
    })
}

/// Predicated compaction of the rectangles intersecting `space` into the
/// scratch prefix. Which rectangles intersect is data-dependent, so the loop
/// uses an unconditional store and a conditional length bump rather than a
/// branch per rectangle.
fn filter_collisions<const SKIP_EMPTY: bool>(
    bounds_iter: impl Iterator<Item = Rect>,
    space: Rect,
    out: &mut [Collision],
) -> usize {
    let mut kept = 0_usize;
    let space_nonempty = !space.is_empty();
    for bounds in bounds_iter {
        // Initial room lists retain unplaced rooms across placement retries.
        // Empty bounds cannot intersect, so skip their predicate and copy.
        if SKIP_EMPTY && bounds.is_empty() {
            continue;
        }
        #[allow(clippy::needless_bitwise_bool)]
        let intersects = if SKIP_EMPTY {
            // The earlier check proves these bounds are nonempty. Together
            // with a nonempty window, cross-edge comparisons are sufficient.
            space_nonempty
                & (bounds.left < space.right)
                & (space.left < bounds.right)
                & (bounds.top < space.bottom)
                & (space.top < bounds.bottom)
        } else {
            (space.left.max(bounds.left) < space.right.min(bounds.right))
                & (space.top.max(bounds.top) < space.bottom.min(bounds.bottom))
        };
        out[kept].bounds = bounds;
        kept += usize::from(intersects);
    }
    kept
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Collision {
    bounds: Rect,
    distance: i32,
}

#[inline]
fn sort_collisions(colliding: &mut [Collision]) {
    if colliding.len() <= 32 {
        for i in 1..colliding.len() {
            let key = colliding[i];
            let mut j = i;
            while j > 0 && colliding[j - 1].distance > key.distance {
                colliding[j] = colliding[j - 1];
                j -= 1;
            }
            colliding[j] = key;
        }
    } else {
        colliding.sort_by_key(|collision| collision.distance);
    }
}

thread_local! {
    static COLLIDING_SCRATCH: std::cell::RefCell<Vec<Collision>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn find_free_space_soa(
    start: Point,
    soa: &CollisionSoa,
    max_size: i32,
    rng: &mut RandomStack,
    colliding: &mut Vec<u64>,
) -> Rect {
    let space = Rect::new(
        start.x.wrapping_sub(max_size),
        start.y.wrapping_sub(max_size),
        start.x.wrapping_add(max_size),
        start.y.wrapping_add(max_size),
    );
    let needed = soa.len() + FILTER_OUT_SLACK;
    if colliding.len() < needed {
        colliding.resize(needed, 0);
    }
    let buf = &mut colliding[..needed];
    let Some(kept) = filter_and_distance_keys_soa(soa, start, space, buf) else {
        return Rect::new(start.x, start.y, start.x, start.y);
    };
    clip_free_space_from_keys(start, soa, &mut buf[..kept], space, rng)
}

#[inline]
fn find_free_space_soa_dir(
    start: Point,
    soa: &CollisionSoa,
    max_size: i32,
    dir: Direction,
    rng: &mut RandomStack,
    colliding: &mut Vec<u64>,
) -> Rect {
    let space = Rect::new(
        start.x.wrapping_sub(max_size),
        start.y.wrapping_sub(max_size),
        start.x.wrapping_add(max_size),
        start.y.wrapping_add(max_size),
    );
    let needed = soa.len() + FILTER_OUT_SLACK;
    if colliding.len() < needed {
        colliding.resize(needed, 0);
    }
    let buf = &mut colliding[..needed];
    let (kept, effective_space) = if max_size > 0
        && max_size <= 1024
        && start.x.unsigned_abs() < (1 << 20)
        && start.y.unsigned_abs() < (1 << 20)
    {
        let Some(res) = filter_and_distance_keys_half_space_soa(soa, start, space, dir, buf) else {
            return Rect::new(start.x, start.y, start.x, start.y);
        };
        res
    } else {
        let Some(kept) = filter_and_distance_keys_soa(soa, start, space, buf) else {
            return Rect::new(start.x, start.y, start.x, start.y);
        };
        (kept, space)
    };
    clip_free_space_from_keys(start, soa, &mut buf[..kept], effective_space, rng)
}

#[allow(clippy::cast_possible_truncation)]
fn clip_free_space_from_keys(
    start: Point,
    soa: &CollisionSoa,
    keys: &mut [u64],
    mut space: Rect,
    rng: &mut RandomStack,
) -> Rect {
    if keys.is_empty() {
        return space;
    }
    sort_collision_keys(keys);
    let rects = soa.rects();
    for &key in keys.iter() {
        let bounds = rects[(key as usize) & 0xFFFF];
        if space.left >= bounds.right
            || space.right <= bounds.left
            || space.top >= bounds.bottom
            || space.bottom <= bounds.top
        {
            continue;
        }
        let mut width_difference = i32::MAX;
        if bounds.left >= start.x {
            width_difference = space
                .right
                .wrapping_sub(bounds.left)
                .wrapping_mul(space.height().wrapping_add(1));
        } else if bounds.right <= start.x {
            width_difference = bounds
                .right
                .wrapping_sub(space.left)
                .wrapping_mul(space.height().wrapping_add(1));
        }

        let mut height_difference = i32::MAX;
        if bounds.top >= start.y {
            height_difference = space
                .bottom
                .wrapping_sub(bounds.top)
                .wrapping_mul(space.width().wrapping_add(1));
        } else if bounds.bottom <= start.y {
            height_difference = bounds
                .bottom
                .wrapping_sub(space.top)
                .wrapping_mul(space.width().wrapping_add(1));
        }

        let reduce_width = width_difference < height_difference
            || (width_difference == height_difference && rng.int_bound(2) == 0);
        if reduce_width {
            if bounds.left >= start.x && bounds.left < space.right {
                space.right = bounds.left;
            }
            if bounds.right <= start.x && bounds.right > space.left {
                space.left = bounds.right;
            }
        } else {
            if bounds.top >= start.y && bounds.top < space.bottom {
                space.bottom = bounds.top;
            }
            if bounds.bottom <= start.y && bounds.bottom > space.top {
                space.top = bounds.bottom;
            }
        }
        if space.left >= space.right || space.top >= space.bottom {
            break;
        }
    }
    space
}

fn free_space_from_collisions(
    start: Point,
    colliding: &mut [Collision],
    mut space: Rect,
    rng: &mut RandomStack,
) -> Rect {
    // Distance and containment depend only on the fixed start and rectangle,
    // not on the shrinking free space. Compute them once before clipping.
    // Containment must be checked before any tie-breaking RNG draw.
    for collision in colliding.iter_mut() {
        let bounds = collision.bounds;
        if start.x > bounds.left
            && start.x < bounds.right
            && start.y > bounds.top
            && start.y < bounds.bottom
        {
            space.set(start.x, start.y, start.x, start.y);
            return space;
        }
        let x = bounds
            .left
            .wrapping_sub(start.x)
            .max(0)
            .wrapping_add(start.x.wrapping_sub(bounds.right).max(0));
        let y = bounds
            .top
            .wrapping_sub(start.y)
            .max(0)
            .wrapping_add(start.y.wrapping_sub(bounds.bottom).max(0));
        collision.distance = squared_point_length(x, y);
    }
    clip_free_space_from_distances(start, colliding, space, rng)
}

fn clip_free_space_from_distances(
    start: Point,
    colliding: &mut [Collision],
    mut space: Rect,
    rng: &mut RandomStack,
) -> Rect {
    if colliding.is_empty() {
        return space;
    }
    // The closest remaining collision is the first still-intersecting one
    // in this stable distance order: neither its distance nor tie order can
    // change as the free space shrinks.
    sort_collisions(colliding);
    for collision in colliding {
        let bounds = collision.bounds;
        if collision.distance == i32::MAX
            || space.left.max(bounds.left) >= space.right.min(bounds.right)
            || space.top.max(bounds.top) >= space.bottom.min(bounds.bottom)
        {
            continue;
        }
        let mut width_difference = i32::MAX;
        if bounds.left >= start.x {
            width_difference = space
                .right
                .wrapping_sub(bounds.left)
                .wrapping_mul(space.height().wrapping_add(1));
        } else if bounds.right <= start.x {
            width_difference = bounds
                .right
                .wrapping_sub(space.left)
                .wrapping_mul(space.height().wrapping_add(1));
        }

        let mut height_difference = i32::MAX;
        if bounds.top >= start.y {
            height_difference = space
                .bottom
                .wrapping_sub(bounds.top)
                .wrapping_mul(space.width().wrapping_add(1));
        } else if bounds.bottom <= start.y {
            height_difference = bounds
                .bottom
                .wrapping_sub(space.top)
                .wrapping_mul(space.width().wrapping_add(1));
        }

        let reduce_width = width_difference < height_difference
            || (width_difference == height_difference && rng.int_bound(2) == 0);
        if reduce_width {
            if bounds.left >= start.x && bounds.left < space.right {
                space.right = bounds.left;
            }
            if bounds.right <= start.x && bounds.right > space.left {
                space.left = bounds.right;
            }
        } else {
            if bounds.top >= start.y && bounds.top < space.bottom {
                space.bottom = bounds.top;
            }
            if bounds.bottom <= start.y && bounds.bottom > space.top {
                space.top = bounds.bottom;
            }
        }
    }
    space
}

#[cfg(test)]
fn free_space_from_collisions_reference(
    start: Point,
    colliding: &mut [Rect],
    mut space: Rect,
    rng: &mut RandomStack,
) -> Rect {
    let mut count = colliding.len();
    loop {
        // One fused pass compacts away rectangles no longer intersecting the
        // shrinking `space` and runs Java's closest-collision scan over the
        // survivors, in their original order.
        let mut kept = 0_usize;
        let mut closest_room = None;
        // Java initialises `closestDiff` to `(float) Integer.MAX_VALUE`, which
        // every real candidate beats; `i32::MAX` is the same sentinel for the
        // squared distances compared below.
        let mut closest_difference = i32::MAX;
        for index in 0..count {
            let bounds = colliding[index];
            // Everything below is predicated on `intersects` with conditional
            // moves rather than branches: which rectangles survive each pass
            // is data-dependent and defeats the branch predictor otherwise.
            #[allow(clippy::needless_bitwise_bool)]
            let intersects = (space.left.max(bounds.left) < space.right.min(bounds.right))
                & (space.top.max(bounds.top) < space.bottom.min(bounds.bottom));
            colliding[kept] = bounds;
            kept += usize::from(intersects);

            // Branch-free form of Java's per-axis `curDiff` assignment: bounds
            // are non-empty (left < right, top < bottom), so at most one term
            // per axis is positive and equals exactly the value the original
            // `<=`/`>=` branch chain would have stored; boundary contact
            // stores zero but still clears `inside`.
            let x_difference = bounds
                .left
                .wrapping_sub(start.x)
                .max(0)
                .wrapping_add(start.x.wrapping_sub(bounds.right).max(0));
            let y_difference = bounds
                .top
                .wrapping_sub(start.y)
                .max(0)
                .wrapping_add(start.y.wrapping_sub(bounds.bottom).max(0));
            #[allow(clippy::needless_bitwise_bool)]
            let strictly_inside = (start.x > bounds.left)
                & (start.x < bounds.right)
                & (start.y > bounds.top)
                & (start.y < bounds.bottom);

            // `inside` is reset for every room, so any surviving room that
            // strictly contains `start` collapses the space immediately.
            #[allow(clippy::needless_bitwise_bool)]
            if strictly_inside & intersects {
                space.set(start.x, start.y, start.x, start.y);
                return space;
            }
            let current_difference = squared_point_length(x_difference, y_difference);
            #[allow(clippy::needless_bitwise_bool)]
            let better = intersects & (current_difference < closest_difference);
            closest_difference = if better {
                current_difference
            } else {
                closest_difference
            };
            closest_room = if better { Some(kept - 1) } else { closest_room };
        }
        count = kept;

        if let Some(closest) = closest_room {
            let bounds = colliding[closest];
            let mut width_difference = i32::MAX;
            if bounds.left >= start.x {
                width_difference = space
                    .right
                    .wrapping_sub(bounds.left)
                    .wrapping_mul(space.height().wrapping_add(1));
            } else if bounds.right <= start.x {
                width_difference = bounds
                    .right
                    .wrapping_sub(space.left)
                    .wrapping_mul(space.height().wrapping_add(1));
            }

            let mut height_difference = i32::MAX;
            if bounds.top >= start.y {
                height_difference = space
                    .bottom
                    .wrapping_sub(bounds.top)
                    .wrapping_mul(space.width().wrapping_add(1));
            } else if bounds.bottom <= start.y {
                height_difference = bounds
                    .bottom
                    .wrapping_sub(space.top)
                    .wrapping_mul(space.width().wrapping_add(1));
            }

            let reduce_width = width_difference < height_difference
                || (width_difference == height_difference && rng.int_bound(2) == 0);
            if reduce_width {
                if bounds.left >= start.x && bounds.left < space.right {
                    space.right = bounds.left;
                }
                if bounds.right <= start.x && bounds.right > space.left {
                    space.left = bounds.right;
                }
            } else {
                if bounds.top >= start.y && bounds.top < space.bottom {
                    space.bottom = bounds.top;
                }
                if bounds.bottom <= start.y && bounds.bottom > space.top {
                    space.top = bounds.bottom;
                }
            }
            colliding.copy_within(closest + 1..count, closest);
            count -= 1;
        } else {
            count = 0;
        }

        if count == 0 {
            return space;
        }
    }
}

#[cfg(test)]
mod collision_differential_tests {
    use super::*;

    fn compare(start: Point, bounds: &[Rect], max_size: i32, seed: i64) {
        let space = Rect::new(
            start.x - max_size,
            start.y - max_size,
            start.x + max_size,
            start.y + max_size,
        );
        let mut collisions = vec![Collision::default(); bounds.len()];
        let count = filter_collisions::<true>(bounds.iter().copied(), space, &mut collisions);
        let mut reference: Vec<_> = collisions[..count].iter().map(|c| c.bounds).collect();
        let mut actual_rng = RandomStack::with_base_seed(seed);
        let mut expected_rng = actual_rng.clone();
        let expected =
            free_space_from_collisions_reference(start, &mut reference, space, &mut expected_rng);
        let actual =
            free_space_from_collisions(start, &mut collisions[..count], space, &mut actual_rng);
        assert_eq!(actual, expected, "start {start:?}, bounds {bounds:?}");
        assert_eq!(
            actual_rng.current_generator(),
            expected_rng.current_generator(),
            "RNG for {bounds:?}"
        );
    }

    #[test]
    fn ordered_collisions_preserve_clipping_and_rng() {
        // A boundary collision must not consume a tie draw before a later
        // containing rectangle proves that no free space exists.
        compare(
            Point::new(0, 0),
            &[Rect::new(0, 0, 5, 5), Rect::new(-1, -1, 1, 1)],
            10,
            42,
        );
        let mut rng = RandomStack::with_base_seed(20_260_912);
        for count in 0..64 {
            for _ in 0..256 {
                let start = Point::new(rng.int_range(-30, 30), rng.int_range(-30, 30));
                let bounds: Vec<_> = (0..count)
                    .map(|_| {
                        let x = rng.int_range(-40, 40);
                        let y = rng.int_range(-40, 40);
                        Rect::new(x, y, x + rng.int_range(0, 20), y + rng.int_range(0, 20))
                    })
                    .collect();
                compare(start, &bounds, rng.int_range(1, 30), rng.long());
            }
        }
    }
}

/// The squared length Java takes the square root of in `PointF.length()`.
///
/// The closest-collision scan only ever *orders* these lengths, and a square
/// root is monotonic, so ordering the squares gives the same answer without
/// one `sqrt` per rectangle per pass — a few hundred thousand of them per
/// generated seed, in the hottest loop of the room builder.
///
/// Two different squares can only compare equal once `f32` rounding merges
/// their roots, which needs a square above `MAX_EXACTLY_ORDERED_SQUARE`.
/// Both arguments are non-negative distances inside one level, so the largest
/// square a map can produce is four orders of magnitude below that;
/// `squares_below_the_documented_bound_order_like_their_roots` pins the bound
/// itself.
fn squared_point_length(x: i32, y: i32) -> i32 {
    let squared = x.wrapping_mul(x).wrapping_add(y.wrapping_mul(y));
    debug_assert!(
        (0..MAX_EXACTLY_ORDERED_SQUARE).contains(&squared),
        "a level distance outside the range where squares order like their roots"
    );
    squared
}

/// Chebyshev minimax odd polynomial for `tan(x)` on `[-pi/4, pi/4]`
/// (max error `< 4.5e-13`, evaluated via Estrin's scheme with 0 `libm` calls).
#[inline]
fn tan_small(x: f64) -> f64 {
    const C0: f64 = 1.000_000_000_000_423_7_f64;
    const C1: f64 = 0.333_333_333_167_321_44_f64;
    const C2: f64 = 0.133_333_344_042_791_12_f64;
    const C3: f64 = 0.053_967_985_763_402_136_f64;
    const C4: f64 = 0.021_872_914_518_770_62_f64;
    const C5: f64 = 0.008_837_883_054_100_869_f64;
    const C6: f64 = 0.003_707_964_397_370_073_f64;
    const C7: f64 = 0.001_120_853_422_746_993_2_f64;
    const C8: f64 = 0.001_197_252_889_287_812_2_f64;
    const C9: f64 = -0.000_412_231_115_361_085_f64;
    const C10: f64 = 0.000_445_520_276_780_049_3_f64;
    let x2 = x * x;
    let x4 = x2 * x2;
    let x8 = x4 * x4;
    let p01 = C1.mul_add(x2, C0);
    let p23 = C3.mul_add(x2, C2);
    let p45 = C5.mul_add(x2, C4);
    let p67 = C7.mul_add(x2, C6);
    let p89 = C9.mul_add(x2, C8);
    let q03 = p23.mul_add(x4, p01);
    let q47 = p67.mul_add(x4, p45);
    let q810 = C10.mul_add(x4, p89);
    let r07 = q47.mul_add(x8, q03);
    x * q810.mul_add(x8 * x8, r07)
}

/// Chebyshev minimax odd polynomial for `atan(t)` on `[-(sqrt(2)-1), sqrt(2)-1]`
/// (max error `< 1e-14`, evaluated via Estrin's scheme with 0 `libm` calls).
#[inline]
fn atan_small(t: f64) -> f64 {
    const A0: f64 = 0.999_999_999_999_973_2_f64;
    const A1: f64 = -0.333_333_333_308_040_05_f64;
    const A2: f64 = 0.199_999_996_050_089_33_f64;
    const A3: f64 = -0.142_856_904_294_962_3_f64;
    const A4: f64 = 0.111_103_851_700_363_22_f64;
    const A5: f64 = -0.090_783_934_901_737_46_f64;
    const A6: f64 = 0.075_637_122_493_578_44_f64;
    const A7: f64 = -0.058_745_325_138_739_23_f64;
    const A8: f64 = 0.030_662_765_357_446_366_f64;
    let t2 = t * t;
    let t4 = t2 * t2;
    let t8 = t4 * t4;
    let p01 = A1.mul_add(t2, A0);
    let p23 = A3.mul_add(t2, A2);
    let p45 = A5.mul_add(t2, A4);
    let p67 = A7.mul_add(t2, A6);
    let q03 = p23.mul_add(t4, p01);
    let q47 = p67.mul_add(t4, p45);
    let r07 = q47.mul_add(t8, q03);
    t * A8.mul_add(t8 * t8, r07)
}

#[inline]
fn near_half_int(v: f64, eps: f64) -> bool {
    let frac = v - v.floor();
    (frac - 0.5).abs() <= eps
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_possible_truncation)]
fn angle_between_points_exact(slope: f64, from_x: f32, to_x: f32) -> f32 {
    let mut angle = (ANGLE_FACTOR * (slope.atan() + std::f64::consts::FRAC_PI_2)) as f32;
    if from_x > to_x {
        angle -= 180.0;
    }
    angle
}

/// Exact float/double operation ordering of `Builder.angleBetweenPoints`.
#[inline]
fn angle_between_points(from: PointF, to: PointF) -> f32 {
    const TAN_PI_8: f64 = 0.414_213_562_373_095_05_f64;
    const TAN_3PI_8: f64 = 2.414_213_562_373_095_f64;
    // Java first performs this division as float, then widens it to double.
    let slope = f64::from((to.y - from.y) / (to.x - from.x));
    if !slope.is_finite() {
        return angle_between_points_exact(slope, from.x, to.x);
    }
    let ax = slope.abs();
    let mag = if ax <= TAN_PI_8 {
        atan_small(ax)
    } else if ax <= TAN_3PI_8 {
        std::f64::consts::FRAC_PI_4 + atan_small((ax - 1.0) / (ax + 1.0))
    } else {
        std::f64::consts::FRAC_PI_2 - atan_small(1.0 / ax)
    };
    let deg_f64 = ANGLE_FACTOR * (mag.copysign(slope) + std::f64::consts::FRAC_PI_2);
    // Guard against f64 -> f32 rounding midpoint ambiguity (±1024 ULPs vs <10 ULP poly err).
    let low29 = deg_f64.to_bits() & 0x1FFF_FFFF;
    if low29.wrapping_sub(0x1000_0000 - 1024) <= 2048 {
        return angle_between_points_exact(slope, from.x, to.x);
    }
    #[allow(clippy::cast_possible_truncation)]
    let mut angle = deg_f64 as f32;
    if from.x > to.x {
        angle -= 180.0;
    }
    angle
}

/// Angle between inclusive room centerpoints, with zero pointing upward.
#[must_use]
pub fn angle_between_rooms(rooms: &[Room], from: RoomId, to: RoomId) -> f32 {
    let from_bounds = rooms[from].bounds;
    let to_bounds = rooms[to].bounds;
    #[allow(clippy::cast_precision_loss)]
    let from_center = PointF::new(
        from_bounds.left.wrapping_add(from_bounds.right) as f32 / 2.0,
        from_bounds.top.wrapping_add(from_bounds.bottom) as f32 / 2.0,
    );
    #[allow(clippy::cast_precision_loss)]
    let to_center = PointF::new(
        to_bounds.left.wrapping_add(to_bounds.right) as f32 / 2.0,
        to_bounds.top.wrapping_add(to_bounds.bottom) as f32 / 2.0,
    );
    angle_between_points(from_center, to_center)
}

#[inline]
fn gate(minimum: i32, value: i32, maximum: i32) -> i32 {
    // `GameMath.gate(float,float,float)` followed by `(int)`. Every integer in
    // `[-2^24, 2^24]` is represented exactly in `f32`, so integer comparisons
    // are bit-identical for all level coordinates without int<->float casts.
    const EXACT_F32_INT_LIMIT: i32 = 1 << 24;
    if minimum.unsigned_abs() <= EXACT_F32_INT_LIMIT as u32
        && value.unsigned_abs() <= EXACT_F32_INT_LIMIT as u32
        && maximum.unsigned_abs() <= EXACT_F32_INT_LIMIT as u32
    {
        return if value < minimum {
            minimum
        } else if value > maximum {
            maximum
        } else {
            value
        };
    }
    #[allow(clippy::cast_precision_loss)]
    let minimum = minimum as f32;
    #[allow(clippy::cast_precision_loss)]
    let value = value as f32;
    #[allow(clippy::cast_precision_loss)]
    let maximum = maximum as f32;
    f32_to_i32(if value < minimum {
        minimum
    } else if value > maximum {
        maximum
    } else {
        value
    })
}

/// `Builder.placeRoom`. `collision` is the exact Java list supplied at that
/// call; `next` may be allocated but not yet present in it.
pub fn place_room(
    rooms: &mut [Room],
    collision: &[RoomId],
    previous: RoomId,
    next: RoomId,
    angle: f32,
    rng: &mut RandomStack,
) -> f32 {
    place_room_with_shop_size_hook(rooms, collision, previous, next, angle, rng, &mut |_, _| {})
}

/// `Builder.placeRoom` with the one virtual side effect that cannot live in
/// [`Room`]: the first `ShopRoom.minWidth()` call generates and caches stock.
/// The hook runs after `findFreeSpace` and immediately before
/// `setSizeWithLimit`, exactly where Java first evaluates that minimum.
pub fn place_room_with_shop_size_hook(
    rooms: &mut [Room],
    collision: &[RoomId],
    previous: RoomId,
    next: RoomId,
    angle: f32,
    rng: &mut RandomStack,
    shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> f32 {
    if place_room_core(
        rooms,
        previous,
        rooms[previous].bounds,
        room_center_f(rooms[previous].bounds),
        next,
        rooms[next].max_width().max(rooms[next].max_height()),
        angle,
        rng,
        shop_size_hook,
        |start, rooms, max_size, _dir, rng| {
            find_free_space_inner(start, rooms, CollisionBounds::Ids(collision), max_size, rng)
        },
    ) {
        angle_between_rooms(rooms, previous, next)
    } else {
        -1.0
    }
}

#[inline]
#[allow(clippy::cast_precision_loss)]
fn room_center_f(bounds: Rect) -> PointF {
    PointF::new(
        bounds.left.wrapping_add(bounds.right) as f32 / 2.0,
        bounds.top.wrapping_add(bounds.bottom) as f32 / 2.0,
    )
}

#[inline]
fn normalize_angle_360(mut angle: f32) -> f32 {
    if angle >= 0.0 && angle < 360.0 {
        angle
    } else if angle >= 360.0 && angle < 720.0 {
        angle - 360.0
    } else if angle > -360.0 && angle < 0.0 {
        angle + 360.0
    } else if angle >= 720.0 && angle < 1080.0 {
        angle - 720.0
    } else {
        angle %= 360.0;
        if angle < 0.0 {
            angle += 360.0;
        }
        angle
    }
}

#[inline]
fn place_room_soa_bool(
    rooms: &mut [Room],
    soa: &CollisionSoa,
    colliding: &mut Vec<u64>,
    previous: RoomId,
    next: RoomId,
    angle: f32,
    rng: &mut RandomStack,
    shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> bool {
    let previous_bounds = rooms[previous].bounds;
    let previous_center = room_center_f(previous_bounds);
    let max_size = rooms[next].max_width().max(rooms[next].max_height());
    place_room_prepared_soa(
        rooms,
        soa,
        colliding,
        previous,
        previous_bounds,
        previous_center,
        next,
        max_size,
        angle,
        rng,
        shop_size_hook,
    )
}

#[inline(never)]
fn place_room_prepared_soa(
    rooms: &mut [Room],
    soa: &CollisionSoa,
    colliding: &mut Vec<u64>,
    previous: RoomId,
    previous_bounds: Rect,
    previous_center: PointF,
    next: RoomId,
    max_size: i32,
    angle: f32,
    rng: &mut RandomStack,
    shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
) -> bool {
    place_room_core(
        rooms,
        previous,
        previous_bounds,
        previous_center,
        next,
        max_size,
        angle,
        rng,
        shop_size_hook,
        |start, _rooms, max_size, dir, rng| {
            find_free_space_soa_dir(start, soa, max_size, dir, rng, colliding)
        },
    )
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_possible_truncation)]
fn compute_start_exact(
    angle: f32,
    previous_bounds: Rect,
    previous_center: PointF,
) -> (Direction, Point) {
    let slope = (f64::from(angle) / ANGLE_FACTOR + std::f64::consts::FRAC_PI_2).tan();
    let intercept = f64::from(previous_center.y) - slope * f64::from(previous_center.x);
    if slope.abs() >= 1.0 {
        if angle < 90.0 || angle > 270.0 {
            let x = round_f64((f64::from(previous_bounds.top) - intercept) / slope) as i32;
            (Direction::Top, Point::new(x, previous_bounds.top))
        } else {
            let x = round_f64((f64::from(previous_bounds.bottom) - intercept) / slope) as i32;
            (Direction::Bottom, Point::new(x, previous_bounds.bottom))
        }
    } else if angle < 180.0 {
        let y = round_f64(slope * f64::from(previous_bounds.right) + intercept) as i32;
        (Direction::Right, Point::new(previous_bounds.right, y))
    } else {
        let y = round_f64(slope * f64::from(previous_bounds.left) + intercept) as i32;
        (Direction::Left, Point::new(previous_bounds.left, y))
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_possible_truncation)]
fn exact_target_x(angle: f32, previous_center: PointF, target_y: f32, half_w: f32) -> i32 {
    let slope = (f64::from(angle) / ANGLE_FACTOR + std::f64::consts::FRAC_PI_2).tan();
    let intercept = f64::from(previous_center.y) - slope * f64::from(previous_center.x);
    let target_x = ((f64::from(target_y) - intercept) / slope) as f32;
    round_f32(target_x - half_w)
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_possible_truncation)]
fn exact_target_y(angle: f32, previous_center: PointF, target_x: f32, half_h: f32) -> i32 {
    let slope = (f64::from(angle) / ANGLE_FACTOR + std::f64::consts::FRAC_PI_2).tan();
    let intercept = f64::from(previous_center.y) - slope * f64::from(previous_center.x);
    let target_y = (slope * f64::from(target_x) + intercept) as f32;
    round_f32(target_y - half_h)
}

#[inline]
pub(crate) fn compute_place_start(
    previous_bounds: Rect,
    previous_center: PointF,
    angle: f32,
) -> (f32, Direction, Point, f64, bool) {
    let angle = normalize_angle_360(angle);

    let deg = if angle < 90.0 {
        f64::from(angle)
    } else if angle < 270.0 {
        f64::from(angle) - 180.0
    } else {
        f64::from(angle) - 360.0
    };
    let abs_deg = deg.abs();
    let bounds_small = previous_bounds.left.unsigned_abs() < 1_000_000
        && previous_bounds.right.unsigned_abs() < 1_000_000
        && previous_bounds.top.unsigned_abs() < 1_000_000
        && previous_bounds.bottom.unsigned_abs() < 1_000_000;

    let (direction, mut start, slope_or_inv, is_fast) =
        if bounds_small && angle.is_finite() && (abs_deg - 45.0).abs() > 1e-6 {
            if abs_deg < 45.0 {
                // |slope| = |cot(rad)| > 1.0 -> inv_slope = 1/slope = -tan(rad) (0 divsd!).
                let inv_slope = -tan_small(deg * DEG_TO_RAD);
                let (dir, edge_y) = if angle < 90.0 || angle > 270.0 {
                    (Direction::Top, previous_bounds.top)
                } else {
                    (Direction::Bottom, previous_bounds.bottom)
                };
                let raw_x = f64::from(previous_center.x)
                    + (f64::from(edge_y) - f64::from(previous_center.y)) * inv_slope;
                if near_half_int(raw_x, 1e-7) {
                    let (dir, pt) = compute_start_exact(angle, previous_bounds, previous_center);
                    (dir, pt, 0.0, false)
                } else {
                    #[allow(clippy::cast_possible_truncation)]
                    let x = round_f64(raw_x) as i32;
                    (dir, Point::new(x, edge_y), inv_slope, true)
                }
            } else {
                // |slope| < 1.0 -> slope = tan(u_deg * DEG_TO_RAD) (0 divsd!).
                let u_deg = if deg > 0.0 { deg - 90.0 } else { deg + 90.0 };
                let slope = tan_small(u_deg * DEG_TO_RAD);
                let (dir, edge_x) = if angle < 180.0 {
                    (Direction::Right, previous_bounds.right)
                } else {
                    (Direction::Left, previous_bounds.left)
                };
                let raw_y = f64::from(previous_center.y)
                    + (f64::from(edge_x) - f64::from(previous_center.x)) * slope;
                if near_half_int(raw_y, 1e-7) {
                    let (dir, pt) = compute_start_exact(angle, previous_bounds, previous_center);
                    (dir, pt, 0.0, false)
                } else {
                    #[allow(clippy::cast_possible_truncation)]
                    let y = round_f64(raw_y) as i32;
                    (dir, Point::new(edge_x, y), slope, true)
                }
            }
        } else {
            let (dir, pt) = compute_start_exact(angle, previous_bounds, previous_center);
            (dir, pt, 0.0, false)
        };

    if matches!(direction, Direction::Top | Direction::Bottom) {
        start.x = gate(
            previous_bounds.left.wrapping_add(1),
            start.x,
            previous_bounds.right.wrapping_sub(1),
        );
    } else {
        start.y = gate(
            previous_bounds.top.wrapping_add(1),
            start.y,
            previous_bounds.bottom.wrapping_sub(1),
        );
    }

    (angle, direction, start, slope_or_inv, is_fast)
}

#[inline]
pub(crate) fn apply_place_bounds(
    previous_bounds: Rect,
    previous_center: PointF,
    space: Rect,
    direction: Direction,
    angle: f32,
    slope_or_inv: f64,
    is_fast: bool,
    bounds: &mut Rect,
) {
    let w_span = bounds.width();
    let h_span = bounds.height();
    match direction {
        Direction::Top => {
            #[allow(clippy::cast_precision_loss)]
            let target_y = previous_bounds.top as f32 - h_span as f32 / 2.0;
            #[allow(clippy::cast_precision_loss)]
            let half_w = w_span as f32 / 2.0;
            let x = if is_fast {
                let tx = f64::from(previous_center.x)
                    + (f64::from(target_y) - f64::from(previous_center.y)) * slope_or_inv;
                if tx.abs() < 1000.0 && !near_half_int(tx - f64::from(half_w), 1e-3) {
                    #[allow(clippy::cast_possible_truncation)]
                    round_f32((tx as f32) - half_w)
                } else {
                    exact_target_x(angle, previous_center, target_y, half_w)
                }
            } else {
                exact_target_x(angle, previous_center, target_y, half_w)
            };
            bounds.set_pos(x, previous_bounds.top.wrapping_sub(h_span));
        }
        Direction::Bottom => {
            #[allow(clippy::cast_precision_loss)]
            let target_y = previous_bounds.bottom as f32 + h_span as f32 / 2.0;
            #[allow(clippy::cast_precision_loss)]
            let half_w = w_span as f32 / 2.0;
            let x = if is_fast {
                let tx = f64::from(previous_center.x)
                    + (f64::from(target_y) - f64::from(previous_center.y)) * slope_or_inv;
                if tx.abs() < 1000.0 && !near_half_int(tx - f64::from(half_w), 1e-3) {
                    #[allow(clippy::cast_possible_truncation)]
                    round_f32((tx as f32) - half_w)
                } else {
                    exact_target_x(angle, previous_center, target_y, half_w)
                }
            } else {
                exact_target_x(angle, previous_center, target_y, half_w)
            };
            bounds.set_pos(x, previous_bounds.bottom);
        }
        Direction::Right => {
            #[allow(clippy::cast_precision_loss)]
            let target_x = previous_bounds.right as f32 + w_span as f32 / 2.0;
            #[allow(clippy::cast_precision_loss)]
            let half_h = h_span as f32 / 2.0;
            let y = if is_fast {
                let ty = f64::from(previous_center.y)
                    + (f64::from(target_x) - f64::from(previous_center.x)) * slope_or_inv;
                if ty.abs() < 1000.0 && !near_half_int(ty - f64::from(half_h), 1e-3) {
                    #[allow(clippy::cast_possible_truncation)]
                    round_f32((ty as f32) - half_h)
                } else {
                    exact_target_y(angle, previous_center, target_x, half_h)
                }
            } else {
                exact_target_y(angle, previous_center, target_x, half_h)
            };
            bounds.set_pos(previous_bounds.right, y);
        }
        Direction::Left => {
            #[allow(clippy::cast_precision_loss)]
            let target_x = previous_bounds.left as f32 - w_span as f32 / 2.0;
            #[allow(clippy::cast_precision_loss)]
            let half_h = h_span as f32 / 2.0;
            let y = if is_fast {
                let ty = f64::from(previous_center.y)
                    + (f64::from(target_x) - f64::from(previous_center.x)) * slope_or_inv;
                if ty.abs() < 1000.0 && !near_half_int(ty - f64::from(half_h), 1e-3) {
                    #[allow(clippy::cast_possible_truncation)]
                    round_f32((ty as f32) - half_h)
                } else {
                    exact_target_y(angle, previous_center, target_x, half_h)
                }
            } else {
                exact_target_y(angle, previous_center, target_x, half_h)
            };
            bounds.set_pos(previous_bounds.left.wrapping_sub(w_span), y);
        }
        Direction::All => unreachable!(),
    }

    if matches!(direction, Direction::Top | Direction::Bottom) {
        if bounds.right < previous_bounds.left.wrapping_add(2) {
            bounds.shift(
                previous_bounds
                    .left
                    .wrapping_add(2)
                    .wrapping_sub(bounds.right),
                0,
            );
        } else if bounds.left > previous_bounds.right.wrapping_sub(2) {
            bounds.shift(
                previous_bounds
                    .right
                    .wrapping_sub(2)
                    .wrapping_sub(bounds.left),
                0,
            );
        }

        if bounds.right > space.right {
            bounds.shift(space.right.wrapping_sub(bounds.right), 0);
        } else if bounds.left < space.left {
            bounds.shift(space.left.wrapping_sub(bounds.left), 0);
        }
    } else {
        if bounds.bottom < previous_bounds.top.wrapping_add(2) {
            bounds.shift(
                0,
                previous_bounds
                    .top
                    .wrapping_add(2)
                    .wrapping_sub(bounds.bottom),
            );
        } else if bounds.top > previous_bounds.bottom.wrapping_sub(2) {
            bounds.shift(
                0,
                previous_bounds
                    .bottom
                    .wrapping_sub(2)
                    .wrapping_sub(bounds.top),
            );
        }

        if bounds.bottom > space.bottom {
            bounds.shift(0, space.bottom.wrapping_sub(bounds.bottom));
        } else if bounds.top < space.top {
            bounds.shift(0, space.top.wrapping_sub(bounds.top));
        }
    }
}

#[inline]
fn place_room_core<F>(
    rooms: &mut [Room],
    previous: RoomId,
    previous_bounds: Rect,
    previous_center: PointF,
    next: RoomId,
    max_size: i32,
    angle: f32,
    rng: &mut RandomStack,
    shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    find_space: F,
) -> bool
where
    F: FnOnce(Point, &[Room], i32, Direction, &mut RandomStack) -> Rect,
{
    let (angle, direction, start, slope_or_inv, is_fast) =
        compute_place_start(previous_bounds, previous_center, angle);
    let space = find_space(start, rooms, max_size, direction, rng);
    if rooms[next].is_shop() {
        shop_size_hook(&mut rooms[next], rng);
    }
    if !rooms[next].set_size_with_limit(
        space.width().wrapping_add(1),
        space.height().wrapping_add(1),
        rng,
    ) {
        return false;
    }
    apply_place_bounds(
        previous_bounds,
        previous_center,
        space,
        direction,
        angle,
        slope_or_inv,
        is_fast,
        &mut rooms[next].bounds,
    );
    connect_rooms(rooms, next, previous, rng)
}

fn selected_chance(chances: &mut Vec<f32>, defaults: &[f32], rng: &mut RandomStack) -> usize {
    if let Some(index) = rng.chances(chances) {
        index
    } else {
        chances.clear();
        chances.extend_from_slice(defaults);
        rng.chances(chances)
            .expect("builder chance deck must contain positive weight")
    }
}

fn weight_rooms(rooms: &[Room], weighted: &mut Vec<RoomId>) {
    let original_len = weighted.len();
    for index in 0..original_len {
        let room = weighted[index];
        if rooms[room].is_standard() {
            for _ in 1..rooms[room].connection_weight() {
                weighted.push(room);
            }
        }
    }
}

fn deduplicate_in_place(values: &mut Vec<RoomId>) {
    let mut write = 0_usize;
    for read in 0..values.len() {
        let value = values[read];
        if !values[..write].contains(&value) {
            values[write] = value;
            write += 1;
        }
    }
    values.truncate(write);
}

fn remove_first(values: &mut Vec<RoomId>, value: RoomId) -> bool {
    if let Some(index) = values.iter().position(|&candidate| candidate == value) {
        values.remove(index);
        true
    } else {
        false
    }
}

fn append_pending(rooms: &mut Vec<Room>, room: Room) -> RoomId {
    let id = rooms.len();
    rooms.push(room);
    id
}

fn compact_to_active_order(rooms: &mut Vec<Room>, active: &[RoomId], remap: &mut Vec<usize>) {
    remap.clear();
    remap.resize(rooms.len(), usize::MAX);
    for (new, &old) in active.iter().enumerate() {
        debug_assert_eq!(remap[old], usize::MAX);
        remap[old] = new;
    }
    let mut compacted = Vec::with_capacity(active.len());
    for &old in active {
        let src = &mut rooms[old];
        let mut neighbours = std::mem::take(&mut src.neighbours);
        neighbours.remap(remap);
        let mut connected = std::mem::take(&mut src.connected);
        connected.remap(remap);
        compacted.push(Room {
            bounds: src.bounds,
            kind: src.kind,
            size_category: src.size_category,
            minimum_dimension_override: src.minimum_dimension_override,
            neighbours,
            connected,
            distance: src.distance,
            price: src.price,
        });
    }
    *rooms = compacted;
}

fn add_extra_connections(
    rooms: &mut [Room],
    active: &[RoomId],
    chance: f32,
    rng: &mut RandomStack,
) {
    for &room in active {
        let neighbour_count = rooms[room].neighbours.len();
        for ni in 0..neighbour_count {
            let neighbour = rooms[room].neighbours[ni];
            if rooms[neighbour].connection_to(room).is_none() && rng.float() < chance {
                connect_rooms(rooms, room, neighbour, rng);
            }
        }
    }
}

fn create_branches<F>(
    regular: &RegularBuilder,
    rooms: &mut Vec<Room>,
    active: &mut Vec<RoomId>,
    active_soa: &mut CollisionSoa,
    colliding: &mut Vec<u64>,
    branchable: &mut Vec<RoomId>,
    rooms_to_branch: &[RoomId],
    connection_chances: &[f32],
    chance_deck: &mut Vec<f32>,
    connecting_this_branch: &mut Vec<RoomId>,
    depth: u32,
    rng: &mut RandomStack,
    mut branch_center: F,
) -> bool
where
    F: FnMut(RoomId) -> Option<PointF>,
{
    let mut room_index = 0_usize;
    let mut failed_branch_attempts = 0_i32;
    chance_deck.clear();
    chance_deck.extend_from_slice(connection_chances);

    while room_index < rooms_to_branch.len() {
        if failed_branch_attempts > 100 {
            return false;
        }
        let room = rooms_to_branch[room_index];
        connecting_this_branch.clear();
        let saved_active_len = active.len();
        let saved_rooms_len = rooms.len();

        let mut current = loop {
            let index = usize::try_from(rng.int_bound(
                i32::try_from(branchable.len()).expect("branchable list exceeds Java int"),
            ))
            .expect("Random.Int is non-negative");
            let candidate = branchable[index];
            if !(rooms[room].is_secret() && rooms[candidate].is_connection()) {
                break candidate;
            }
        };

        let connecting_rooms = selected_chance(chance_deck, connection_chances, rng);
        chance_deck[connecting_rooms] -= 1.0;

        for _ in 0..connecting_rooms {
            let connection = if rooms[room].is_secret() {
                Room::connection(ConnectionRoomKind::Maze)
            } else {
                create_connection_room(depth, rng)
            };
            let tunnel = append_pending(rooms, connection);
            let previous_bounds = rooms[current].bounds;
            let previous_center = room_center_f(previous_bounds);
            let max_size = rooms[tunnel].max_width().max(rooms[tunnel].max_height());
            let to_center = angle_toward_center(branch_center(current), previous_center);
            let mut tries = 3;
            let placed = loop {
                let target = random_angle_from_target(to_center, rng);
                let ok = place_room_prepared_soa(
                    rooms,
                    active_soa,
                    colliding,
                    current,
                    previous_bounds,
                    previous_center,
                    tunnel,
                    max_size,
                    target,
                    rng,
                    &mut |_, _| {},
                );
                tries -= 1;
                if ok || tries <= 0 {
                    break ok;
                }
            };
            if !placed {
                clear_connections(rooms, tunnel);
                for &connection in connecting_this_branch.iter() {
                    clear_connections(rooms, connection);
                }
                active.truncate(saved_active_len);
                active_soa.truncate(saved_active_len);
                rooms.truncate(saved_rooms_len);
                connecting_this_branch.clear();
                break;
            }
            connecting_this_branch.push(tunnel);
            active.push(tunnel);
            active_soa.push(rooms[tunnel].bounds);
            current = tunnel;
        }

        if connecting_this_branch.len() != connecting_rooms {
            failed_branch_attempts = failed_branch_attempts.wrapping_add(1);
            continue;
        }

        // Unlike the tunnels above, `room` is itself on the collision list,
        // and a try that fails at the final `connectRooms` has already
        // resized and shifted it — Java's next try observes those bounds
        // through the shared room table, so the SoA entry must follow.
        let room_slot = if room < active.len() && active[room] == room {
            Some(room)
        } else {
            active.iter().position(|&candidate| candidate == room)
        };
        let previous_bounds = rooms[current].bounds;
        let previous_center = room_center_f(previous_bounds);
        let max_size = rooms[room].max_width().max(rooms[room].max_height());
        let to_center = angle_toward_center(branch_center(current), previous_center);
        let mut tries = 10;
        let placed = loop {
            let target = random_angle_from_target(to_center, rng);
            let ok = place_room_prepared_soa(
                rooms,
                active_soa,
                colliding,
                current,
                previous_bounds,
                previous_center,
                room,
                max_size,
                target,
                rng,
                &mut |_, _| {},
            );
            if let Some(slot) = room_slot {
                active_soa.set(slot, rooms[room].bounds);
            }
            tries -= 1;
            if ok || tries <= 0 {
                break ok;
            }
        };
        if !placed {
            clear_connections(rooms, room);
            for &connection in connecting_this_branch.iter() {
                clear_connections(rooms, connection);
            }
            active.truncate(saved_active_len);
            active_soa.truncate(saved_active_len);
            rooms.truncate(saved_rooms_len);
            connecting_this_branch.clear();
            failed_branch_attempts = failed_branch_attempts.wrapping_add(1);
            continue;
        }

        for &connection in connecting_this_branch.iter() {
            if rng.int_bound(3) <= 1 {
                branchable.push(connection);
            }
        }
        if rooms[room].max_connections(Direction::All) > 1 && rng.int_bound(3) == 0 {
            if rooms[room].is_standard() {
                for _ in 0..rooms[room].connection_weight() {
                    branchable.push(room);
                }
            } else {
                branchable.push(room);
            }
        }
        room_index += 1;
    }

    // Kept as a parameter for source-level correspondence and future regular
    // builders; Java's current Loop/FigureEight overrides do not read it.
    let _ = regular.path_variance;
    true
}

/// The regular-level builder with one core loop.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopBuilder {
    pub regular: RegularBuilder,
    curve_exponent: i32,
    curve_intensity: f32,
    curve_offset: f32,
    loop_center: Option<PointF>,
}

impl Default for LoopBuilder {
    fn default() -> Self {
        Self {
            regular: RegularBuilder::default(),
            curve_exponent: 0,
            curve_intensity: 1.0,
            curve_offset: 0.0,
            loop_center: None,
        }
    }
}

impl LoopBuilder {
    #[must_use]
    pub fn set_loop_shape(mut self, exponent: i32, intensity: f32, offset: f32) -> Self {
        self.curve_exponent = exponent.wrapping_abs();
        self.curve_intensity = intensity % 1.0;
        self.curve_offset = offset % 0.5;
        self
    }

    #[must_use]
    pub fn set_path_variance(mut self, variance: f32) -> Self {
        self.regular = self.regular.set_path_variance(variance);
        self
    }

    #[must_use]
    pub fn set_path_length(mut self, length: f32, jitter: &[f32]) -> Self {
        self.regular = self.regular.set_path_length(length, jitter);
        self
    }

    #[must_use]
    pub fn set_tunnel_length(mut self, path: &[f32], branch: &[f32]) -> Self {
        self.regular = self.regular.set_tunnel_length(path, branch);
        self
    }

    #[must_use]
    pub fn set_extra_connection_chance(mut self, chance: f32) -> Self {
        self.regular = self.regular.set_extra_connection_chance(chance);
        self
    }

    #[inline]
    fn target_angle(&self, percent_along: f32) -> f32 {
        target_angle_fast(
            self.curve_exponent,
            self.curve_intensity,
            self.curve_offset,
            percent_along,
        )
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::cast_possible_truncation)]
fn target_angle_exact(
    curve_exponent: i32,
    curve_intensity: f32,
    curve_offset: f32,
    percent_along: f32,
    linear: f32,
) -> f32 {
    let x = f64::from(percent_along);
    let doubled = curve_exponent.wrapping_mul(2);
    let eq = 4_f64.powf(f64::from(doubled))
        * ((x % 0.5) - 0.25).powf(f64::from(doubled.wrapping_add(1)))
        + 0.25
        + 0.5 * (2.0 * x).floor();
    let curved =
        (f64::from(curve_intensity) * eq + f64::from(linear) - f64::from(curve_offset)) as f32;
    360.0_f32 * curved
}

#[inline]
fn target_angle_fast(
    curve_exponent: i32,
    curve_intensity: f32,
    curve_offset: f32,
    mut percent_along: f32,
) -> f32 {
    percent_along += curve_offset;
    // The second product is evaluated as float in Java before the whole
    // expression is promoted to double by curveEquation's result.
    let linear = (1.0_f32 - curve_intensity) * percent_along;
    let x = f64::from(percent_along);
    if (0..=2).contains(&curve_exponent) && x >= 0.0 && x < 2.0 {
        let (rem, half_floor) = if x < 0.5 {
            (x, 0.0)
        } else if x < 1.0 {
            (x - 0.5, 0.5)
        } else if x < 1.5 {
            (x - 1.0, 1.0)
        } else {
            (x - 1.5, 1.5)
        };
        let d = rem - 0.25;
        let eq = match curve_exponent {
            0 => d + 0.25 + half_floor,
            1 => {
                let d3 = d * d * d;
                16.0_f64.mul_add(d3, 0.25 + half_floor)
            }
            _ => {
                let d2 = d * d;
                let d5 = (d2 * d2) * d;
                256.0_f64.mul_add(d5, 0.25 + half_floor)
            }
        };
        let curved_f64 =
            f64::from(curve_intensity) * eq + f64::from(linear) - f64::from(curve_offset);
        let low29 = curved_f64.to_bits() & 0x1FFF_FFFF;
        if low29.wrapping_sub(0x1000_0000 - 256) > 512 {
            #[allow(clippy::cast_possible_truncation)]
            return 360.0_f32 * (curved_f64 as f32);
        }
    }
    target_angle_exact(
        curve_exponent,
        curve_intensity,
        curve_offset,
        percent_along,
        linear,
    )
}

impl LoopBuilder {
    /// Runs a single attempt directly over a caller-owned [`BuilderGraphScratch`]
    /// (zero heap allocations on retries).
    ///
    /// # Errors
    ///
    /// Returns [`FlatFallback`] when the room graph exceeds flat capacity (`>48`
    /// rooms or `>16` neighbours/connections per room), leaving `rng` restored so
    /// the caller can transparently fall back to legacy `Vec<Room>` building.
    pub fn build_with_scratch(
        &mut self,
        scratch: &mut BuilderGraphScratch,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> Result<bool, FlatFallback> {
        flat_driver::run_single_with_scratch(
            flat_driver::BuilderMut::Loop(self),
            scratch,
            depth,
            rng,
            shop_size_hook,
        )
    }

    /// Exports the current [`BuilderGraphScratch`] into the 1:1 PR 3 WGSL
    /// [`FlatBuilderGraph`] ABI.
    #[must_use]
    pub fn export_flat_graph(
        &self,
        scratch: &BuilderGraphScratch,
        rng_state: u64,
        depth: u32,
        build_ok: bool,
        needs_cpu_fallback: bool,
        attempts: u32,
    ) -> FlatBuilderGraph {
        export_flat_builder_graph(
            scratch,
            rng_state,
            depth,
            BUILDER_KIND_LOOP,
            self.curve_intensity,
            self.curve_offset,
            build_ok,
            needs_cpu_fallback,
            attempts,
        )
    }

    pub(crate) fn build_legacy_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        let mut guard = ScratchGuard::acquire();
        let s = &mut guard.0;
        // Tunnel rooms pushed mid-build would otherwise regrow the room list
        // (and memcpy the large `Room` structs) several times per attempt.
        rooms.reserve(64);
        clear_all_connections(rooms);
        let initial_len = rooms.len();
        s.active.clear();
        s.active.extend(0..initial_len);
        self.regular
            .setup_rooms_into(rooms, &s.active, rng, &mut s.setup);
        let Some(entrance) = s.setup.entrance else {
            return false;
        };

        rooms[entrance].set_size(rng);
        rooms[entrance].set_position(0, 0);
        let start_angle = rng.float_between(0.0, 360.0);

        s.setup.main_path_rooms.insert(0, entrance);
        if let Some(exit) = s.setup.exit {
            let index = (s.setup.main_path_rooms.len() + 1) / 2;
            s.setup.main_path_rooms.insert(index, exit);
        }

        s.loop_rooms.clear();
        s.tunnel_deck.clear();
        s.tunnel_deck
            .extend_from_slice(&self.regular.path_tunnel_chances);
        for idx in 0..s.setup.main_path_rooms.len() {
            let room = s.setup.main_path_rooms[idx];
            s.loop_rooms.push(room);
            let tunnels =
                selected_chance(&mut s.tunnel_deck, &self.regular.path_tunnel_chances, rng);
            s.tunnel_deck[tunnels] -= 1.0;
            for _ in 0..tunnels {
                let tunnel = append_pending(rooms, create_connection_room(depth, rng));
                s.loop_rooms.push(tunnel);
            }
        }

        s.active_soa
            .fill_from_iter(s.active.iter().map(|&id| rooms[id].bounds));

        let mut previous = entrance;
        let loop_len = s.loop_rooms.len();
        for index in 1..loop_len {
            let room = s.loop_rooms[index];
            #[allow(clippy::cast_precision_loss)]
            let percent = index as f32 / loop_len as f32;
            let target = start_angle + self.target_angle(percent);
            if !place_room_soa_bool(
                rooms,
                &s.active_soa,
                &mut s.colliding,
                previous,
                room,
                target,
                rng,
                &mut |_, _| {},
            ) {
                return false;
            }
            previous = room;
            if room < initial_len {
                debug_assert_eq!(s.active[room], room);
                s.active_soa.set(room, rooms[room].bounds);
            } else {
                debug_assert!(!s.active.contains(&room));
                s.active.push(room);
                s.active_soa.push(rooms[room].bounds);
            }
        }

        let mut loop_soa_ready = false;
        while !connect_rooms(rooms, previous, entrance, rng) {
            if !loop_soa_ready {
                s.loop_soa
                    .fill_from_iter(s.loop_rooms.iter().map(|&id| rooms[id].bounds));
                loop_soa_ready = true;
            }
            let tunnel = append_pending(rooms, create_connection_room(depth, rng));
            let target = angle_between_rooms(rooms, previous, entrance);
            if !place_room_soa_bool(
                rooms,
                &s.loop_soa,
                &mut s.colliding,
                previous,
                tunnel,
                target,
                rng,
                &mut |_, _| {},
            ) {
                return false;
            }
            s.loop_rooms.push(tunnel);
            s.active.push(tunnel);
            let bounds = rooms[tunnel].bounds;
            s.loop_soa.push(bounds);
            s.active_soa.push(bounds);
            previous = tunnel;
        }

        if let Some(shop) = s.setup.shop {
            if !loop_soa_ready {
                s.loop_soa
                    .fill_from_iter(s.loop_rooms.iter().map(|&id| rooms[id].bounds));
            }
            let entrance_bounds = rooms[entrance].bounds;
            let entrance_center = room_center_f(entrance_bounds);
            let max_size = rooms[shop].max_width().max(rooms[shop].max_height());
            let mut tries = 10;
            let placed = loop {
                let target = rng.float_bound(360.0);
                let ok = place_room_prepared_soa(
                    rooms,
                    &s.loop_soa,
                    &mut s.colliding,
                    entrance,
                    entrance_bounds,
                    entrance_center,
                    shop,
                    max_size,
                    target,
                    rng,
                    shop_size_hook,
                );
                tries -= 1;
                if ok || tries < 0 {
                    break ok;
                }
            };
            if !placed {
                return false;
            }
            debug_assert_eq!(s.active[shop], shop);
            s.active_soa.set(shop, rooms[shop].bounds);
        }

        self.loop_center = Some(loop_center(rooms, &s.loop_rooms));

        s.branchable.clear();
        s.branchable.extend_from_slice(&s.loop_rooms);
        s.rooms_to_branch.clear();
        s.rooms_to_branch
            .extend_from_slice(&s.setup.multi_connections);
        s.rooms_to_branch
            .extend_from_slice(&s.setup.single_connections);
        weight_rooms(rooms, &mut s.branchable);

        let center = self.loop_center;
        if !create_branches(
            &self.regular,
            rooms,
            &mut s.active,
            &mut s.active_soa,
            &mut s.colliding,
            &mut s.branchable,
            &s.rooms_to_branch,
            &self.regular.branch_tunnel_chances,
            &mut s.chance_deck,
            &mut s.connecting_this_branch,
            depth,
            rng,
            move |_room| center,
        ) {
            return false;
        }

        find_neighbours(rooms, &s.active);
        add_extra_connections(rooms, &s.active, self.regular.extra_connection_chance, rng);
        compact_to_active_order(rooms, &s.active, &mut s.remap);
        true
    }
}

impl Builder for LoopBuilder {
    fn build_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        flat_driver::run_single_flat(
            flat_driver::BuilderMut::Loop(self),
            rooms,
            depth,
            rng,
            shop_size_hook,
        )
    }
}

#[inline]
fn angle_toward_center(center: Option<PointF>, room_center: PointF) -> Option<f32> {
    let center = center?;
    let mut to_center = angle_between_points(room_center, center);
    if to_center < 0.0 {
        to_center += 360.0;
    }
    Some(to_center)
}

#[inline]
#[allow(clippy::cast_precision_loss)]
fn random_angle_from_target(to_center: Option<f32>, rng: &mut RandomStack) -> f32 {
    const SCALE: f32 = 360.0_f32 / 16_777_216.0_f32;
    let Some(to_center) = to_center else {
        return rng.float_bound(360.0);
    };
    let generator = rng.current_generator();
    let state = generator.state();
    #[cfg(target_arch = "x86_64")]
    if let Some((angle, new_state)) =
        crate::builder_simd_x86::random_angle_from_target_x86(to_center, state)
    {
        generator.set_state(new_state);
        return angle;
    }
    let (m0, a0) = JUMP_32[0];
    let (m1, a1) = JUMP_32[1];
    let (m2, a2) = JUMP_32[2];
    let (m3, a3) = JUMP_32[3];
    let (m4, a4) = JUMP_32[4];
    let s0 = state.wrapping_mul(m0).wrapping_add(a0) & LCG_MASK;
    let s1 = state.wrapping_mul(m1).wrapping_add(a1) & LCG_MASK;
    let s2 = state.wrapping_mul(m2).wrapping_add(a2) & LCG_MASK;
    let s3 = state.wrapping_mul(m3).wrapping_add(a3) & LCG_MASK;
    let s4 = state.wrapping_mul(m4).wrapping_add(a4) & LCG_MASK;
    generator.set_state(s4);
    #[allow(clippy::cast_possible_truncation)]
    let mut current = ((s0 >> 24) as u32 as f32) * SCALE;
    let mut cur_diff = (to_center - current).abs();
    for s in [s1, s2, s3, s4] {
        #[allow(clippy::cast_possible_truncation)]
        let new_angle = ((s >> 24) as u32 as f32) * SCALE;
        let new_diff = (to_center - new_angle).abs();
        if new_diff < cur_diff {
            current = new_angle;
            cur_diff = new_diff;
        }
    }
    current
}

/// The regular-level two-loop/figure-eight builder.
#[derive(Clone, Debug, PartialEq)]
pub struct FigureEightBuilder {
    pub regular: RegularBuilder,
    curve_exponent: i32,
    curve_intensity: f32,
    curve_offset: f32,
    landmark_room: Option<RoomId>,
    first_loop: Vec<RoomId>,
    second_loop: Vec<RoomId>,
    first_loop_center: Option<PointF>,
    second_loop_center: Option<PointF>,
}

impl Default for FigureEightBuilder {
    fn default() -> Self {
        Self {
            regular: RegularBuilder::default(),
            curve_exponent: 0,
            curve_intensity: 1.0,
            curve_offset: 0.0,
            landmark_room: None,
            first_loop: Vec::new(),
            second_loop: Vec::new(),
            first_loop_center: None,
            second_loop_center: None,
        }
    }
}

impl FigureEightBuilder {
    #[must_use]
    pub fn set_loop_shape(mut self, exponent: i32, intensity: f32, offset: f32) -> Self {
        self.curve_exponent = exponent.wrapping_abs();
        self.curve_intensity = intensity % 1.0;
        self.curve_offset = offset % 0.5;
        self
    }

    #[must_use]
    pub fn set_landmark_room(mut self, room: RoomId) -> Self {
        self.landmark_room = Some(room);
        self
    }

    #[must_use]
    pub fn set_path_variance(mut self, variance: f32) -> Self {
        self.regular = self.regular.set_path_variance(variance);
        self
    }

    #[must_use]
    pub fn set_path_length(mut self, length: f32, jitter: &[f32]) -> Self {
        self.regular = self.regular.set_path_length(length, jitter);
        self
    }

    #[must_use]
    pub fn set_tunnel_length(mut self, path: &[f32], branch: &[f32]) -> Self {
        self.regular = self.regular.set_tunnel_length(path, branch);
        self
    }

    #[must_use]
    pub fn set_extra_connection_chance(mut self, chance: f32) -> Self {
        self.regular = self.regular.set_extra_connection_chance(chance);
        self
    }

    #[inline]
    fn target_angle(&self, percent_along: f32) -> f32 {
        target_angle_fast(
            self.curve_exponent,
            self.curve_intensity,
            self.curve_offset,
            percent_along,
        )
    }
}

impl FigureEightBuilder {
    /// Runs a single attempt directly over a caller-owned [`BuilderGraphScratch`]
    /// (zero heap allocations on retries).
    ///
    /// # Errors
    ///
    /// Returns [`FlatFallback`] when the room graph exceeds flat capacity (`>48`
    /// rooms or `>16` neighbours/connections per room), leaving `rng` and
    /// `landmark_room` restored for transparent legacy fallback.
    pub fn build_with_scratch(
        &mut self,
        scratch: &mut BuilderGraphScratch,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> Result<bool, FlatFallback> {
        flat_driver::run_single_with_scratch(
            flat_driver::BuilderMut::FigureEight(self),
            scratch,
            depth,
            rng,
            shop_size_hook,
        )
    }

    /// Exports the current [`BuilderGraphScratch`] into the 1:1 PR 3 WGSL
    /// [`FlatBuilderGraph`] ABI.
    #[must_use]
    pub fn export_flat_graph(
        &self,
        scratch: &BuilderGraphScratch,
        rng_state: u64,
        depth: u32,
        build_ok: bool,
        needs_cpu_fallback: bool,
        attempts: u32,
    ) -> FlatBuilderGraph {
        export_flat_builder_graph(
            scratch,
            rng_state,
            depth,
            BUILDER_KIND_FIGURE_EIGHT,
            self.curve_intensity,
            self.curve_offset,
            build_ok,
            needs_cpu_fallback,
            attempts,
        )
    }

    pub(crate) fn build_legacy_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        let mut guard = ScratchGuard::acquire();
        let s = &mut guard.0;
        // Tunnel rooms pushed mid-build would otherwise regrow the room list
        // (and memcpy the large `Room` structs) several times per attempt.
        rooms.reserve(64);
        clear_all_connections(rooms);
        let initial_len = rooms.len();
        s.active.clear();
        s.active.extend(0..initial_len);
        self.regular
            .setup_rooms_into(rooms, &s.active, rng, &mut s.setup);
        let Some(entrance) = s.setup.entrance else {
            return false;
        };

        if self.landmark_room.is_none() {
            for &room in &s.setup.main_path_rooms {
                let replace = if let Some(landmark) = self.landmark_room {
                    rooms[landmark]
                        .min_width()
                        .wrapping_mul(rooms[landmark].min_height())
                        < rooms[room]
                            .min_width()
                            .wrapping_mul(rooms[room].min_height())
                } else {
                    true
                };
                if rooms[room].max_connections(Direction::All) >= 4 && replace {
                    self.landmark_room = Some(room);
                }
            }
            if !s.setup.multi_connections.is_empty() {
                s.setup
                    .main_path_rooms
                    .push(s.setup.multi_connections.remove(0));
            }
        }
        let Some(landmark) = self.landmark_room else {
            return false;
        };
        remove_first(&mut s.setup.main_path_rooms, landmark);
        remove_first(&mut s.setup.multi_connections, landmark);

        let mut start_angle = rng.float_between(0.0, 360.0);
        let mut rooms_on_first_loop = s.setup.main_path_rooms.len() / 2;
        if s.setup.main_path_rooms.len() % 2 == 1 {
            rooms_on_first_loop +=
                usize::try_from(rng.int_bound(2)).expect("Random.Int is non-negative");
        }

        s.rooms_to_loop.clear();
        s.rooms_to_loop.extend_from_slice(&s.setup.main_path_rooms);
        s.first_temp.clear();
        s.first_temp.push(landmark);
        s.first_temp
            .extend_from_slice(&s.rooms_to_loop[..rooms_on_first_loop]);
        let entrance_index = (s.first_temp.len() + 1) / 2;
        s.first_temp.insert(entrance_index, entrance);

        s.tunnel_deck.clear();
        s.tunnel_deck
            .extend_from_slice(&self.regular.path_tunnel_chances);
        self.first_loop.clear();
        for idx in 0..s.first_temp.len() {
            let room = s.first_temp[idx];
            self.first_loop.push(room);
            let tunnels =
                selected_chance(&mut s.tunnel_deck, &self.regular.path_tunnel_chances, rng);
            s.tunnel_deck[tunnels] -= 1.0;
            for _ in 0..tunnels {
                let tunnel = append_pending(rooms, create_connection_room(depth, rng));
                self.first_loop.push(tunnel);
            }
        }

        s.second_temp.clear();
        s.second_temp.push(landmark);
        s.second_temp
            .extend_from_slice(&s.rooms_to_loop[rooms_on_first_loop..]);
        if let Some(exit) = s.setup.exit {
            let exit_index = (s.second_temp.len() + 1) / 2;
            s.second_temp.insert(exit_index, exit);
        }
        self.second_loop.clear();
        for idx in 0..s.second_temp.len() {
            let room = s.second_temp[idx];
            self.second_loop.push(room);
            let tunnels =
                selected_chance(&mut s.tunnel_deck, &self.regular.path_tunnel_chances, rng);
            s.tunnel_deck[tunnels] -= 1.0;
            for _ in 0..tunnels {
                let tunnel = append_pending(rooms, create_connection_room(depth, rng));
                self.second_loop.push(tunnel);
            }
        }

        rooms[landmark].set_size(rng);
        rooms[landmark].set_position(0, 0);
        s.active_soa
            .fill_from_iter(s.active.iter().map(|&id| rooms[id].bounds));

        let mut previous = landmark;
        let first_len = self.first_loop.len();
        for index in 1..first_len {
            let room = self.first_loop[index];
            #[allow(clippy::cast_precision_loss)]
            let percent = index as f32 / first_len as f32;
            let target = start_angle + self.target_angle(percent);
            if !place_room_soa_bool(
                rooms,
                &s.active_soa,
                &mut s.colliding,
                previous,
                room,
                target,
                rng,
                &mut |_, _| {},
            ) {
                return false;
            }
            previous = room;
            if room < initial_len {
                debug_assert_eq!(s.active[room], room);
                s.active_soa.set(room, rooms[room].bounds);
            } else {
                debug_assert!(!s.active.contains(&room));
                s.active.push(room);
                s.active_soa.push(rooms[room].bounds);
            }
        }
        while !connect_rooms(rooms, previous, landmark, rng) {
            let tunnel = append_pending(rooms, create_connection_room(depth, rng));
            let target = angle_between_rooms(rooms, previous, landmark);
            if !place_room_soa_bool(
                rooms,
                &s.active_soa,
                &mut s.colliding,
                previous,
                tunnel,
                target,
                rng,
                &mut |_, _| {},
            ) {
                return false;
            }
            self.first_loop.push(tunnel);
            s.active.push(tunnel);
            s.active_soa.push(rooms[tunnel].bounds);
            previous = tunnel;
        }

        previous = landmark;
        start_angle += 180.0;
        let second_len = self.second_loop.len();
        for index in 1..second_len {
            let room = self.second_loop[index];
            #[allow(clippy::cast_precision_loss)]
            let percent = index as f32 / second_len as f32;
            let target = start_angle + self.target_angle(percent);
            if !place_room_soa_bool(
                rooms,
                &s.active_soa,
                &mut s.colliding,
                previous,
                room,
                target,
                rng,
                &mut |_, _| {},
            ) {
                return false;
            }
            previous = room;
            if room < initial_len {
                debug_assert_eq!(s.active[room], room);
                s.active_soa.set(room, rooms[room].bounds);
            } else {
                debug_assert!(!s.active.contains(&room));
                s.active.push(room);
                s.active_soa.push(rooms[room].bounds);
            }
        }
        while !connect_rooms(rooms, previous, landmark, rng) {
            let tunnel = append_pending(rooms, create_connection_room(depth, rng));
            let target = angle_between_rooms(rooms, previous, landmark);
            if !place_room_soa_bool(
                rooms,
                &s.active_soa,
                &mut s.colliding,
                previous,
                tunnel,
                target,
                rng,
                &mut |_, _| {},
            ) {
                return false;
            }
            self.second_loop.push(tunnel);
            s.active.push(tunnel);
            s.active_soa.push(rooms[tunnel].bounds);
            previous = tunnel;
        }

        if let Some(shop) = s.setup.shop {
            debug_assert_eq!(s.active[shop], shop);
            let entrance_bounds = rooms[entrance].bounds;
            let entrance_center = room_center_f(entrance_bounds);
            let max_size = rooms[shop].max_width().max(rooms[shop].max_height());
            let mut tries = 10;
            let placed = loop {
                let target = rng.float_bound(360.0);
                let ok = place_room_prepared_soa(
                    rooms,
                    &s.active_soa,
                    &mut s.colliding,
                    entrance,
                    entrance_bounds,
                    entrance_center,
                    shop,
                    max_size,
                    target,
                    rng,
                    shop_size_hook,
                );
                // Keep active_soa synced even after a failed try that resized
                // and shifted the shop before `connect_rooms` failed.
                s.active_soa.set(shop, rooms[shop].bounds);
                tries -= 1;
                if ok || tries < 0 {
                    break ok;
                }
            };
            if !placed {
                return false;
            }
        }

        self.first_loop_center = Some(loop_center(rooms, &self.first_loop));
        self.second_loop_center = Some(loop_center(rooms, &self.second_loop));

        s.branchable.clear();
        s.branchable.extend_from_slice(&self.first_loop);
        s.branchable.extend_from_slice(&self.second_loop);
        remove_first(&mut s.branchable, landmark);
        s.rooms_to_branch.clear();
        s.rooms_to_branch
            .extend_from_slice(&s.setup.multi_connections);
        s.rooms_to_branch
            .extend_from_slice(&s.setup.single_connections);
        weight_rooms(rooms, &mut s.branchable);

        let first_loop = &self.first_loop;
        let mut first_loop_mask = 0_u64;
        let mut all_maskable = true;
        for &id in first_loop {
            if id < 64 {
                first_loop_mask |= 1_u64 << id;
            } else {
                all_maskable = false;
            }
        }
        let first_center = self.first_loop_center;
        let second_center = self.second_loop_center;
        if !create_branches(
            &self.regular,
            rooms,
            &mut s.active,
            &mut s.active_soa,
            &mut s.colliding,
            &mut s.branchable,
            &s.rooms_to_branch,
            &self.regular.branch_tunnel_chances,
            &mut s.chance_deck,
            &mut s.connecting_this_branch,
            depth,
            rng,
            move |room| {
                let in_first = if all_maskable && room < 64 {
                    (first_loop_mask >> room) & 1 != 0
                } else {
                    first_loop.contains(&room)
                };
                if in_first {
                    first_center
                } else {
                    second_center
                }
            },
        ) {
            return false;
        }

        find_neighbours(rooms, &s.active);
        add_extra_connections(rooms, &s.active, self.regular.extra_connection_chance, rng);
        compact_to_active_order(rooms, &s.active, &mut s.remap);
        true
    }
}

impl Builder for FigureEightBuilder {
    fn build_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        flat_driver::run_single_flat(
            flat_driver::BuilderMut::FigureEight(self),
            rooms,
            depth,
            rng,
            shop_size_hook,
        )
    }
}

fn loop_center(rooms: &[Room], loop_rooms: &[RoomId]) -> PointF {
    let mut center = PointF::default();
    for &room in loop_rooms {
        let bounds = rooms[room].bounds;
        #[allow(clippy::cast_precision_loss)]
        {
            center.x += bounds.left.wrapping_add(bounds.right) as f32 / 2.0;
            center.y += bounds.top.wrapping_add(bounds.bottom) as f32 / 2.0;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    {
        center.x /= loop_rooms.len() as f32;
        center.y /= loop_rooms.len() as f32;
    }
    center
}

/// `RegularLevel.builder()` for v3.3.8. The builder choice and its two shape
/// draws happen before initial rooms are constructed.
#[derive(Clone, Debug, PartialEq)]
pub enum RegularLevelBuilder {
    Loop(LoopBuilder),
    FigureEight(FigureEightBuilder),
}

impl RegularLevelBuilder {
    /// The shared `RegularLevel.builder()` implementation used by all five
    /// main-dungeon regions.
    #[must_use]
    pub fn for_regular_level(rng: &mut RandomStack) -> Self {
        Self::for_sewer_level(rng)
    }

    /// Consumes the exact RNG draws of [`Self::for_regular_level`] without
    /// allocating builder parameter vectors (for `SeedPreview`).
    #[inline]
    pub(crate) fn skip_for_regular_level(rng: &mut RandomStack) {
        let steps = if rng.int_bound(2) == 0 { 2 } else { 1 };
        rng.current_generator().advance(steps);
    }

    /// Backward-compatible name retained for the original Sewer graph slice.
    #[must_use]
    pub fn for_sewer_level(rng: &mut RandomStack) -> Self {
        if rng.int_bound(2) == 0 {
            Self::Loop(LoopBuilder::default().set_loop_shape(
                2,
                rng.float_between(0.0, 0.65),
                rng.float_between(0.0, 0.50),
            ))
        } else {
            Self::FigureEight(FigureEightBuilder::default().set_loop_shape(
                2,
                rng.float_between(0.3, 0.8),
                0.0,
            ))
        }
    }

    #[must_use]
    pub const fn kind(&self) -> BuilderKind {
        match self {
            Self::Loop(_) => BuilderKind::Loop,
            Self::FigureEight(_) => BuilderKind::FigureEight,
        }
    }

    /// Runs a single attempt over a caller-owned [`BuilderGraphScratch`].
    ///
    /// # Errors
    ///
    /// Returns [`FlatFallback`] if the graph exceeds flat scratch capacity.
    pub fn build_with_scratch(
        &mut self,
        scratch: &mut BuilderGraphScratch,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> Result<bool, FlatFallback> {
        match self {
            Self::Loop(b) => b.build_with_scratch(scratch, depth, rng, shop_size_hook),
            Self::FigureEight(b) => b.build_with_scratch(scratch, depth, rng, shop_size_hook),
        }
    }

    /// Runs the full retry loop on a reusable [`BuilderGraphScratch`] using
    /// 4-store `reset_for_retry()`, flushing into `out_rooms` once on success.
    ///
    /// Returns `(attempts, stayed_flat)` with transparent lossless fallback to
    /// legacy `Vec<Room>` building if an extreme seed exceeds flat capacity.
    pub fn build_until_success_with_scratch(
        &mut self,
        initial_rooms: &[Room],
        scratch: &mut BuilderGraphScratch,
        out_rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> (u32, bool) {
        flat_driver::build_until_success_flat(
            self,
            initial_rooms,
            scratch,
            out_rooms,
            depth,
            rng,
            shop_size_hook,
        )
    }

    /// Runs the full retry loop directly on caller-owned `BuilderGraphScratch`
    /// and SIMD collision buffers with zero TLS `mem::take`.
    pub(crate) fn build_until_success_with_buffers(
        &mut self,
        initial_rooms: &[Room],
        scratch: &mut BuilderGraphScratch,
        active_soa: &mut CollisionSoa,
        loop_soa: &mut CollisionSoa,
        colliding: &mut Vec<u64>,
        out_rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> (u32, bool) {
        flat_driver::build_until_success_flat_with_soa(
            self,
            initial_rooms,
            scratch,
            active_soa,
            loop_soa,
            colliding,
            out_rooms,
            depth,
            rng,
            shop_size_hook,
        )
    }

    /// Exports the built [`BuilderGraphScratch`] into the 1:1 PR 3 WGSL
    /// [`FlatBuilderGraph`] ABI.
    #[must_use]
    pub fn export_flat_graph(
        &self,
        scratch: &BuilderGraphScratch,
        rng_state: u64,
        depth: u32,
        build_ok: bool,
        needs_cpu_fallback: bool,
        attempts: u32,
    ) -> FlatBuilderGraph {
        match self {
            Self::Loop(b) => b.export_flat_graph(
                scratch,
                rng_state,
                depth,
                build_ok,
                needs_cpu_fallback,
                attempts,
            ),
            Self::FigureEight(b) => b.export_flat_graph(
                scratch,
                rng_state,
                depth,
                build_ok,
                needs_cpu_fallback,
                attempts,
            ),
        }
    }

    #[cfg(test)]
    pub(crate) fn build_legacy_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        match self {
            Self::Loop(b) => b.build_legacy_with_shop_size_hook(rooms, depth, rng, shop_size_hook),
            Self::FigureEight(b) => {
                b.build_legacy_with_shop_size_hook(rooms, depth, rng, shop_size_hook)
            }
        }
    }
}

/// The builder class a floor's room graph was laid out with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuilderKind {
    /// `LoopBuilder`.
    Loop,
    /// `FigureEightBuilder`.
    FigureEight,
}

impl BuilderKind {
    #[must_use]
    pub const fn stable_id(self) -> &'static str {
        match self {
            Self::Loop => "loop",
            Self::FigureEight => "figure_eight",
        }
    }
}

impl Builder for RegularLevelBuilder {
    fn build_with_shop_size_hook(
        &mut self,
        rooms: &mut Vec<Room>,
        depth: u32,
        rng: &mut RandomStack,
        shop_size_hook: &mut dyn FnMut(&mut Room, &mut RandomStack),
    ) -> bool {
        match self {
            Self::Loop(builder) => {
                builder.build_with_shop_size_hook(rooms, depth, rng, shop_size_hook)
            }
            Self::FigureEight(builder) => {
                builder.build_with_shop_size_hook(rooms, depth, rng, shop_size_hook)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{
        RoomConnection, RoomKind, SizeCategory, StandardRoomKind, create_entrance_room,
        create_exit_room, create_standard_room,
    };

    fn basic_rooms(depth: u32, rng: &mut RandomStack) -> Vec<Room> {
        let mut rooms = vec![
            create_entrance_room(depth, rng),
            create_exit_room(depth, rng),
        ];
        for remaining_value in (1..=5).rev() {
            let mut room = create_standard_room(depth, rng);
            assert!(room.set_size_category_for_value(remaining_value.min(3), rng));
            rooms.push(room);
        }
        rooms
    }

    #[test]
    fn free_space_clips_against_closest_collision() {
        let mut rng = RandomStack::with_base_seed(1);
        let mut rooms = vec![
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
        ];
        rooms[0].bounds = Rect::new(-8, -2, -4, 2);
        rooms[1].bounds = Rect::new(4, -2, 8, 2);
        let space = find_free_space(Point::new(0, 0), &rooms, &[0, 1], 10, &mut rng);
        assert_eq!(space, Rect::new(-4, -10, 4, 10));
    }

    #[test]
    fn place_room_positions_and_connects_inclusive_rectangles() {
        let mut rng = RandomStack::with_base_seed(0x55aa);
        let mut rooms = vec![
            Room::connection(ConnectionRoomKind::Tunnel),
            Room::connection(ConnectionRoomKind::Tunnel),
        ];
        assert!(rooms[0].force_size(5, 5, &mut rng));
        rooms[0].set_position(0, 0);
        let angle = place_room(&mut rooms, &[0], 0, 1, 90.0, &mut rng);
        assert_ne!(angle, -1.0);
        assert_eq!(rooms[1].bounds.left, rooms[0].bounds.right);
        assert_eq!(rooms[0].connected[0].room, 1);
        assert_eq!(rooms[1].connected[0].room, 0);
    }

    #[test]
    fn loop_builder_returns_a_connected_positioned_graph() {
        let mut rng = RandomStack::with_base_seed(0);
        rng.push(0x1020_3040_5060_7080);
        let mut rooms = basic_rooms(2, &mut rng);
        rng.shuffle_list(&mut rooms);
        let mut builder = LoopBuilder::default();
        let mut attempts = 0;
        while !builder.build(&mut rooms, 2, &mut rng) {
            // A Java retry starts from clones of the initial room identities.
            rooms.retain(|room| !matches!(room.kind, RoomKind::Connection(_)));
            attempts += 1;
            assert!(attempts < 200);
        }
        assert!(rooms.iter().all(|room| !room.bounds.is_empty()));
        assert!(rooms.iter().all(|room| !room.connected.is_empty()));
        for (id, room) in rooms.iter().enumerate() {
            for RoomConnection { room: other, .. } in &room.connected {
                assert!(rooms[*other].connection_to(id).is_some());
            }
        }
    }

    #[test]
    fn loop_builder_matches_pinned_java_room_graph() {
        // Re-pinned from the v4.0.0 port after whole-floor parity with the
        // official 4.0.0-BETA-3 JAR (findFreeSpace now ranks collisions by
        // float Euclidean distance). This covers failed-build retries, Java list
        // shuffle order, tunnel decks, placement, closure, neighbours, and
        // connection insertion order.
        let mut rng = RandomStack::with_base_seed(0);
        rng.push(0x1020_3040_5060_7080);
        let mut rooms = vec![
            create_entrance_room(2, &mut rng),
            create_exit_room(2, &mut rng),
        ];
        let mut used_value = 0_i32;
        while used_value < 5 {
            let room = loop {
                let mut candidate = create_standard_room(2, &mut rng);
                if candidate.set_size_category_for_value(5 - used_value, &mut rng) {
                    break candidate;
                }
            };
            used_value += room.size_factor();
            rooms.push(room);
        }
        rng.shuffle_list(&mut rooms);
        let initial_count = rooms.len();
        let mut builder = LoopBuilder::default();
        let mut attempts = 1;
        while !builder.build(&mut rooms, 2, &mut rng) {
            rooms.truncate(initial_count);
            attempts += 1;
            assert!(attempts < 20, "builder did not converge");
        }
        assert_eq!(attempts, 3);

        let actual: Vec<_> = rooms
            .iter()
            .map(|room| {
                (
                    room.kind,
                    room.size_category,
                    room.bounds,
                    room.connected
                        .iter()
                        .map(|connection| connection.room)
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(
            actual,
            vec![
                (
                    RoomKind::Exit(StandardRoomKind::CircleBasin),
                    Some(SizeCategory::Large),
                    Rect::new(-20, 5, -10, 17),
                    vec![6, 7],
                ),
                (
                    RoomKind::Entrance(StandardRoomKind::WaterBridge),
                    Some(SizeCategory::Normal),
                    Rect::new(0, 0, 7, 8),
                    vec![5, 2],
                ),
                (
                    RoomKind::Standard(StandardRoomKind::Ring),
                    Some(SizeCategory::Large),
                    Rect::new(-2, -9, 10, 0),
                    vec![9, 1],
                ),
                (
                    RoomKind::Standard(StandardRoomKind::SewerPipe),
                    Some(SizeCategory::Normal),
                    Rect::new(-12, -4, -6, 4),
                    vec![10],
                ),
                (
                    RoomKind::Standard(StandardRoomKind::Burned),
                    Some(SizeCategory::Normal),
                    Rect::new(-20, -6, -15, -2),
                    vec![7, 8, 10],
                ),
                (
                    RoomKind::Standard(StandardRoomKind::SewerPipe),
                    Some(SizeCategory::Normal),
                    Rect::new(-5, 8, 3, 16),
                    vec![1, 6],
                ),
                (
                    RoomKind::Connection(ConnectionRoomKind::Walkway),
                    None,
                    Rect::new(-10, 12, -5, 16),
                    vec![5, 0],
                ),
                (
                    RoomKind::Connection(ConnectionRoomKind::Tunnel),
                    None,
                    Rect::new(-20, -2, -18, 5),
                    vec![0, 4],
                ),
                (
                    RoomKind::Connection(ConnectionRoomKind::Tunnel),
                    None,
                    Rect::new(-15, -12, -8, -4),
                    vec![4, 9],
                ),
                (
                    RoomKind::Connection(ConnectionRoomKind::Tunnel),
                    None,
                    Rect::new(-8, -11, -2, -5),
                    vec![8, 2],
                ),
                (
                    RoomKind::Connection(ConnectionRoomKind::Tunnel),
                    None,
                    Rect::new(-15, -4, -12, 2),
                    vec![4, 3],
                ),
            ]
        );
        assert_eq!(rng.int(), -597_342_396);
    }

    /// The closest-collision scan orders squared distances instead of the
    /// `PointF.length()` values Java compares. That is only the same
    /// comparison while `f32(sqrt(n))` is strictly increasing in `n`, so pin
    /// the documented bound rather than trusting the arithmetic.
    #[test]
    #[allow(clippy::cast_possible_truncation)] // The narrowing under test.
    fn squares_below_the_documented_bound_order_like_their_roots() {
        let mut previous = f64::from(0_i32).sqrt() as f32;
        for square in 1..=MAX_EXACTLY_ORDERED_SQUARE {
            let root = f64::from(square).sqrt() as f32;
            assert!(
                root > previous,
                "sqrt({square}) does not exceed sqrt({}) once rounded to f32",
                square - 1
            );
            previous = root;
        }
        // And the bound is tight enough to be worth stating: just above it
        // the rounding does start merging neighbours.
        let mut merged = false;
        let mut previous = f64::from(MAX_EXACTLY_ORDERED_SQUARE).sqrt() as f32;
        for square in MAX_EXACTLY_ORDERED_SQUARE + 1..MAX_EXACTLY_ORDERED_SQUARE * 8 {
            let root = f64::from(square).sqrt() as f32;
            merged |= root == previous;
            previous = root;
        }
        assert!(merged, "the bound is far looser than documented");
    }
    #[test]
    fn empty_collision_skip_preserves_filtered_prefix_at_signed_extremes() {
        let values = [i32::MIN, -1, 0, 1, i32::MAX];
        let mut rectangles = Vec::new();
        for left in values {
            for right in values {
                for top in values {
                    for bottom in values {
                        rectangles.push(Rect::new(left, top, right, bottom));
                    }
                }
            }
        }
        let mut out = vec![Collision::default(); rectangles.len()];
        for &space in &rectangles {
            let expected: Vec<_> = rectangles
                .iter()
                .copied()
                .filter(|bounds| {
                    (space.left.max(bounds.left) < space.right.min(bounds.right))
                        && (space.top.max(bounds.top) < space.bottom.min(bounds.bottom))
                })
                .collect();
            let kept = filter_collisions::<true>(rectangles.iter().copied(), space, &mut out);
            assert_eq!(kept, expected.len());
            assert!(
                out[..kept]
                    .iter()
                    .map(|collision| collision.bounds)
                    .eq(expected)
            );
        }
        // Reuse a larger buffer with decreasing, empty, and growing lists.
        for length in [625, 0, 1, 65, 2, 512, 0, 4] {
            let input = &rectangles[..length];
            let space = Rect::new(-2, -2, 2, 2);
            let expected: Vec<_> = input
                .iter()
                .copied()
                .filter(|bounds| {
                    (space.left.max(bounds.left) < space.right.min(bounds.right))
                        && (space.top.max(bounds.top) < space.bottom.min(bounds.bottom))
                })
                .collect();
            let kept = filter_collisions::<true>(input.iter().copied(), space, &mut out);
            assert_eq!(kept, expected.len());
            assert!(
                out[..kept]
                    .iter()
                    .map(|collision| collision.bounds)
                    .eq(expected)
            );
        }
    }

    #[test]
    fn scratch_reuse_preserves_order_and_both_collision_paths() {
        let corners = [
            Rect::new(0, 0, 5, 5),
            Rect::new(-5, -5, 0, 0),
            Rect::new(0, -5, 5, 0),
            Rect::new(-5, 0, 0, 5),
            Rect::new(-2, 3, 2, 5),
        ];
        for seed in 0..64 {
            for count in [65, 0, 1, 21, 8, 64, 3] {
                let mut bounds: Vec<_> = (0..count)
                    .map(|index| match index % 9 {
                        5 => Rect::new(50, 50, 52, 52),
                        6 => Rect::new(2, 2, 2, 2),
                        _ => corners[index % corners.len()],
                    })
                    .collect();
                if count == 21 {
                    bounds[10] = Rect::new(-1, -1, 1, 1);
                }
                if count == 1 {
                    bounds[0] = Rect::new(50, 50, 52, 52);
                }
                if seed % 2 == 0 {
                    bounds.reverse();
                }
                let mut rooms: Vec<_> = bounds
                    .iter()
                    .map(|&bounds| {
                        let mut room = Room::connection(ConnectionRoomKind::Maze);
                        room.bounds = bounds;
                        room
                    })
                    .collect();
                rooms.push(Room::connection(ConnectionRoomKind::Maze));
                let ids: Vec<_> = (0..count).collect();
                for max_size in [8, 1_500_000_000] {
                    let start = Point::new(0, 0);
                    let space = Rect::new(-max_size, -max_size, max_size, max_size);
                    let mut reference = bounds.clone();
                    let mut expected_rng = RandomStack::with_base_seed(seed);
                    expected_rng.push(seed + 123);
                    let expected = free_space_from_collisions_reference(
                        start,
                        &mut reference,
                        space,
                        &mut expected_rng,
                    );
                    for collision in [CollisionBounds::Ids(&ids), CollisionBounds::Rects(&bounds)] {
                        let mut random = RandomStack::with_base_seed(seed);
                        random.push(seed + 123);
                        assert_eq!(
                            find_free_space_inner(start, &rooms, collision, max_size, &mut random),
                            expected
                        );
                        assert_eq!(random.current_generator(), expected_rng.current_generator());
                        random.pop();
                        let mut untouched = RandomStack::with_base_seed(seed);
                        assert_eq!(random.current_generator(), untouched.current_generator());
                    }
                }
            }
        }
    }

    #[test]
    fn filtering_preserves_invalid_id_panic_and_releases_scratch() {
        let mut room = Room::connection(ConnectionRoomKind::Maze);
        room.bounds = Rect::new(-1, -1, 1, 1);
        let rooms = [room];
        let mut random = RandomStack::with_base_seed(42);
        random.push(123);
        let expected = random.current_generator().clone();
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            find_free_space(Point::new(0, 0), &rooms, &[0, 1], 8, &mut random)
        }));
        assert!(failed.is_err());
        assert_eq!(random.current_generator(), &expected);
        assert_eq!(
            find_free_space(Point::new(0, 0), &rooms, &[0, 0], 8, &mut random),
            Rect::new(0, 0, 0, 0)
        );
        assert_eq!(random.current_generator(), &expected);
        random.pop();
        let mut untouched = RandomStack::with_base_seed(42);
        assert_eq!(random.current_generator(), untouched.current_generator());
    }

    #[test]
    fn soa_simd_free_space_matches_scalar_and_reference() {
        let mut rng = RandomStack::with_base_seed(0x50A_51D);
        let mut soa = CollisionSoa::new();
        let mut simd_buf = Vec::new();
        let mut scalar_buf = Vec::new();
        let mut colliding = Vec::new();
        // 512 randomized cases (<= 1,024 budget) covering unaligned lengths,
        // empty/padding rects, containment, and tie-break RNG.
        for case in 0..512 {
            let count = case % 45;
            let start = Point::new(rng.int_range(-30, 30), rng.int_range(-30, 30));
            let max_size = rng.int_range(1, 25);
            let space = Rect::new(
                start.x - max_size,
                start.y - max_size,
                start.x + max_size,
                start.y + max_size,
            );
            let bounds: Vec<Rect> = (0..count)
                .map(|idx| {
                    if idx % 7 == 0 {
                        Rect::new(0, 0, 0, 0)
                    } else {
                        let x = rng.int_range(-40, 40);
                        let y = rng.int_range(-40, 40);
                        Rect::new(x, y, x + rng.int_range(0, 18), y + rng.int_range(0, 18))
                    }
                })
                .collect();
            soa.fill_from_iter(bounds.iter().copied());
            // Exercise push / set (empty <-> non-empty & swap-remove) / truncate.
            soa.push(Rect::new(0, 0, 0, 0));
            soa.push(Rect::new(-100, -100, -90, -90));
            soa.set(count, Rect::new(100, 100, 110, 110));
            soa.set(count + 1, Rect::new(0, 0, 0, 0));
            if count > 0 {
                let saved = bounds[0];
                soa.set(0, Rect::new(0, 0, 0, 0));
                soa.set(0, saved);
            }
            soa.truncate(count);

            simd_buf.resize(count + FILTER_OUT_SLACK, 0_u64);
            scalar_buf.resize(count, 0_u64);
            let simd = filter_and_distance_keys_soa(&soa, start, space, &mut simd_buf);
            let scalar = crate::builder_simd::filter_and_distance_keys_scalar(
                &soa,
                start,
                space,
                &mut scalar_buf,
            );
            assert_eq!(simd, scalar, "case {case}");
            if let Some(kept) = simd {
                assert_eq!(&simd_buf[..kept], &scalar_buf[..kept], "case {case}");
            }

            let mut reference = bounds.clone();
            let seed = rng.long();
            let mut expected_rng = RandomStack::with_base_seed(seed);
            let mut actual_rng = RandomStack::with_base_seed(seed);
            let expected = free_space_from_collisions_reference(
                start,
                &mut reference,
                space,
                &mut expected_rng,
            );
            let actual =
                find_free_space_soa(start, &soa, max_size, &mut actual_rng, &mut colliding);
            assert_eq!(actual, expected, "case {case}");
            assert_eq!(
                actual_rng.current_generator(),
                expected_rng.current_generator(),
                "RNG mismatch on case {case}"
            );
            for dir in [
                Direction::Left,
                Direction::Top,
                Direction::Right,
                Direction::Bottom,
            ] {
                let mut dir_rng = RandomStack::with_base_seed(seed);
                let dir_actual = find_free_space_soa_dir(
                    start,
                    &soa,
                    max_size,
                    dir,
                    &mut dir_rng,
                    &mut colliding,
                );
                assert_eq!(dir_actual, expected, "half-space case {case} dir {dir:?}");
                assert_eq!(
                    dir_rng.current_generator(),
                    expected_rng.current_generator(),
                    "half-space RNG mismatch case {case} dir {dir:?}"
                );
            }
        }
    }

    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn fast_trig_and_curve_match_exact_bit_for_bit() {
        let mut rng = RandomStack::with_base_seed(0x7A17_A7A1);
        for _ in 0..512 {
            let fx = rng.int_range(-60, 60) as f32 * 0.5;
            let fy = rng.int_range(-60, 60) as f32 * 0.5;
            let tx = rng.int_range(-60, 60) as f32 * 0.5;
            let ty = rng.int_range(-60, 60) as f32 * 0.5;
            let from = PointF::new(fx, fy);
            let to = PointF::new(tx, ty);
            let fast = angle_between_points(from, to);
            let slope = f64::from((to.y - from.y) / (to.x - from.x));
            let exact = angle_between_points_exact(slope, from.x, to.x);
            assert_eq!(fast.to_bits(), exact.to_bits(), "atan {from:?}->{to:?}");

            for exp in 0..=2 {
                let intensity = rng.float_between(0.0, 0.99);
                let offset = rng.float_between(0.0, 0.50);
                let pct = rng.float_between(0.0, 1.0);
                let fast_t = target_angle_fast(exp, intensity, offset, pct);
                let pa = pct + offset;
                let exact_t =
                    target_angle_exact(exp, intensity, offset, pa, (1.0 - intensity) * pa);
                assert_eq!(fast_t.to_bits(), exact_t.to_bits(), "curve exp={exp}");
            }
        }
    }

    #[test]
    fn normalize_angle_matches_mod_360_for_builder_ranges() {
        let mut rng = RandomStack::with_base_seed(360);
        for case in 0..512 {
            let angle = match case {
                0 => 0.0_f32,
                1 => -0.0_f32,
                2 => 360.0_f32,
                3 => -360.0_f32,
                4 => 720.0_f32,
                5 => -180.5_f32,
                6 => 1080.25_f32,
                _ => rng.float_between(-1200.0, 1500.0),
            };
            let mut expected = angle % 360.0;
            if expected < 0.0 {
                expected += 360.0;
            }
            let actual = normalize_angle_360(angle);
            assert_eq!(actual, expected, "angle {angle}");
        }
    }
}
