//! Exact spatial orchestration for v3.3.8 `SewerLevel.createMobs()`.
//!
//! Mob class rotations and constructor draws live in [`crate::mobs`]. This
//! layer preserves Ghost placement, weighted/shuffled standard-room traversal,
//! entrance exclusion maps, 31-attempt placement loops, pending-mob reuse, and
//! the same-room second-spawn branch.

use std::fmt;

use crate::entrance_guard::EntranceExclusion;
use crate::geometry::Point;
use crate::level::{Level, TrapKind};
use crate::level_flags::{FloorFlagsRef, LevelFlags, trample_mob_grass};
use crate::mobs::{ConstructedSewerMob, MobQueue};
use crate::quests::{GhostQuest, QuestError};
use crate::rng::RandomStack;
use crate::room::{Room, RoomId};
use crate::run::GeneratorState;

/// Class-specific `Room.canPlaceCharacter` behavior retained by a concrete
/// room dispatcher after painting (notably `StandardBridgeRoom.spaceRect`).
pub trait RoomCharacterRules {
    fn can_place_character(
        &self,
        level: &Level,
        rooms: &[Room],
        room: RoomId,
        point: Point,
    ) -> bool;
}

/// One ordinary mob after successful spatial placement.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PlacedSewerMob {
    pub mob: ConstructedSewerMob,
    pub cell: usize,
}

/// Complete generation-visible result of the Sewer mob phase.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SewerMobsResult {
    pub requested_count: u32,
    pub ghost_cell: Option<usize>,
    pub mobs: Vec<PlacedSewerMob>,
    /// The queue can remain partially consumed when the requested count is not
    /// an exact multiple of its rotation size; respawns reuse this state.
    pub remaining_rotation: Vec<crate::mobs::SewerMobKind>,
}

/// Typed failure from Ghost reward generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SewerMobsError(pub QuestError);

impl fmt::Display for SewerMobsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::error::Error for SewerMobsError {}

impl From<QuestError> for SewerMobsError {
    fn from(value: QuestError) -> Self {
        Self(value)
    }
}

/// `RegularLevel.mobLimit()` for ordinary Sewer floors. Depth one bypasses
/// this result and places its fixed eight-mob tutorial population.
///
/// # Panics
///
/// Panics outside Sewer depths 1 through 4.
#[must_use]
pub fn sewer_mob_limit(depth: u32, large: bool, random: &mut RandomStack) -> u32 {
    assert!((1..=4).contains(&depth), "Sewer depths are 1..=4");
    if depth == 1 {
        return 0;
    }
    let base = 3_i32
        .wrapping_add(i32::try_from(depth % 5).unwrap_or_default())
        .wrapping_add(random.int_bound(3));
    if large {
        #[allow(clippy::cast_precision_loss)]
        let scaled = (base as f32 * 1.33_f32).ceil();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let result = scaled as u32;
        result
    } else {
        u32::try_from(base).unwrap_or_default()
    }
}

/// Mirrors `SewerLevel.createMobs()` and its `RegularLevel` superclass.
/// `flags` must have been built after painting and `level.room_order` must be
/// the painter-mutated Java room-list order.
///
/// # Panics
///
/// Panics for malformed painted levels (missing room order, invalid cells, or
/// no standard room capable of accepting the canonical finite population).
///
/// # Errors
///
/// Returns a typed error only if Ghost reward generation sees corrupted
/// generator state or an invalid scheduling boundary.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn create_sewer_mobs<R: RoomCharacterRules>(
    level: &mut Level,
    flags: &mut LevelFlags,
    rooms: &[Room],
    entrance_room: RoomId,
    exit_room: RoomId,
    entrance_cell: usize,
    exit_cell: usize,
    rules: &R,
    ghost: &mut GhostQuest,
    generator: &mut GeneratorState,
    random: &mut RandomStack,
) -> Result<SewerMobsResult, SewerMobsError> {
    create_sewer_mobs_inner(
        level,
        Some(flags),
        rooms,
        entrance_room,
        exit_room,
        entrance_cell,
        exit_cell,
        rules,
        ghost,
        generator,
        random,
    )
}

