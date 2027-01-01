//! Exact v4.0.4 generation of the Imp's Vault sub-level (`VaultLevel`,
//! `Dungeon.branch == 1` at the Imp's depth).
//!
//! `Level.create()` pushes `Dungeon.seedForDepth(depth, 1)` and, because the
//! branch is not zero, skips every run-global mutation: no food, no limited
//! drops, no feeling roll, no `Generator` deck use, no mob rotation. The
//! vault is therefore a pure function of the dungeon seed, the Imp's depth,
//! and the challenge mask, and can be generated after the main prefix. The
//! phases are `VaultLevel.build()` (loot queue, `initRooms`, `GridBuilder`,
//! `CityPainter` with no traps and no hidden doors), `buildFlagMaps`, and the
//! overridden `createItems` which scatters `itemsToSpawn` as plain heaps.

// Ports of upstream methods keep their unchecked Java invariants.
#![allow(clippy::missing_panics_doc)]

use std::fmt;

use crate::challenges::Challenges;
use crate::city_rooms::decorate_city;
use crate::geometry::{Point, terrain};
use crate::java_math::{div_i32, rem_i32};
use crate::level::Level;
use crate::level_prelude::Feeling;
use crate::model::{Accessibility, ItemSource, WorldItem};
use crate::painter::{generate_patch, generate_patch_bits_into};
use crate::rng::{RandomStack, seed_for_depth};
use crate::room::Room;
use crate::vault_loot::{
    VaultConsumables, VaultEquipment, VaultEquipmentLoot, VaultItem, VaultSpawnQueue,
    random_food_using_defaults, tier_refill_could_match,
};
use crate::vault_mobs::{VaultMob, VaultMobDeck, VaultMobKind};
use crate::vault_paint::paint_room;
use crate::vault_rooms::{
    Door, DoorType, SmallList, VaultRoom, VaultRoomChances, VaultRoomKind, force_shared_door_type,
    generate_treasure_room_array, set_shared_door,
};

/// `Heap.Type` values the vault produces.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum VaultHeapKind {
    Heap,
    Chest,
}

/// One heap, with its items in Java `LinkedList` order (newest first).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultHeap {
    pub cell: usize,
    pub kind: VaultHeapKind,
    pub items: SmallList<VaultItem, 4>,
}

/// Why the vault could not be generated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VaultError {
    /// The Imp only appears on City depths 17 through 19.
    InvalidDepth(u8),
    /// `RegularPainter.placeDoors` found no legal door point for an edge.
    NoDoorCandidate { room: usize, neighbour: usize },
    /// `randomDropCell` exhausted its hundred attempts.
    NoDropCell,
}

impl fmt::Display for VaultError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDepth(depth) => {
                write!(
                    formatter,
                    "the Imp's vault depth must be 17..=19, got {depth}"
                )
            }
            Self::NoDoorCandidate { room, neighbour } => write!(
                formatter,
                "vault rooms {room} and {neighbour} have no valid door point"
            ),
            Self::NoDropCell => formatter.write_str("vault item placement found no drop cell"),
        }
    }
}

impl std::error::Error for VaultError {}

/// Seeded turn schedule passed to VaultFlameTrap.setupTrap.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "json-query", derive(serde::Serialize))]
#[cfg_attr(feature = "json-query", serde(rename_all = "camelCase"))]
pub struct VaultFlameCycle {
    pub initial_cooldown: u16,
    pub cooldown: u16,
    pub triggers: u16,
}

/// Mutable `VaultLevel` state visible to room painting.
#[derive(Clone, Debug, PartialEq)]
pub struct VaultLevelState {
    pub depth: u32,
    pub challenges: Challenges,
    /// Map, `heaps`/`mobs` occupancy, and the shuffled room list order.
    pub level: Level,
    pub equipment: VaultEquipmentLoot,
    pub consumables: VaultConsumables,
    pub mob_deck: VaultMobDeck,
    pub queue: VaultSpawnQueue,
    pub heaps: Vec<VaultHeap>,
    pub mobs: Vec<VaultMob>,
    /// Cells given a `VaultFlameTrap`, in setup order.
    pub flame_traps: Vec<usize>,
    /// Recorded only for map scouting; seed search does not allocate schedules.
    pub flame_cycles: Option<Vec<(usize, VaultFlameCycle)>>,
    /// Seeded directions and timing, captured only for map scouting.
    pub sentries: Option<Vec<crate::vault_sentries::VaultSentryPattern>>,
    /// The `BRANCH_ENTRANCE` transition cell.
    pub entrance_cell: Option<usize>,
}

impl VaultLevelState {
    pub(crate) fn new(depth: u32, challenges: Challenges) -> Self {
        Self {
            depth,
            challenges,
            level: Level::new(depth, Feeling::None),
            equipment: VaultEquipmentLoot::default(),
            consumables: VaultConsumables::default(),
            mob_deck: VaultMobDeck::default(),
            queue: VaultSpawnQueue::default(),
            heaps: Vec::new(),
            mobs: Vec::new(),
            flame_traps: Vec::new(),
            flame_cycles: None,
            sentries: None,
            entrance_cell: None,
        }
    }

    pub(crate) fn with_pooled_buffers(
        depth: u32,
        challenges: Challenges,
        mut level: Level,
        mut heaps: Vec<VaultHeap>,
        mut mobs: Vec<VaultMob>,
        mut flame_traps: Vec<usize>,
        mut queue_items: Vec<VaultItem>,
    ) -> Self {
        level.reset_for_floor(depth, Feeling::None, true);
        heaps.clear();
        mobs.clear();
        flame_traps.clear();
        queue_items.clear();
        Self {
            depth,
            challenges,
            level,
            equipment: VaultEquipmentLoot::default(),
            consumables: VaultConsumables::without_rolled(),
            mob_deck: VaultMobDeck::default(),
            queue: VaultSpawnQueue { items: queue_items },
            heaps,
            mobs,
            flame_traps,
            flame_cycles: None,
            sentries: None,
            entrance_cell: None,
        }
    }

    #[must_use]
    pub const fn width(&self) -> i32 {
        self.level.map.width
    }

    #[must_use]
    pub fn point_to_cell(&self, point: Point) -> usize {
        self.level.point_to_cell(point)
    }

    /// Signed `x + y * width` for cells that may sit outside the map.
    #[must_use]
    pub fn cell_index(&self, x: i32, y: i32) -> i32 {
        x.wrapping_add(y.wrapping_mul(self.width()))
    }

    /// `Level.distance(a, b)` with Java's truncating division, which is what
    /// makes `distance(pos, -1)` well defined.
    #[must_use]
    pub fn distance(&self, a: i32, b: i32) -> i32 {
        let width = self.width();
        let ax = rem_i32(a, width);
        let ay = div_i32(a, width);
        let bx = rem_i32(b, width);
        let by = div_i32(b, width);
        (ax - bx).abs().max((ay - by).abs())
    }

    /// `Level.trueDistance(a, b)`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // Java double-to-float cast.
    pub fn true_distance(&self, a: i32, b: i32) -> f32 {
        let width = self.width();
        let ax = rem_i32(a, width);
        let ay = div_i32(a, width);
        let bx = rem_i32(b, width);
        let by = div_i32(b, width);
        let dx = f64::from((ax - bx).abs());
        let dy = f64::from((ay - by).abs());
        (dx.powi(2) + dy.powi(2)).sqrt() as f32
    }

    #[must_use]
    pub fn heap_at(&self, cell: usize) -> Option<usize> {
        self.heaps.iter().position(|heap| heap.cell == cell)
    }

    #[must_use]
    pub fn find_mob(&self, cell: usize) -> bool {
        self.mobs.iter().any(|mob| mob.cell == cell)
    }

