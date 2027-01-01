//! Unified zero-allocation 5-region Tier-1 mob construction and spatial placement.
//!
//! Uses stack-allocated rotation queues, weighted standard-room lists, and spawn
//! buffers while preserving 100% bit-exact RNG consumption and `Level` mutations.

use crate::entrance_guard::FlatExclusion;
use crate::flat_engine::FlatFloorError;
use crate::flat_engine::floor_tier2::FlatSpatialRules;
use crate::geometry::{Point, terrain};
use crate::level::Level;
use crate::level_flags::trample_mob_grass;
use crate::level_prelude::Feeling;
use crate::prison_mobs::PrisonMobsError;
use crate::quests::QuestState;
use crate::rng::RandomStack;
use crate::room::{Room, RoomId};
use crate::run::GeneratorState;
use crate::sewer_mob_placement::{RoomCharacterRules, SewerMobsError};

const S: u8 = 1; // Sewer/Prison Thief, Caves DM-200, City Elemental
const G: u8 = 2; // City Golem

struct PlaceCtx<'a> {
    rooms: &'a [Room],
    exit_cell: usize,
    rules: &'a FlatSpatialRules<'a>,
    excl: FlatExclusion,
}

/// Zero-alloc 5-region Tier-1 mob placement. Returns `true` when the Prison
/// Wandmaker spawned on this floor (caller appends rewards in exact phase order).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_mobs_flat_zero_alloc(
    region: usize,
    level: &mut Level,
    rooms: &[Room],
    anchors: (RoomId, RoomId, usize, usize),
    rules: &FlatSpatialRules<'_>,
    quests: &mut QuestState,
    generator: &mut GeneratorState,
    rng: &mut RandomStack,
) -> Result<bool, FlatFloorError> {
    let (ent_room, exit_room, ent_cell, exit_cell) = anchors;
    debug_assert!(level.bits.active);
    if !level.bits.terrain_built {
        level.bits.build_terrain_flags(&level.map);
    }

    let depth = level.depth;
    let depth_u8 = u8::try_from(depth).expect("depth fits u8");
    let mut wandmaker_spawned = false;
    if region == 0 {
        if quests.ghost.try_begin_spawn(rng, depth_u8) {
            let cell = loop {
                let cell = level.point_to_cell(random_pt(&rooms[exit_room], 1, rng));
                if !level.bits.is_solid(cell) && level.bits.is_open_space(cell) && cell != exit_cell
                {
                    break cell;
                }
            };
            level.mark_mob(cell);
            quests
                .ghost
                .finish_spawn(rng, generator)
                .map_err(SewerMobsError)?;
        }
    } else if region == 1 && quests.wandmaker.begin_mob_spawn(depth_u8) {
        let cell = place_wandmaker(level, &rooms[ent_room], ent_cell, rng);
        level.mark_mob(cell);
        quests
            .wandmaker
            .finish_spawn(rng, generator)
            .map_err(PrisonMobsError)?;
        wandmaker_spawned = true;
    }

    let requested = mob_limit(depth, level.feeling == Feeling::Large, rng);
    let mut std_buf = [0_u8; 256];
    let mut std_len = 0_usize;
    for &room in &level.room_order {
        if rooms[room].is_standard() {
            let w = if rooms[room].is_entrance() {
                1_usize
            } else {
                usize::try_from(rooms[room].size_factor()).expect("positive size_factor")
            };
            let r_u8 = u8::try_from(room).expect("flat room id fits u8");
            std_buf[std_len..std_len + w].fill(r_u8);
            std_len += w;
        }
    }
    let std_rooms = &mut std_buf[..std_len];
    rng.shuffle_list(std_rooms);

    let excl = FlatExclusion::new(&level.bits, ent_cell, rooms[ent_room].bounds);
    let mut ctx = PlaceCtx {
        rooms,
        exit_cell,
        rules,
        excl,
    };
    let mut queue = StackMobQueue::default();
    let mut spawning_large = [false; 16];
    for slot in spawning_large.iter_mut().take(requested) {
        *slot = queue.create_mob_is_large(region, depth, rng);
    }

    let (mut room_idx, mut head) = (0_usize, 0_usize);
    while head < requested {
        if room_idx == std_rooms.len() {
            room_idx = 0;
        }
        let room = usize::from(std_rooms[room_idx]);
        room_idx += 1;
        let Some(c) = try_place(level, &mut ctx, room, spawning_large[head], rng) else {
            continue;
        };
        head += 1;
        level.mark_mob(c);
        if depth > 1 && head < requested && rng.int_bound(4) == 0 {
            if let Some(c2) = try_place(level, &mut ctx, room, spawning_large[head], rng) {
                head += 1;
                level.mark_mob(c2);
            }
        }
    }
    trample_mob_grass(level, None);
    Ok(wandmaker_spawned)
}

#[inline]
fn mob_limit(depth: u32, large: bool, rng: &mut RandomStack) -> usize {
    if depth == 1 {
        return 8;
    }
    let base = 3_i32 + i32::try_from(depth % 5).expect("rem fits i32") + rng.int_bound(3);
    if large {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        {
            (base as f32 * 1.33_f32).ceil() as usize
        }
    } else {
        usize::try_from(base).expect("mob limit positive")
    }
}

#[derive(Default)]
struct StackMobQueue {
    tags: [u8; 10],
    head: usize,
    len: usize,
}