#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) fn create_sewer_mobs_flat<R: RoomCharacterRules>(
    level: &mut Level,
    rooms: &[Room],
    entrance_room: RoomId,
    exit_room: RoomId,
    entrance_cell: usize,
    exit_cell: usize,
    rules: &R,
    ghost: &mut GhostQuest,
    generator: &mut GeneratorState,
    random: &mut RandomStack,
) -> Result<SewerMobsResult, SewerMobsError> {
    if !level.bits.active {
        let mut flags = LevelFlags::build_for_generation(&level.map);
        return create_sewer_mobs_inner(
            level,
            Some(&mut flags),
            rooms,
            entrance_room,
            exit_room,
            entrance_cell,
            exit_cell,
            rules,
            ghost,
            generator,
            random,
        );
    }
    if !level.bits.terrain_built {
        level.bits.build_terrain_flags(&level.map);
    }
    create_sewer_mobs_inner(
        level,
        None,
        rooms,
        entrance_room,
        exit_room,
        entrance_cell,
        exit_cell,
        rules,
        ghost,
        generator,
        random,
    )
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn create_sewer_mobs_inner<R: RoomCharacterRules>(
    level: &mut Level,
    flags: Option<&mut LevelFlags>,
    rooms: &[Room],
    entrance_room: RoomId,
    exit_room: RoomId,
    entrance_cell: usize,
    exit_cell: usize,
    rules: &R,
    ghost: &mut GhostQuest,
    generator: &mut GeneratorState,
    random: &mut RandomStack,
) -> Result<SewerMobsResult, SewerMobsError> {
    assert!((1..=4).contains(&level.depth), "Sewer depths are 1..=4");
    if let Some(flags) = flags.as_deref() {
        assert_eq!(flags.passable.len(), level.len(), "flag/map size mismatch");
    } else {
        debug_assert!(level.bits.active && level.bits.terrain_built);
    }
    assert!(entrance_room < rooms.len() && exit_room < rooms.len());
    assert!(entrance_cell < level.len() && exit_cell < level.len());

    let mut ghost_cell = None;
    let depth = u8::try_from(level.depth).expect("Sewer depth fits u8");
    if ghost.try_begin_spawn(random, depth) {
        let cell = {
            let flags_ref = match flags.as_deref() {
                Some(flags) => FloorFlagsRef::Legacy(flags),
                None => FloorFlagsRef::Flat(&level.bits),
            };
            loop {
                let point = random_room_point(&rooms[exit_room], 1, random);
                let cell = level.point_to_cell(point);
                if !flags_ref.solid(cell) && flags_ref.open_space(cell) && cell != exit_cell {
                    break cell;
                }
            }
        };
        level.mark_mob(cell);
        ghost_cell = Some(cell);
        ghost.finish_spawn(random, generator)?;
    }

    let requested_count = if level.depth == 1 {
        8
    } else {
        sewer_mob_limit(
            level.depth,
            level.feeling == crate::level_prelude::Feeling::Large,
            random,
        )
    };

    let mut standard_rooms = Vec::new();
    for &room in &level.room_order {
        if rooms[room].is_standard() {
            let weight = if rooms[room].is_entrance() {
                1
            } else {
                rooms[room].size_factor()
            };
            for _ in 0..weight {
                standard_rooms.push(room);
            }
        }
    }
    assert!(
        !standard_rooms.is_empty(),
        "regular level has no standard rooms"
    );
    random.shuffle_list(&mut standard_rooms);

    let entrance_exclusion = match flags.as_deref() {
        Some(flags) => EntranceExclusion::build(
            level.width(),
            level.height(),
            entrance_cell,
            rooms[entrance_room].bounds,
            flags,
        ),
        None => EntranceExclusion::from_flat_map(
            &level.map,
            entrance_cell,
            rooms[entrance_room].bounds,
            &mut level.bits,
        ),
    };

    let mut queue = MobQueue::default();
    let mut spawning = Vec::with_capacity(usize::try_from(requested_count).unwrap_or_default());
    while spawning.len() < usize::try_from(requested_count).unwrap_or_default() {
        spawning.push(queue.create_mob(level.depth, random));
    }
    let mut room_index = 0_usize;
    let mut placed = Vec::with_capacity(usize::try_from(requested_count).unwrap_or_default());
    while !spawning.is_empty() {
        let mob = spawning[0];
        if room_index == standard_rooms.len() {
            room_index = 0;
        }
        let room = standard_rooms[room_index];
        room_index += 1;

        let maybe_cell = {
            let flags_ref = match flags.as_deref() {
                Some(flags) => FloorFlagsRef::Legacy(flags),
                None => FloorFlagsRef::Flat(&level.bits),
            };
            try_place_mob(
                level,
                flags_ref,
                rooms,
                room,
                exit_cell,
                rules,
                &entrance_exclusion,
                random,
            )
        };
        if let Some(cell) = maybe_cell {
            spawning.remove(0);
            level.mark_mob(cell);
            placed.push(PlacedSewerMob { mob, cell });

            if level.depth > 1 && !spawning.is_empty() && random.int_bound(4) == 0 {
                let second = spawning[0];
                let maybe_second = {
                    let flags_ref = match flags.as_deref() {
                        Some(flags) => FloorFlagsRef::Legacy(flags),
                        None => FloorFlagsRef::Flat(&level.bits),
                    };
                    try_place_mob(
                        level,
                        flags_ref,
                        rooms,
                        room,
                        exit_cell,
                        rules,
                        &entrance_exclusion,
                        random,
                    )
                };
                if let Some(second_cell) = maybe_second {
                    spawning.remove(0);
                    level.mark_mob(second_cell);
                    placed.push(PlacedSewerMob {
                        mob: second,
                        cell: second_cell,
                    });
                }
            }
        }
    }

    // Java iterates the complete Level.mobs set here, not just mobs created by
    // this loop. This therefore includes room-painted mobs and the Ghost.
    trample_mob_grass(level, flags);

    Ok(SewerMobsResult {
        requested_count,
        ghost_cell,
        mobs: placed,
        remaining_rotation: queue.remaining().to_vec(),
    })
}

#[allow(clippy::too_many_arguments)]
fn try_place_mob<R: RoomCharacterRules>(
    level: &Level,
    flags: FloorFlagsRef<'_>,
    rooms: &[Room],
    room: RoomId,
    exit_cell: usize,
    rules: &R,
    entrance_exclusion: &EntranceExclusion,
    random: &mut RandomStack,
) -> Option<usize> {
    let mut tries = 30_i32;
    loop {
        let point = random_room_point(&rooms[room], 1, random);
        let cell = level.point_to_cell(point);
        tries -= 1;
        let invalid = level.has_mob(cell)
            || entrance_exclusion.is_blocked(point, cell)
            || !flags.passable(cell)
            || flags.solid(cell)
            || !rules.can_place_character(level, rooms, room, point)
            || cell == exit_cell
            || level.has_trap(cell)
            || level.has_plant(cell);
        // Java consumes a 31st candidate but rejects it after the retry budget expires.
        if !invalid && tries >= 0 {
            return Some(cell);
        }
        if tries < 0 {
            return None;
        }
    }
}

fn random_room_point(room: &Room, margin: i32, random: &mut RandomStack) -> Point {
    Point::new(
        random.int_range(room.bounds.left + margin, room.bounds.right - margin),
        random.int_range(room.bounds.top + margin, room.bounds.bottom - margin),
    )
}

/// Whether a trap destroys items. Exported for the item-placement adapter so
/// both spatial phases share the pinned Sewer subset.
#[must_use]
pub const fn destructive_item_trap(kind: TrapKind) -> bool {
    matches!(
        kind,
        TrapKind::Burning | TrapKind::Chilling | TrapKind::Explosive
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Rect, terrain};
    use crate::level::{PlacedTrap, TrapSpec};
    use crate::level_prelude::Feeling;
    use crate::room::{RoomKind, SizeCategory, StandardRoomKind};
    use crate::run::initialize_run;

    struct SyntheticSewerRules;

    impl RoomCharacterRules for SyntheticSewerRules {
        fn can_place_character(
            &self,
            _level: &Level,
            rooms: &[Room],
            room: RoomId,
            point: Point,
        ) -> bool {
            rooms[room].inside(point)
        }
    }

    #[test]
    fn mob_limit_draw_and_large_scaling_match_java_float_math() {
        let mut normal = RandomStack::with_base_seed(0);
        normal.push(123);
        let mut large = normal.clone();
        assert_eq!(sewer_mob_limit(2, false, &mut normal), 6);
        assert_eq!(sewer_mob_limit(2, true, &mut large), 8);
        assert_eq!(normal.long(), large.long());
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn flat_mode_matches_legacy_level_flags_for_sewer_mobs() {
        let mut setup_random = RandomStack::with_base_seed(0);
        setup_random.push(999);
        let mut rooms = Vec::new();
        for _ in 0..4 {
            rooms.push(Room::standard(
                StandardRoomKind::SewerPipe,
                &mut setup_random,
            ));
        }
        setup_random.pop();

        rooms[0].kind = RoomKind::Entrance(StandardRoomKind::SewerPipe);
        rooms[0].size_category = Some(SizeCategory::Normal);
        rooms[0].bounds = Rect::new(1, 1, 7, 8);
        rooms[1].size_category = Some(SizeCategory::Large);
        rooms[1].bounds = Rect::new(9, 1, 16, 9);
        rooms[2].size_category = Some(SizeCategory::Normal);
        rooms[2].bounds = Rect::new(18, 1, 25, 9);
        rooms[3].size_category = Some(SizeCategory::Normal);
        rooms[3].bounds = Rect::new(26, 11, 32, 18);

        for (depth, seed, large, with_ghost) in [
            (1, 123_i64, false, false),
            (2, 9_876_i64, true, false),
            (3, 54_321_i64, false, true),
            (4, 24_680_i64, true, true),
        ] {
            let build_level = |flat_mode: bool| {
                let feeling = if large { Feeling::Large } else { Feeling::None };
                let mut level = Level::new(depth, feeling);
                if flat_mode {
                    level.reset_for_floor(depth, feeling, true);
                }
                level.set_size(34, 20);
                for room in &rooms {
                    for y in room.bounds.top + 1..room.bounds.bottom {
                        for x in room.bounds.left + 1..room.bounds.right {
                            level.map.set(x, y, terrain::EMPTY);
                        }
                    }
                }
                level.map.cells[105] = terrain::ENTRANCE;
                level.map.cells[539] = terrain::EXIT;
                level.map.cells[182] = terrain::HIGH_GRASS;
                level.mark_mob(182);
                level.set_trap(PlacedTrap {
                    spec: TrapSpec::new(TrapKind::Burning),
                    cell: 183,
                    visible: true,
                    active: true,
                });
                level.plant(crate::generator::SeedKind::Sungrass, 184);
                level.room_order = vec![0, 1, 2, 3];
                level
            };

            let mut legacy_level = build_level(false);
            let mut legacy_flags = LevelFlags::build_for_generation(&legacy_level.map);
            let mut flat_level = build_level(true);
            assert!(flat_level.passable.is_empty());
            assert!(flat_level.mob_cells.is_empty());

            let mut legacy_ghost = GhostQuest {
                spawned: !with_ghost,
                ..GhostQuest::default()
            };
            let mut flat_ghost = legacy_ghost.clone();
            let mut legacy_gen = initialize_run(0).generator;
            let mut flat_gen = legacy_gen.clone();
            let mut legacy_rng = RandomStack::with_base_seed(0);
            legacy_rng.push(seed);
            let mut flat_rng = legacy_rng.clone();

            let legacy_res = create_sewer_mobs(
                &mut legacy_level,
                &mut legacy_flags,
                &rooms,
                0,
                3,
                105,
                539,
                &SyntheticSewerRules,
                &mut legacy_ghost,
                &mut legacy_gen,
                &mut legacy_rng,
            )
            .expect("legacy sewer mobs");
            let flat_res = create_sewer_mobs_flat(
                &mut flat_level,
                &rooms,
                0,
                3,
                105,
                539,
                &SyntheticSewerRules,
                &mut flat_ghost,
                &mut flat_gen,
                &mut flat_rng,
            )
            .expect("flat sewer mobs");

            assert_eq!(flat_res, legacy_res, "depth={depth} seed={seed}");
            assert_eq!(flat_rng.long(), legacy_rng.long());
            assert_eq!(flat_level.map.cells, legacy_level.map.cells);
            assert_eq!(flat_level.map.cells[182], terrain::GRASS);
            for cell in 0..legacy_level.len() {
                assert_eq!(flat_level.has_mob(cell), legacy_level.has_mob(cell));
            }
        }
    }
}