    /// `Level.drop(item, cell)`: a new plain heap, or `Heap.drop` onto the
    /// existing one (stackables merge, everything else goes to the front).
    /// Returns the heap index so callers can set `Heap.type`.
    pub fn drop(&mut self, item: VaultItem, cell: usize) -> usize {
        if self.level.has_heap(cell)
            && let Some(index) = self.heap_at(cell)
        {
            let heap = &mut self.heaps[index];
            let stackable = matches!(
                item,
                VaultItem::Dart
                    | VaultItem::Consumable(_)
                    | VaultItem::ShuffledConsumable { .. }
                    | VaultItem::Food(_)
                    | VaultItem::DwarfToken
                    | VaultItem::Torch
            );
            if stackable && heap.items.contains(&item) {
                heap.items.retain(|existing| *existing != item);
            }
            heap.items.insert(0, item);
            index
        } else {
            self.level.mark_heap(cell);
            self.heaps.push(VaultHeap {
                cell,
                kind: VaultHeapKind::Heap,
                items: SmallList::single(item),
            });
            self.heaps.len() - 1
        }
    }

    pub fn set_heap_kind(&mut self, heap: usize, kind: VaultHeapKind) {
        self.heaps[heap].kind = kind;
    }

    pub fn add_mob(&mut self, kind: VaultMobKind, cell: usize) {
        self.level.mark_mob(cell);
        self.mobs.push(VaultMob { kind, cell });
    }

    pub(crate) fn record_sentry(
        &mut self,
        create: impl FnOnce() -> crate::vault_sentries::VaultSentryPattern,
    ) {
        if let Some(sentries) = &mut self.sentries {
            sentries.push(create());
        }
    }

    /// `VaultLevel.VaultFlameTrap.setupTrap`: the blob bookkeeping draws
    /// nothing; the visible effect is the inactive trap tile.
    pub fn setup_flame_trap(&mut self, cell: usize, initial: u16, cooldown: u16, triggers: u16) {
        self.level.map.cells[cell] = terrain::INACTIVE_TRAP;
        self.flame_traps.push(cell);
        if let Some(cycles) = &mut self.flame_cycles {
            cycles.push((
                cell,
                VaultFlameCycle {
                    initial_cooldown: initial,
                    cooldown,
                    triggers,
                },
            ));
        }
    }
}

/// A generated Imp Vault.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedVault {
    pub depth: u8,
    pub challenges: Challenges,
    pub level: Level,
    /// `RegularLevel.rooms` in its final (painter-shuffled) list order; the
    /// later `randomDropCell` shuffles live in `level.room_order`.
    pub rooms: Vec<VaultRoom>,
    pub mobs: Vec<VaultMob>,
    pub heaps: Vec<VaultHeap>,
    pub flame_traps: Vec<usize>,
    /// Recorded only for map scouting; seed search does not allocate schedules.
    pub flame_cycles: Option<Vec<(usize, VaultFlameCycle)>>,
    /// Seeded directions and timing, captured only for map scouting.
    pub sentries: Option<Vec<crate::vault_sentries::VaultSentryPattern>>,
    pub entrance_cell: usize,
    pub builder_attempts: u32,
}

impl GeneratedVault {
    #[must_use]
    pub fn width(&self) -> i32 {
        self.level.width()
    }

    #[must_use]
    pub fn height(&self) -> i32 {
        self.level.height()
    }

    /// `RegularLevel.room(cell)`: the first listed room whose interior holds
    /// the cell.
    #[must_use]
    pub fn room_at(&self, cell: usize) -> Option<usize> {
        let point = self.level.map.cell_to_point(cell);
        self.rooms.iter().position(|room| room.inside(point))
    }

    /// Every searchable treasure heap item (melee and thrown weapons, armor,
    /// wands, rings) outside the final room, sorted by cell and then heap
    /// order, as one option each of the same choice group as the Imp's
    /// reward options: the Escape Crystal lets exactly one item leave.
    #[must_use]
    pub fn world_items(&self, depth: u8, group: u16, first_option: u8) -> Vec<WorldItem> {
        let mut heaps: Vec<&VaultHeap> = self.heaps.iter().collect();
        heaps.sort_by_key(|heap| heap.cell);
        let mut output = Vec::new();
        let mut option = first_option;
        for heap in heaps {
            if self
                .room_at(heap.cell)
                .is_some_and(|room| self.rooms[room].kind == VaultRoomKind::Final)
            {
                continue;
            }
            for item in &heap.items {
                let Some(equipment) = item.equipment() else {
                    continue;
                };
                output.push(WorldItem {
                    item: equipment.item,
                    upgrade: equipment.upgrade,
                    effect: equipment.effect,
                    cursed: false,
                    depth,
                    source: ItemSource::VaultTreasure,
                    accessibility: Accessibility::Choice { group, option },
                    secret: false,
                });
                option = option.wrapping_add(1);
            }
        }
        output
    }
}

/// Generates the Imp's Vault for a run.
///
/// # Errors
///
/// Returns [`VaultError::InvalidDepth`] outside 17..=19, or a structural
/// failure that upstream would report as an exception.
pub fn generate_vault(
    dungeon_seed: i64,
    depth: u8,
    challenges: Challenges,
) -> Result<GeneratedVault, VaultError> {
    generate_vault_with_trinket(
        dungeon_seed,
        depth,
        challenges,
        &crate::trinkets::TrinketEffects::default(),
        false,
    )
}

pub(crate) fn generate_vault_with_trinket(
    dungeon_seed: i64,
    depth: u8,
    challenges: Challenges,
    trinket: &crate::trinkets::TrinketEffects,
    record_visuals: bool,
) -> Result<GeneratedVault, VaultError> {
    generate_vault_with_options(
        dungeon_seed,
        depth,
        challenges,
        trinket,
        record_visuals,
        false,
    )
}

pub(crate) fn generate_vault_with_options(
    dungeon_seed: i64,
    depth: u8,
    challenges: Challenges,
    trinket: &crate::trinkets::TrinketEffects,
    record_visuals: bool,
    skip_cosmetics: bool,
) -> Result<GeneratedVault, VaultError> {
    if !(17..=19).contains(&depth) {
        return Err(VaultError::InvalidDepth(depth));
    }
    let mut random = RandomStack::with_base_seed(0);
    random.trinket = trinket.clone();
    random.record_room_order = record_visuals;
    random.skip_cosmetics = skip_cosmetics && !record_visuals;
    random.push(seed_for_depth(dungeon_seed, u32::from(depth), 1));
    let result = generate_vault_with_generator(u32::from(depth), challenges, &mut random);
    random.pop();
    result
}

/// `VaultLevel.create()` against an already pushed depth generator.
///
/// # Errors
///
/// Returns a structural failure that upstream would report as an exception.
pub fn generate_vault_with_generator(
    depth: u32,
    challenges: Challenges,
    random: &mut RandomStack,
) -> Result<GeneratedVault, VaultError> {
    let mut state = VaultLevelState::new(depth, challenges);
    state.level.record_paint_events = !random.skip_cosmetics;
    state.flame_cycles = random.record_room_order.then(Vec::new);
    state.sentries = random.record_room_order.then(Vec::new);
    let (rooms, attempts) = build(&mut state, random)?;
    create_items(&mut state, &rooms, random)?;
    let entrance_cell = state
        .entrance_cell
        .expect("the entrance room registers its transition");
    Ok(GeneratedVault {
        depth: u8::try_from(depth).expect("vault depth fits u8"),
        challenges,
        level: state.level,
        rooms,
        mobs: state.mobs,
        heaps: state.heaps,
        flame_traps: state.flame_traps,
        flame_cycles: state.flame_cycles,
        sentries: state.sentries,
        entrance_cell,
        builder_attempts: attempts,
    })
}

/// Fast-path 24-item superset of a vault's equipment loot, computed strictly
/// from `setup_equipment` + `init_rooms` without running `grid_builder` or
/// `vault_paint`.
///
/// Bit `t` of `refillable_tier_mask` is set only when the room multiset can
/// perform more than 6 draws from tier `t` (even under adversarial mob-deck
/// refills). When `refillable_tier_mask == 0`, `items` is a mathematically
/// guaranteed superset of every `VaultTreasure` equipment item on the floor.
pub(crate) struct VaultEquipmentSuperset {
    pub(crate) items: [VaultEquipment; 24],
    pub(crate) refillable_tier_mask: u8,
}