impl StackMobQueue {
    fn create_mob_is_large(&mut self, region: usize, depth: u32, rng: &mut RandomStack) -> bool {
        if self.head == self.len {
            self.refill(region, depth, rng);
        }
        let tag = self.tags[self.head];
        self.head += 1;
        let is_large = match (region, tag) {
            (0 | 1, S) => {
                let _ = rng.int_bound(2);
                false
            }
            (2, S) | (3, G) => {
                let _ = rng.int_bound(2);
                true
            }
            (3, S) => {
                let _ = rng.normal_int_range(3, 5);
                false
            }
            _ => false,
        };
        let _ = rng.int_bound(6);
        is_large
    }

    fn refill(&mut self, region: usize, depth: u32, rng: &mut RandomStack) {
        // Packed `0x00LL_SS_GG` per non-boss floor: `len`, `S` bitmask, `G` bitmask.
        const ROT: [u32; 20] = [
            0x04_00_00, 0x05_00_00, 0x07_00_00, 0x06_00_00, 0x05_08_00, 0x06_08_00, 0x08_04_00,
            0x08_02_00, 0x05_00_00, 0x06_00_00, 0x08_80_00, 0x08_C0_00, 0x05_08_00, 0x05_06_00,
            0x07_02_40, 0x08_01_E0, 0x03_00_00, 0x02_00_00, 0x04_00_00, 0x06_00_00,
        ];
        self.head = 0;
        let sub = (depth as usize - 1) % 5;
        if region == 2 {
            for _ in 0..(if sub < 2 { 1 } else { 2 }) {
                let _ = rng.float();
            }
        } else if region == 3 {
            for _ in 0..(if sub == 1 { 2 } else { 1 }) {
                if rng.float() >= 0.02_f32 * rng.trinket.exotic_multiplier() {
                    let _ = rng.float();
                }
            }
        }
        let [g_mask, s_mask, base_len, _] = ROT[region * 4 + sub].to_le_bytes();
        let mut len = usize::from(base_len);
        for (i, slot) in self.tags.iter_mut().enumerate().take(len) {
            let bit = 1_u8 << i;
            *slot = if (s_mask & bit) != 0 {
                S
            } else if (g_mask & bit) != 0 {
                G
            } else {
                0
            };
        }
        if matches!(depth, 4 | 9 | 14 | 19) && rng.float() < 0.025_f32 {
            self.tags[len] = u8::from(depth == 4) * S;
            len += 1;
        }
        // One variant roll per entry, independent of the mob tag.
        let random = rng.current_generator();
        let (m, a) = crate::rng::JUMP_32[len - 1];
        random.set_state(random.state().wrapping_mul(m).wrapping_add(a));
        rng.shuffle_list(&mut self.tags[..len]);
        self.len = len;
    }
}

fn place_wandmaker(level: &Level, ent: &Room, ent_cell: usize, rng: &mut RandomStack) -> usize {
    let (mut tries, mut dist, w) = (0_i32, 2_i32, level.width());
    loop {
        if tries > 30 && dist > 0 {
            tries = 0;
            dist -= 1;
        }
        let cell = level.point_to_cell(random_pt(ent, dist, rng));
        let x = i32::try_from(cell).expect("flat cell fits i32");
        let adj_door = [-w, -1, 1, w].iter().any(|&o| {
            let nb = usize::try_from(x.wrapping_add(o)).expect("in-bounds nb");
            level.map.cells[nb] == terrain::DOOR
        });
        let invalid = cell == ent_cell
            || level.bits.is_solid(cell)
            || adj_door
            || level.has_trap(cell)
            || !level.bits.is_passable(cell)
            || level.map.cells[cell] == terrain::EMPTY_SP;
        tries += 1;
        if !invalid {
            return cell;
        }
    }
}

#[inline]
fn try_place(
    level: &Level,
    ctx: &mut PlaceCtx<'_>,
    room: RoomId,
    is_large: bool,
    rng: &mut RandomStack,
) -> Option<usize> {
    let (mut tries, sel) = (30_i32, &ctx.rooms[room]);
    loop {
        let pt = random_pt(sel, 1, rng);
        // Java samples one final point when the retry counter expires.
        // Its validity cannot change the outcome.
        tries -= 1;
        if tries < 0 {
            return None;
        }
        let bits = &level.bits;
        let x = pt.x.cast_unsigned() as usize;
        let y = pt.y.cast_unsigned() as usize;
        let occupied = bits.mob[y] | bits.trap[y] | bits.plant[y] | bits.solid[y];
        let space = if is_large {
            bits.open_space[y]
        } else {
            u64::MAX
        };
        if bits.passable[y] & space & !occupied & (1_u64 << x) == 0 {
            continue;
        }
        let cell = y * bits.width + x;
        if cell != ctx.exit_cell
            && !ctx.excl.is_blocked(&level.map, bits, pt, cell)
            && ctx.rules.can_place_character(level, ctx.rooms, room, pt)
        {
            return Some(cell);
        }
    }
}

#[inline]
fn random_pt(room: &Room, margin: i32, rng: &mut RandomStack) -> Point {
    Point::new(
        rng.int_range(room.bounds.left + margin, room.bounds.right - margin),
        rng.int_range(room.bounds.top + margin, room.bounds.bottom - margin),
    )
}