impl VaultEquipmentSuperset {
    pub(crate) fn maybe_matches(&self, req: &crate::query::Requirement, vault_depth: u8) -> bool {
        if self.items.iter().any(|eq| {
            let world_item = WorldItem {
                item: eq.item,
                upgrade: eq.upgrade,
                effect: eq.effect,
                cursed: false,
                depth: vault_depth,
                source: ItemSource::VaultTreasure,
                accessibility: Accessibility::Choice {
                    group: 0,
                    option: 0,
                },
                secret: false,
            };
            req.matches(&world_item)
        }) {
            return true;
        }
        for tier in 0..4_u8 {
            if (self.refillable_tier_mask & (1 << tier)) != 0
                && tier_refill_could_match(tier, req, &self.items)
            {
                return true;
            }
        }
        false
    }
}

/// Computes the vault's initial 24 equipment rolls and exact per-tier refill
/// bound before `grid_builder` or `vault_paint` ever runs.
pub(crate) fn vault_equipment_superset_preflight(
    dungeon_seed: i64,
    depth: u8,
    trinket: &crate::trinkets::TrinketEffects,
) -> Result<VaultEquipmentSuperset, VaultError> {
    if !(17..=19).contains(&depth) {
        return Err(VaultError::InvalidDepth(depth));
    }
    let mut random = RandomStack::with_base_seed(0);
    random.trinket = trinket.clone();
    random.skip_cosmetics = true;
    random.push(seed_for_depth(dungeon_seed, u32::from(depth), 1));

    let mut equipment = VaultEquipmentLoot::default();
    equipment.setup_equipment(&mut random);
    let first = equipment.tier(0).expect("setup_equipment fills all tiers")[0]
        .expect("fresh tier has 6 live slots");
    let mut items = [first; 24];
    for tier in 0..4 {
        let slots = equipment
            .tier(tier)
            .expect("setup_equipment fills all tiers");
        for (slot_idx, slot) in slots.iter().enumerate() {
            items[tier * 6 + slot_idx] = slot.expect("fresh tier has 6 live slots");
        }
    }

    let refillable_tier_mask = refillable_tiers(&mut random);
    random.pop();
    Ok(VaultEquipmentSuperset {
        items,
        refillable_tier_mask,
    })
}

/// Count only room kinds that can take a tier over six draws. The seven
/// interleaved treasures contribute [0, 3, 2, 2], Tokens one T3 and
/// `SimpleEnemyTreasure` one T2 or T3. The four queued T0 items and the one possible
/// `AlternatingFire` cannot exhaust T0. Only `Quadrants` and `EnemyCenter` vary.
fn refillable_tiers(random: &mut RandomStack) -> u8 {
    // Initial T0 and T1 consumables are four pairs of Int(2), Int(3).
    // Preserve Java's possible Int(3) rejection draws.
    for _ in 0..4 {
        let _ = random.int_bound(2);
        let _ = random.int_bound(3);
    }
    // Eight Int(2) consumables, three food draws and the entrance size.
    random.current_generator().advance(12);
    let mut chances = VaultRoomChances::setup();
    let mut size = 0;
    let mut extra = 0;
    while size < 9 {
        let kind = chances.draw_kind(random);
        let _ = random.float(); // StandardRoom size category
        if kind.is_long() {
            let _ = random.int_bound(2); // wide
        }
        size += kind.size_factor();
        if matches!(kind, VaultRoomKind::Quadrants | VaultRoomKind::EnemyCenter) {
            extra += 1;
        }
    }
    match extra {
        0..=2 => 0,
        3 => 0b1000,
        _ => 0b1110,
    }
}

/// Exact vault equipment preflight: runs `VaultLevel.build()` only through
/// room painting (skipping door painting, water/grass/decoration, `LevelFlags`,
/// and `create_items`), because every `VaultTreasure` equipment item is created
/// either in the initial tier-0 queue or inside `paint_room`.
pub(crate) fn vault_equipment_preflight(
    dungeon_seed: i64,
    depth: u8,
    challenges: Challenges,
    trinket: &crate::trinkets::TrinketEffects,
) -> Result<Vec<crate::vault_loot::VaultEquipment>, VaultError> {
    if !(17..=19).contains(&depth) {
        return Err(VaultError::InvalidDepth(depth));
    }
    let mut random = RandomStack::with_base_seed(0);
    random.trinket = trinket.clone();
    random.skip_cosmetics = true;
    random.push(seed_for_depth(dungeon_seed, u32::from(depth), 1));
    let mut state = VaultLevelState::new(u32::from(depth), challenges);
    state.level.record_paint_events = false;
    state.consumables = VaultConsumables::without_rolled();
    state.level.flat_mode = true;
    let result = build_through_paint_rooms(&mut state, &mut random);
    random.pop();
    let (rooms, _order, _attempts) = result?;
    let mut equipment = Vec::with_capacity(16);
    for item in &state.queue.items {
        if let Some(eq) = item.equipment() {
            equipment.push(eq);
        }
    }
    // The grid builder gives rooms disjoint interiors, so only the final
    // room needs testing. Skip position lookups for non-equipment heaps.
    let final_room = rooms.iter().find(|room| room.is_exit());
    for heap in &state.heaps {
        for item in &heap.items {
            if let Some(eq) = item.equipment()
                && !final_room.is_some_and(|r| r.inside(state.level.map.cell_to_point(heap.cell)))
            {
                equipment.push(eq);
            }
        }
    }
    Ok(equipment)
}

/// `VaultLevel.build()` followed by `RegularLevel.build()`.
pub(crate) fn build(
    state: &mut VaultLevelState,
    random: &mut RandomStack,
) -> Result<(Vec<VaultRoom>, u32), VaultError> {
    let mut rooms = Vec::with_capacity(21);
    let mut order = Vec::with_capacity(21);
    let attempts = build_into(state, &mut rooms, &mut order, random)?;
    Ok((rooms, attempts))
}

/// Pooled variant of [`build`] reusing caller-owned `rooms` and `order` buffers.
pub(crate) fn build_into(
    state: &mut VaultLevelState,
    rooms: &mut Vec<VaultRoom>,
    order: &mut Vec<usize>,
    random: &mut RandomStack,
) -> Result<u32, VaultError> {
    let attempts = build_through_paint_rooms_into(state, rooms, order, random)?;
    paint_doors(state, rooms, order, random);

    let child_seed = random.long();
    if !random.skip_cosmetics {
        random.push(child_seed);
        paint_water(state, rooms, order, random);
        paint_grass(state, rooms, order, random);
        let no_rooms: &[Room] = &[];
        decorate_city(&mut state.level, no_rooms, &[], random);
        random.pop();
    }
    Ok(attempts)
}

fn build_through_paint_rooms(
    state: &mut VaultLevelState,
    random: &mut RandomStack,
) -> Result<(Vec<VaultRoom>, Vec<usize>, u32), VaultError> {
    let mut rooms = Vec::with_capacity(21);
    let mut order = Vec::with_capacity(21);
    let attempts = build_through_paint_rooms_into(state, &mut rooms, &mut order, random)?;
    Ok((rooms, order, attempts))
}

fn build_through_paint_rooms_into(
    state: &mut VaultLevelState,
    rooms: &mut Vec<VaultRoom>,
    order: &mut Vec<usize>,
    random: &mut RandomStack,
) -> Result<u32, VaultError> {
    state.queue.items.clear();
    for _ in 0..4 {
        let item = state.equipment.create_equipment(0, random);
        state.queue.add(VaultItem::Equipment(item));
    }
    state.queue.add(VaultItem::Dart);
    for _ in 0..5 {
        let item = state.consumables.create_consumable(0, random);
        state.queue.add(item);
    }
    for _ in 0..3 {
        state
            .queue
            .add(VaultItem::Food(random_food_using_defaults(random)));
    }

    // RegularLevel.build(): builder(), initRooms(), shuffle, retry loop.
    init_rooms_into(rooms, random);
    random.shuffle_list(rooms);
    let mut attempts = 0_u32;
    loop {
        attempts = attempts.wrapping_add(1);
        for room in rooms.iter_mut() {
            room.neighbours.clear();
            room.connected.clear();
        }
        if crate::grid_builder::build_grid(rooms, random) {
            break;
        }
    }
    normalize_rooms(state, rooms);

    order.clear();
    order.extend(0..rooms.len());
    random.shuffle_list(order);
    state.level.room_order.clone_from(order);

    for &room in order.iter() {
        place_doors(rooms, room, random)?;
        paint_room(state, rooms, room, random);
    }
    Ok(attempts)
}

/// `VaultLevel.initRooms()` streaming each constructed room to `emit`.
fn for_each_init_room(random: &mut RandomStack, mut emit: impl FnMut(VaultRoom)) {
    emit(VaultRoom::standard(VaultRoomKind::Entrance, random));
    let mut chances = VaultRoomChances::setup();
    let mut size = 0_i32;
    while size < 9 {
        let room = chances.create_room(random);
        size += room.kind.size_factor();
        emit(room);
    }
    emit(VaultRoom::standard(VaultRoomKind::Tokens, random));
    emit(VaultRoom::standard(
        VaultRoomKind::SimpleEnemyTreasure,
        random,
    ));
    let treasures = generate_treasure_room_array(random);
    for kind in treasures.into_iter().take(7) {
        emit(VaultRoom::standard(kind, random));
    }
    emit(VaultRoom::final_room());
}

/// `VaultLevel.initRooms()` writing into a caller-owned buffer while preserving
/// existing room slots' neighbour buffer capacities across vaults.
fn init_rooms_into(rooms: &mut Vec<VaultRoom>, random: &mut RandomStack) {
    let mut len = 0_usize;
    for_each_init_room(random, |room| {
        if len < rooms.len() {
            rooms[len].copy_init_from(&room);
        } else {
            rooms.push(room);
        }
        len += 1;
    });
    rooms.truncate(len);
}

fn normalize_rooms(state: &mut VaultLevelState, rooms: &mut [VaultRoom]) {
    let padding = 1;
    let mut left_most = i32::MAX;
    let mut top_most = i32::MAX;
    for room in rooms.iter() {
        left_most = left_most.min(room.bounds.left);
        top_most = top_most.min(room.bounds.top);
    }
    left_most -= padding;
    top_most -= padding;
    let mut right_most = 0_i32;
    let mut bottom_most = 0_i32;
    for room in rooms.iter_mut() {
        room.shift(-left_most, -top_most);
        right_most = right_most.max(room.bounds.right);
        bottom_most = bottom_most.max(room.bounds.bottom);
    }
    right_most += padding;
    bottom_most += padding;
    state.level.set_size(right_most + 1, bottom_most + 1);
}

/// `RegularPainter.placeDoors(r)`.
fn place_doors(
    rooms: &mut [VaultRoom],
    room: usize,
    random: &mut RandomStack,
) -> Result<(), VaultError> {
    let mut stack_nb = [0_usize; 16];
    let nb_count = rooms[room].connected.len();
    let mut heap_nb = Vec::new();
    let neighbours: &[usize] = if nb_count <= 16 {
        for (slot, entry) in stack_nb.iter_mut().zip(rooms[room].connected.iter()) {
            *slot = entry.room;
        }
        &stack_nb[..nb_count]
    } else {
        heap_nb.extend(rooms[room].connected.iter().map(|entry| entry.room));
        &heap_nb
    };
    for &neighbour in neighbours {
        if rooms[room]
            .connection_to(neighbour)
            .and_then(|entry| entry.door)
            .is_some()
        {
            continue;
        }
        let intersection = rooms[room].bounds.intersect(rooms[neighbour].bounds);
        let mut stack_cand = [Point::new(0, 0); 32];
        let mut cand_len = 0_usize;
        let mut heap_cand = Vec::new();
        for point in intersection.points() {
            if rooms[room].can_connect_point(point) && rooms[neighbour].can_connect_point(point) {
                if cand_len < 32 {
                    stack_cand[cand_len] = point;
                    cand_len += 1;
                } else {
                    if heap_cand.is_empty() {
                        heap_cand.extend_from_slice(&stack_cand);
                    }
                    heap_cand.push(point);
                }
            }
        }
        let candidates: &[Point] = if heap_cand.is_empty() {
            &stack_cand[..cand_len]
        } else {
            &heap_cand
        };
        if candidates.is_empty() {
            return Err(VaultError::NoDoorCandidate { room, neighbour });
        }
        let bound = i32::try_from(candidates.len()).expect("door candidates fit Java int");
        let index = usize::try_from(random.int_bound(bound)).expect("Random.Int is non-negative");
        set_shared_door(rooms, room, neighbour, Door::new(candidates[index]));
    }
    Ok(())
}

/// `RegularPainter.paintDoors` with `hiddenDoorChance == 0`: no vault room
/// can merge, every `REGULAR` door still costs one float, and all of them
/// become unlocked doors.
fn paint_doors(
    state: &mut VaultLevelState,
    rooms: &mut [VaultRoom],
    order: &[usize],
    random: &mut RandomStack,
) {
    let mut stack_nb = [0_usize; 16];
    let mut heap_nb = Vec::new();
    for &room in order {
        let nb_count = rooms[room].connected.len();
        let neighbours: &[usize] = if nb_count <= 16 {
            for (slot, entry) in stack_nb.iter_mut().zip(rooms[room].connected.iter()) {
                *slot = entry.room;
            }
            &stack_nb[..nb_count]
        } else {
            heap_nb.clear();
            heap_nb.extend(rooms[room].connected.iter().map(|entry| entry.room));
            &heap_nb
        };
        for &neighbour in neighbours {
            let door = rooms[room]
                .connection_to(neighbour)
                .and_then(|entry| entry.door)
                .expect("doors are placed before painting");
            if door.door_type == DoorType::Regular {
                let _ = random.float();
                force_shared_door_type(rooms, room, neighbour, DoorType::Unlocked);
            }
            let door = rooms[room]
                .connection_to(neighbour)
                .and_then(|entry| entry.door)
                .expect("doors are placed before painting");
            let cell = state.point_to_cell(door.point);
            let tile = match door.door_type {
                DoorType::Empty | DoorType::Tunnel => Some(terrain::EMPTY),
                DoorType::Water => Some(terrain::WATER),
                DoorType::Regular => None,
                DoorType::Unlocked => Some(terrain::DOOR),
                DoorType::Hidden => Some(terrain::SECRET_DOOR),
                DoorType::Barricade => Some(terrain::BARRICADE),
                DoorType::Locked => Some(terrain::LOCKED_DOOR),
                DoorType::Crystal => Some(terrain::CRYSTAL_DOOR),
                DoorType::Wall => Some(terrain::WALL),
            };
            if let Some(tile) = tile {
                state.level.map.cells[cell] = tile;
            }
        }
    }
}

fn paint_water(
    state: &mut VaultLevelState,
    rooms: &[VaultRoom],
    order: &[usize],
    random: &mut RandomStack,
) {
    let width = state.level.width();
    let height = state.level.height();
    if (2..=64).contains(&width) && height > 0 {
        let width_usize = usize::try_from(width).expect("vault width is non-negative");
        let height_usize = usize::try_from(height).expect("vault height is non-negative");
        let mut stack_rows = [0_u64; 64];
        let mut heap_rows = Vec::new();
        let rows: &mut [u64] = if height_usize <= 64 {
            &mut stack_rows[..height_usize]
        } else {
            heap_rows.resize(height_usize, 0);
            &mut heap_rows
        };
        generate_patch_bits_into(rows, width, height, 0.15, 12, true, random);
        for &room in order {
            if !rooms[room].kind.can_place_water() {
                continue;
            }
            let bounds = rooms[room].bounds;
            if bounds.left > bounds.right || bounds.top > bounds.bottom {
                continue;
            }
            let x0 = usize::try_from(bounds.left).expect("room left is non-negative");
            let x1 = usize::try_from(bounds.right).expect("room right is non-negative");
            let span = x1 - x0 + 1;
            let col_mask = if span == 64 {
                u64::MAX
            } else {
                ((1_u64 << span) - 1) << x0
            };
            for y in bounds.top..=bounds.bottom {
                let y_usize = usize::try_from(y).expect("room y is non-negative");
                let row_base = y_usize * width_usize;
                let mut bits = rows[y_usize] & col_mask;
                while bits != 0 {
                    let x = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let cell = row_base + x;
                    if state.level.map.cells[cell] == terrain::EMPTY {
                        state.level.map.cells[cell] = terrain::WATER;
                    }
                }
            }
        }
        return;
    }
    let lake = generate_patch(width, height, 0.15, 12, true, random);
    for &room in order {
        if !rooms[room].kind.can_place_water() {
            continue;
        }
        for point in rooms[room].bounds.points() {
            let cell = state.point_to_cell(point);
            if lake[cell] && state.level.map.cells[cell] == terrain::EMPTY {
                state.level.map.cells[cell] = terrain::WATER;
            }
        }
    }
}

#[allow(clippy::too_many_lines)]
fn paint_grass(
    state: &mut VaultLevelState,
    rooms: &[VaultRoom],
    order: &[usize],
    random: &mut RandomStack,
) {
    let width = state.level.width();
    let height = state.level.height();
    if (2..=64).contains(&width) && height > 0 {
        let width_usize = usize::try_from(width).expect("vault width is non-negative");
        let height_usize = usize::try_from(height).expect("vault height is non-negative");
        let mut stack_rows = [0_u64; 64];
        let mut heap_rows = Vec::new();
        let rows: &mut [u64] = if height_usize <= 64 {
            &mut stack_rows[..height_usize]
        } else {
            heap_rows.resize(height_usize, 0);
            &mut heap_rows
        };
        generate_patch_bits_into(rows, width, height, 0.3, 3, true, random);
        let mut grass_cells: Vec<(u16, u16, usize)> = Vec::new();
        for &room in order {
            if !rooms[room].kind.can_place_grass() {
                continue;
            }
            let bounds = rooms[room].bounds;
            if bounds.left > bounds.right || bounds.top > bounds.bottom {
                continue;
            }
            let x0 = usize::try_from(bounds.left).expect("room left is non-negative");
            let x1 = usize::try_from(bounds.right).expect("room right is non-negative");
            let y0 = usize::try_from(bounds.top).expect("room top is non-negative");
            let y1 = usize::try_from(bounds.bottom).expect("room bottom is non-negative");
            let span = x1 - x0 + 1;
            let col_mask = if span == 64 {
                u64::MAX
            } else {
                ((1_u64 << span) - 1) << x0
            };
            let mut active_cols = 0_u64;
            for &row in &rows[y0..=y1] {
                active_cols |= row & col_mask;
            }
            while active_cols != 0 {
                let x = active_cols.trailing_zeros() as usize;
                active_cols &= active_cols - 1;
                let x_bit = 1_u64 << x;
                for (y, &row_bits) in rows.iter().enumerate().take(y1 + 1).skip(y0) {
                    if row_bits & x_bit != 0 {
                        let cell = y * width_usize + x;
                        if state.level.map.cells[cell] == terrain::EMPTY {
                            #[allow(clippy::cast_possible_truncation)]
                            grass_cells.push((x as u16, y as u16, cell));
                        }
                    }
                }
            }
        }
        for (x, y, cell) in grass_cells {
            if state.level.is_occupied_for_grass(cell) {
                state.level.map.cells[cell] = terrain::GRASS;
                continue;
            }
            let x = usize::from(x);
            let y = usize::from(y);
            let mask3 = 0b111_u64 << (x - 1);
            let count = (rows[y - 1] & mask3).count_ones()
                + (rows[y] & mask3).count_ones()
                + (rows[y + 1] & mask3).count_ones();
            #[allow(clippy::cast_precision_loss)]
            let high_grass_chance = count as f32 / 12.0_f32;
            state.level.map.cells[cell] = if random.float() < high_grass_chance {
                terrain::HIGH_GRASS
            } else {
                terrain::GRASS
            };
        }
        return;
    }
    let grass = generate_patch(width, height, 0.3, 3, true, random);
    let mut grass_cells = Vec::new();
    for &room in order {
        if !rooms[room].kind.can_place_grass() {
            continue;
        }
        for point in rooms[room].bounds.points() {
            let cell = state.point_to_cell(point);
            if grass[cell] && state.level.map.cells[cell] == terrain::EMPTY {
                grass_cells.push(cell);
            }
        }
    }
    let neighbours = [
        -width - 1,
        -width,
        -width + 1,
        -1,
        1,
        width - 1,
        width,
        width + 1,
    ];
    for cell in grass_cells {
        if state.level.is_occupied_for_grass(cell) {
            state.level.map.cells[cell] = terrain::GRASS;
            continue;
        }
        let cell_i32 = i32::try_from(cell).expect("level map fits Java int");
        let mut count = 1_i32;
        for offset in neighbours {
            let neighbour =
                usize::try_from(cell_i32.wrapping_add(offset)).expect("grass cell is interior");
            if grass[neighbour] {
                count += 1;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let high_grass_chance = count as f32 / 12.0_f32;
        state.level.map.cells[cell] = if random.float() < high_grass_chance {
            terrain::HIGH_GRASS
        } else {
            terrain::GRASS
        };
    }
}

/// `Room.canPlaceItem` with the vault overrides.
fn can_place_item(state: &VaultLevelState, room: &VaultRoom, point: Point) -> bool {
    match room.kind {
        VaultRoomKind::Final => false,
        // Preserve the upstream expression's &&/|| precedence.
        VaultRoomKind::AlternatingFire => {
            (room.inside(point) && point.x == room.bounds.left + 1)
                || point.y == room.bounds.top + 1
                || point.x == room.bounds.right - 1
                || point.y == room.bounds.bottom - 1
        }
        kind if kind.is_treasure() => false,
        VaultRoomKind::Tokens => {
            room.inside(point)
                && state.level.map.cells[state.point_to_cell(point)] != terrain::EMPTY_SP
        }
        VaultRoomKind::SimpleEnemyTreasure | VaultRoomKind::EnemyCenter => {
            let center = room.center();
            if (center.x - point.x).abs() <= 2 || (center.y - point.y).abs() <= 2 {
                false
            } else {
                room.inside(point)
            }
        }
        _ => room.inside(point),
    }
}

/// `RegularLevel.randomDropCell(StandardRoom.class)`.
fn random_drop_cell(
    state: &mut VaultLevelState,
    rooms: &[VaultRoom],
    random: &mut RandomStack,
) -> Option<usize> {
    let map_w = state.level.map.width;
    let map_h = state.level.map.height;
    for _ in 0..100 {
        random.shuffle_list(&mut state.level.room_order);
        let room = state
            .level
            .room_order
            .iter()
            .copied()
            .find(|&room| rooms[room].kind.is_standard())?;
        if rooms[room].is_entrance() {
            continue;
        }
        let point = rooms[room].random_point(1, random);
        let cell = state.point_to_cell(point);
        // Matches `LevelFlags::build_for_generation`: border cells are forced
        // solid & non-passable; interior cells read `terrain::flags(tile)`.
        let passable_and_not_solid = point.x > 0
            && point.x + 1 < map_w
            && point.y > 0
            && point.y + 1 < map_h
            && (terrain::flags(state.level.map.cells[cell]) & (terrain::PASSABLE | terrain::SOLID))
                == terrain::PASSABLE;
        if passable_and_not_solid
            && cell != 0
            && !state.level.has_heap(cell)
            && can_place_item(state, &rooms[room], point)
            && !state.level.has_mob(cell)
        {
            return Some(cell);
        }
    }
    None
}

/// `VaultLevel.createItems()`.
pub(crate) fn create_items(
    state: &mut VaultLevelState,
    rooms: &[VaultRoom],
    random: &mut RandomStack,
) -> Result<(), VaultError> {
    for idx in 0..state.queue.items.len() {
        let item = state.queue.items[idx];
        let cell = random_drop_cell(state, rooms, random).ok_or(VaultError::NoDropCell)?;
        let heap = state.drop(item, cell);
        state.set_heap_kind(heap, VaultHeapKind::Heap);
        clear_grass(state, cell);
    }
    state.queue.items.clear();
    if state.challenges.contains(Challenges::DARKNESS) {
        let child_seed = random.long();
        random.push(child_seed);
        for _ in 0..2 {
            let cell = random_drop_cell(state, rooms, random);
            let Some(cell) = cell else {
                random.pop();
                return Err(VaultError::NoDropCell);
            };
            let heap = state.drop(VaultItem::Torch, cell);
            state.set_heap_kind(heap, VaultHeapKind::Heap);
            clear_grass(state, cell);
        }
        random.pop();
    }
    let entrance = rooms
        .iter()
        .position(VaultRoom::is_entrance)
        .expect("vault has an entrance room");
    let mut healing_cell = None;
    for _ in 0..1_000 {
        let cell = random_drop_cell(state, rooms, random).ok_or(VaultError::NoDropCell)?;
        healing_cell = Some(cell);
        let room = rooms
            .iter()
            .find(|room| room.inside(state.level.map.cell_to_point(cell)))
            .expect("drop cells lie inside rooms");
        if room.connection_to(entrance).is_some() {
            break;
        }
    }
    let cell = healing_cell.expect("healing potion placement always attempts a cell");
    let heap = state.drop(
        VaultItem::Consumable(crate::vault_loot::VaultConsumable::Potion(
            crate::run::PotionKind::Healing,
        )),
        cell,
    );
    state.set_heap_kind(heap, VaultHeapKind::Heap);
    clear_grass(state, cell);
    Ok(())
}

fn clear_grass(state: &mut VaultLevelState, cell: usize) {
    if matches!(
        state.level.map.cells[cell],
        terrain::HIGH_GRASS | terrain::FURROWED_GRASS
    ) {
        state.level.map.cells[cell] = terrain::GRASS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ArmorEffect, ItemId, WeaponEffect};
    use crate::seed::DungeonSeed;
    use crate::vault_loot::VaultItem;

    fn seed(code: &str) -> i64 {
        i64::try_from(DungeonSeed::from_code(code).unwrap().value()).unwrap()
    }

    #[test]
    fn refill_mask_matches_the_full_room_multiset() {
        use VaultRoomKind as K;
        let mut seen = [false; 16];
        for seed in 0..96 {
            let mut random = RandomStack::with_base_seed(0);
            random.push(seed);
            let actual = refillable_tiers(&mut random.clone());
            let mut consumables = VaultConsumables::default();
            for _ in 0..5 {
                let _ = consumables.create_consumable(0, &mut random);
            }
            for _ in 0..3 {
                let _ = random_food_using_defaults(&mut random);
            }
            let mut draws = [4_u8, 0, 0, 0];
            for_each_init_room(&mut random, |room| {
                let tiers: &[usize] = match room.kind {
                    K::AlternatingFire => &[0],
                    K::Quadrants | K::EnemyCenter => &[1, 2, 3],
                    K::Tokens => &[3],
                    K::SimpleEnemyTreasure => &[2, 3],
                    kind if K::TIER_ONE_TREASURES.contains(&kind) => &[1],
                    kind if K::TIER_TWO_TREASURES.contains(&kind) => &[2],
                    kind if K::TIER_THREE_TREASURES.contains(&kind) => &[3],
                    _ => &[],
                };
                for &tier in tiers {
                    draws[tier] += 1;
                }
            });
            let mut expected = 0;
            for (tier, count) in draws.into_iter().enumerate() {
                if count > 6 {
                    expected |= 1 << tier;
                }
            }
            assert_eq!(actual, expected, "seed {seed}");
            seen[usize::from(actual)] = true;
        }
        assert!(seen[0] && seen[0b1000] && seen[0b1110]);
    }

    #[test]
    fn scouting_hazard_capture_does_not_change_search_generation_or_rng() {
        let generate = |record_visuals| {
            let mut random = RandomStack::with_base_seed(0);
            random.record_room_order = record_visuals;
            random.push(seed_for_depth(seed("HEL-LOO-WRD"), 18, 1));
            let vault = generate_vault_with_generator(18, Challenges::NONE, &mut random).unwrap();
            (vault, random.long())
        };
        let (search, search_rng) = generate(false);
        let (mut scouting, scouting_rng) = generate(true);
        assert!(
            search.flame_cycles.is_none(),
            "search allocates no flame schedules"
        );
        assert!(!scouting.flame_cycles.take().unwrap().is_empty());
        assert!(search.sentries.is_none());
        assert!(!scouting.sentries.take().unwrap().is_empty());
        assert_eq!(search, scouting);
        assert_eq!(search_rng, scouting_rng);
    }

    /// An official v4.0.4 vault, captured with `tooling/oracle-4.0/run.sh`
    /// after generating the main floors and entering the Imp's branch.
    struct VaultFixture {
        code: &'static str,
        depth: u8,
        size: (i32, i32),
        map_hash: i32,
        heaps: usize,
        entrance: usize,
        /// Every mob, sorted by cell.
        mobs: &'static [(usize, VaultMobKind)],
        /// Every weapon/armor/wand/ring heap outside the final room, sorted
        /// by cell: `(cell, heap type, class, level, enchantment/glyph)`.
        treasure: &'static [(usize, VaultHeapKind, ItemId, u8, Option<Effect>)],
    }

    use crate::catalog::Effect;

    const FIXTURES: &[VaultFixture] = &[
        VaultFixture {
            code: "AAA-AAA-AAA",
            depth: 19,
            size: (63, 53),
            map_hash: -1_032_072_244,
            heaps: 52,
            entrance: 2914,
            mobs: &[
                (875, VaultMobKind::Laser),
                (879, VaultMobKind::Laser),
                (938, VaultMobKind::Laser),
                (942, VaultMobKind::Laser),
                (976, VaultMobKind::Mirror),
                (1001, VaultMobKind::Laser),
                (1005, VaultMobKind::Laser),
                (1035, VaultMobKind::FrostElemental),
                (1064, VaultMobKind::Laser),
                (1068, VaultMobKind::Laser),
                (1127, VaultMobKind::Laser),
                (1131, VaultMobKind::Laser),
                (1190, VaultMobKind::Laser),
                (1194, VaultMobKind::Laser),
                (1228, VaultMobKind::TokenDoor),
                (1253, VaultMobKind::Laser),
                (1257, VaultMobKind::Laser),
                (1632, VaultMobKind::Dm200),
                (1682, VaultMobKind::Golem),
                (1728, VaultMobKind::Shaman),
                (1926, VaultMobKind::Ghoul),
                (2038, VaultMobKind::Sentry),
                (2042, VaultMobKind::Sentry),
                (2046, VaultMobKind::Sentry),
                (2098, VaultMobKind::Skeleton),
                (2125, VaultMobKind::Dm100),
                (2290, VaultMobKind::Sentry),
                (2298, VaultMobKind::Sentry),
                (2304, VaultMobKind::Sentry),
                (2324, VaultMobKind::Sentry),
                (2546, VaultMobKind::Sentry),
                (2550, VaultMobKind::Sentry),
                (2699, VaultMobKind::Laser),
                (2700, VaultMobKind::Laser),
                (2701, VaultMobKind::Laser),
                (2702, VaultMobKind::Laser),
                (2703, VaultMobKind::Laser),
                (2704, VaultMobKind::Laser),
                (2705, VaultMobKind::Laser),
                (2939, VaultMobKind::Golem),
                (3077, VaultMobKind::Laser),
                (3078, VaultMobKind::Laser),
                (3079, VaultMobKind::Laser),
                (3080, VaultMobKind::Laser),
                (3081, VaultMobKind::Laser),
                (3082, VaultMobKind::Laser),
                (3083, VaultMobKind::Laser),
                (3117, VaultMobKind::Dm100),
            ],
            treasure: &[
                (225, VaultHeapKind::Chest, ItemId::RingArcana, 2, None),
                (
                    813,
                    VaultHeapKind::Chest,
                    ItemId::BattleAxe,
                    4,
                    Some(Effect::Weapon(WeaponEffect::Blooming)),
                ),
                (930, VaultHeapKind::Chest, ItemId::Katana, 2, None),
                (
                    1037,
                    VaultHeapKind::Heap,
                    ItemId::PlateArmor,
                    3,
                    Some(Effect::Armor(ArmorEffect::Entanglement)),
                ),
                (1235, VaultHeapKind::Heap, ItemId::FishingSpear, 0, None),
                (
                    1570,
                    VaultHeapKind::Chest,
                    ItemId::Whip,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Kinetic)),
                ),
                (1657, VaultHeapKind::Chest, ItemId::RingEvasion, 1, None),
                (1664, VaultHeapKind::Chest, ItemId::WandWarding, 2, None),
                (1999, VaultHeapKind::Heap, ItemId::Sickle, 0, None),
                (2036, VaultHeapKind::Chest, ItemId::Sai, 1, None),
                (2072, VaultHeapKind::Chest, ItemId::WandFireblast, 1, None),
                (2117, VaultHeapKind::Heap, ItemId::LeatherArmor, 0, None),
                (
                    2294,
                    VaultHeapKind::Chest,
                    ItemId::ForceCube,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Lucky)),
                ),
                (
                    2769,
                    VaultHeapKind::Chest,
                    ItemId::Spear,
                    2,
                    Some(Effect::Weapon(WeaponEffect::Corrupting)),
                ),
                (2939, VaultHeapKind::Heap, ItemId::HandAxe, 0, None),
            ],
        },
        VaultFixture {
            code: "AAA-AAA-AAB",
            depth: 18,
            size: (63, 53),
            map_hash: 308_219_229,
            heaps: 51,
            entrance: 1694,
            mobs: &[
                (370, VaultMobKind::Dm200),
                (659, VaultMobKind::ShockElemental),
                (676, VaultMobKind::Mirror),
                (729, VaultMobKind::Shaman),
                (743, VaultMobKind::Skeleton),
                (928, VaultMobKind::TokenDoor),
                (1290, VaultMobKind::FrostElemental),
                (1423, VaultMobKind::Laser),
                (1425, VaultMobKind::Laser),
                (1489, VaultMobKind::Laser),
                (1544, VaultMobKind::Laser),
                (1607, VaultMobKind::Laser),
                (1664, VaultMobKind::Sentry),
                (1670, VaultMobKind::Laser),
                (1733, VaultMobKind::Laser),
                (1867, VaultMobKind::Laser),
                (1870, VaultMobKind::Skeleton),
                (1926, VaultMobKind::Laser),
                (1928, VaultMobKind::Laser),
                (2038, VaultMobKind::Sentry),
                (2042, VaultMobKind::Sentry),
                (2046, VaultMobKind::Sentry),
                (2138, VaultMobKind::Dm100),
                (2252, VaultMobKind::Ghoul),
                (2290, VaultMobKind::Sentry),
                (2298, VaultMobKind::Sentry),
                (2366, VaultMobKind::Golem),
                (2542, VaultMobKind::Sentry),
                (2546, VaultMobKind::Sentry),
                (2761, VaultMobKind::Laser),
                (2767, VaultMobKind::Laser),
                (2824, VaultMobKind::Laser),
                (2830, VaultMobKind::Laser),
                (2887, VaultMobKind::Laser),
                (2893, VaultMobKind::Laser),
                (2934, VaultMobKind::Ghoul),
                (2938, VaultMobKind::Ghoul),
                (2950, VaultMobKind::Laser),
                (2956, VaultMobKind::Laser),
                (2999, VaultMobKind::Ghoul),
                (3013, VaultMobKind::Laser),
                (3019, VaultMobKind::Laser),
                (3076, VaultMobKind::Laser),
                (3082, VaultMobKind::Laser),
                (3139, VaultMobKind::Laser),
                (3145, VaultMobKind::Laser),
            ],
            treasure: &[
                (150, VaultHeapKind::Heap, ItemId::ThrowingClub, 0, None),
                (
                    391,
                    VaultHeapKind::Chest,
                    ItemId::AssassinsBlade,
                    2,
                    Some(Effect::Weapon(WeaponEffect::Blazing)),
                ),
                (
                    434,
                    VaultHeapKind::Chest,
                    ItemId::ScaleArmor,
                    2,
                    Some(Effect::Armor(ArmorEffect::Entanglement)),
                ),
                (719, VaultHeapKind::Heap, ItemId::Shortsword, 0, None),
                (729, VaultHeapKind::Heap, ItemId::Sickle, 0, None),
                (
                    737,
                    VaultHeapKind::Heap,
                    ItemId::Trident,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Kinetic)),
                ),
                (1125, VaultHeapKind::Heap, ItemId::LeatherArmor, 0, None),
                (
                    1129,
                    VaultHeapKind::Chest,
                    ItemId::Mace,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Unstable)),
                ),
                (1731, VaultHeapKind::Chest, ItemId::RingFuror, 1, None),
                (
                    2076,
                    VaultHeapKind::Chest,
                    ItemId::Sword,
                    1,
                    Some(Effect::Weapon(WeaponEffect::Venomous)),
                ),
                (
                    2190,
                    VaultHeapKind::Chest,
                    ItemId::RingSharpshooting,
                    2,
                    None,
                ),
                (
                    2294,
                    VaultHeapKind::Chest,
                    ItemId::Longsword,
                    4,
                    Some(Effect::Weapon(WeaponEffect::Vorpal)),
                ),
                (
                    2304,
                    VaultHeapKind::Chest,
                    ItemId::Glaive,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Corrupting)),
                ),
                (
                    2881,
                    VaultHeapKind::Chest,
                    ItemId::Spear,
                    2,
                    Some(Effect::Weapon(WeaponEffect::Blazing)),
                ),
                (3125, VaultHeapKind::Chest, ItemId::WandCorrosion, 3, None),
                (3205, VaultHeapKind::Chest, ItemId::WandFireblast, 1, None),
            ],
        },
        VaultFixture {
            code: "AAA-AAA-ABG",
            depth: 17,
            size: (53, 63),
            map_hash: -95_361_560,
            heaps: 47,
            entrance: 2974,
            mobs: &[
                (1233, VaultMobKind::Dm100),
                (1278, VaultMobKind::Ghoul),
                (1383, VaultMobKind::Ghoul),
                (1490, VaultMobKind::Ghoul),
                (1617, VaultMobKind::Ghoul),
                (1698, VaultMobKind::Sentry),
                (1702, VaultMobKind::Sentry),
                (1910, VaultMobKind::Sentry),
                (1918, VaultMobKind::Sentry),
                (1924, VaultMobKind::Sentry),
                (1945, VaultMobKind::Ghoul),
                (1954, VaultMobKind::Sentry),
                (2090, VaultMobKind::Golem),
                (2122, VaultMobKind::Sentry),
                (2126, VaultMobKind::Sentry),
                (2130, VaultMobKind::Sentry),
                (2263, VaultMobKind::Laser),
                (2264, VaultMobKind::Laser),
                (2265, VaultMobKind::Laser),
                (2364, VaultMobKind::Laser),
                (2390, VaultMobKind::Skeleton),
                (2425, VaultMobKind::Laser),
                (2470, VaultMobKind::Laser),
                (2508, VaultMobKind::Dm200),
                (2576, VaultMobKind::Laser),
                (2637, VaultMobKind::Laser),
                (2683, VaultMobKind::Laser),
                (2684, VaultMobKind::Laser),
                (2686, VaultMobKind::Laser),
                (2696, VaultMobKind::Mirror),
                (2729, VaultMobKind::FireElemental),
                (2753, VaultMobKind::Skeleton),
                (2841, VaultMobKind::Laser),
                (2847, VaultMobKind::Laser),
                (2894, VaultMobKind::Laser),
                (2900, VaultMobKind::Laser),
                (2908, VaultMobKind::TokenDoor),
                (2947, VaultMobKind::Laser),
                (2953, VaultMobKind::Laser),
                (2984, VaultMobKind::Sentry),
                (3000, VaultMobKind::Laser),
                (3006, VaultMobKind::Laser),
                (3053, VaultMobKind::Laser),
                (3059, VaultMobKind::Laser),
                (3106, VaultMobKind::Laser),
                (3112, VaultMobKind::Laser),
                (3159, VaultMobKind::Laser),
                (3165, VaultMobKind::Laser),
            ],
            treasure: &[
                (980, VaultHeapKind::Chest, ItemId::WandMagicMissile, 1, None),
                (1381, VaultHeapKind::Chest, ItemId::RingFuror, 3, None),
                (1399, VaultHeapKind::Heap, ItemId::Quarterstaff, 0, None),
                (
                    1416,
                    VaultHeapKind::Chest,
                    ItemId::HeavyBoomerang,
                    2,
                    Some(Effect::Weapon(WeaponEffect::Blazing)),
                ),
                (1720, VaultHeapKind::Heap, ItemId::ThrowingClub, 0, None),
                (1772, VaultHeapKind::Heap, ItemId::LeatherArmor, 0, None),
                (
                    1914,
                    VaultHeapKind::Chest,
                    ItemId::Katana,
                    4,
                    Some(Effect::Weapon(WeaponEffect::Venomous)),
                ),
                (
                    1946,
                    VaultHeapKind::Chest,
                    ItemId::RunicBlade,
                    2,
                    Some(Effect::Weapon(WeaponEffect::Lucky)),
                ),
                (
                    2112,
                    VaultHeapKind::Chest,
                    ItemId::Sword,
                    1,
                    Some(Effect::Weapon(WeaponEffect::Shocking)),
                ),
                (2444, VaultHeapKind::Chest, ItemId::Sickle, 2, None),
                (
                    2562,
                    VaultHeapKind::Chest,
                    ItemId::ScaleArmor,
                    2,
                    Some(Effect::Armor(ArmorEffect::Potential)),
                ),
                (2729, VaultHeapKind::Heap, ItemId::Dirk, 0, None),
                (2751, VaultHeapKind::Heap, ItemId::WandCorrosion, 3, None),
                (3216, VaultHeapKind::Chest, ItemId::RingTenacity, 1, None),
            ],
        },
    ];

    fn treasure_records(
        vault: &GeneratedVault,
    ) -> Vec<(usize, VaultHeapKind, ItemId, u8, Option<Effect>)> {
        let mut records = Vec::new();
        let mut heaps: Vec<&VaultHeap> = vault.heaps.iter().collect();
        heaps.sort_by_key(|heap| heap.cell);
        for heap in heaps {
            let room = vault
                .room_at(heap.cell)
                .expect("vault heaps lie inside rooms");
            if vault.rooms[room].kind == VaultRoomKind::Final {
                continue;
            }
            for item in &heap.items {
                if let Some(equipment) = item.equipment() {
                    records.push((
                        heap.cell,
                        heap.kind,
                        equipment.item,
                        equipment.upgrade,
                        equipment.effect,
                    ));
                }
            }
        }
        records
    }

    #[test]
    fn rejects_depths_without_an_imp() {
        assert_eq!(
            generate_vault(0, 16, Challenges::NONE).map(|_| ()),
            Err(VaultError::InvalidDepth(16))
        );
        assert_eq!(
            generate_vault(0, 20, Challenges::NONE).map(|_| ()),
            Err(VaultError::InvalidDepth(20))
        );
    }

    #[test]
    fn official_vaults_match_map_mobs_and_treasure_heaps() {
        for fixture in FIXTURES {
            let vault = generate_vault(seed(fixture.code), fixture.depth, Challenges::NONE)
                .unwrap_or_else(|error| panic!("{}: {error}", fixture.code));
            assert_eq!(vault.depth, fixture.depth, "{}", fixture.code);
            assert_eq!(
                (vault.width(), vault.height()),
                fixture.size,
                "{}",
                fixture.code
            );
            assert_eq!(
                vault.level.java_map_hash(),
                fixture.map_hash,
                "{}",
                fixture.code
            );
            assert_eq!(vault.heaps.len(), fixture.heaps, "{}", fixture.code);
            assert_eq!(vault.entrance_cell, fixture.entrance, "{}", fixture.code);
            assert_eq!(vault.rooms.len(), 18, "{}", fixture.code);

            let mut mobs: Vec<(usize, VaultMobKind)> =
                vault.mobs.iter().map(|mob| (mob.cell, mob.kind)).collect();
            mobs.sort_unstable();
            assert_eq!(mobs, fixture.mobs, "{}", fixture.code);

            assert_eq!(
                treasure_records(&vault),
                fixture.treasure,
                "{}",
                fixture.code
            );

            // The final room holds the Imp statue plus the six reward
            // options and nothing else.
            let final_room = vault
                .rooms
                .iter()
                .position(|room| room.kind == VaultRoomKind::Final)
                .unwrap();
            let final_items: Vec<VaultItem> = vault
                .heaps
                .iter()
                .filter(|heap| vault.room_at(heap.cell) == Some(final_room))
                .flat_map(|heap| heap.items.iter().copied())
                .collect();
            assert_eq!(final_items.len(), 7, "{}", fixture.code);
            assert_eq!(
                final_items
                    .iter()
                    .filter(|item| **item == VaultItem::ImpStatue)
                    .count(),
                1
            );
            for option in 0..6_u8 {
                assert!(final_items.contains(&VaultItem::ImpRewardOption(option)));
            }
        }
    }

    #[test]
    fn world_items_are_one_choice_group_sorted_by_cell() {
        for fixture in FIXTURES {
            let vault =
                generate_vault(seed(fixture.code), fixture.depth, Challenges::NONE).unwrap();
            let items = vault.world_items(fixture.depth, 7, 6);
            assert_eq!(items.len(), fixture.treasure.len(), "{}", fixture.code);
            for (index, (item, expected)) in items.iter().zip(fixture.treasure).enumerate() {
                assert_eq!(item.item, expected.2, "{}", fixture.code);
                assert_eq!(item.upgrade, expected.3, "{}", fixture.code);
                assert_eq!(item.effect, expected.4, "{}", fixture.code);
                assert!(!item.cursed);
                assert!(!item.secret);
                assert_eq!(item.depth, fixture.depth);
                assert_eq!(item.source, ItemSource::VaultTreasure);
                assert_eq!(
                    item.accessibility,
                    Accessibility::Choice {
                        group: 7,
                        option: 6 + u8::try_from(index).unwrap(),
                    },
                    "{}",
                    fixture.code
                );
            }
        }
    }

    #[test]
    fn into_darkness_adds_the_entrance_torch_and_two_isolated_torch_drops() {
        // Official oracle with challenges = 32 (Into Darkness) for AAA-AAA-AAA:
        // The two extra torches use an isolated child generator. The guaranteed
        // healing potion is then placed on the resumed parent stream.
        let vault = generate_vault(seed("AAA-AAA-AAA"), 19, Challenges::DARKNESS).unwrap();
        assert_eq!(vault.level.java_map_hash(), -44_167_239);
        assert_eq!(vault.heaps.len(), 55);
        assert_eq!(vault.mobs.len(), 48);
        let mut torches: Vec<usize> = vault
            .heaps
            .iter()
            .filter(|heap| heap.items.contains(&VaultItem::Torch))
            .map(|heap| heap.cell)
            .collect();
        torches.sort_unstable();
        assert_eq!(torches, [1607, 2406, 2911]);
        assert_eq!(
            treasure_records(&vault),
            treasure_records(&generate_vault(seed("AAA-AAA-AAA"), 19, Challenges::NONE).unwrap())
        );
    }

    #[test]
    fn generator_is_left_balanced_after_generation() {
        let mut random = RandomStack::with_base_seed(0);
        random.push(seed_for_depth(seed("AAA-AAA-AAB"), 18, 1));
        let vault = generate_vault_with_generator(18, Challenges::NONE, &mut random).unwrap();
        assert_eq!(vault.level.java_map_hash(), 308_219_229);
        // Only the depth generator remains pushed; popping it must succeed.
        random.pop();
    }
}
