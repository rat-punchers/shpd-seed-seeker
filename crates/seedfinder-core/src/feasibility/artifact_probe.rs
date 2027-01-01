//! Isolated floor probing for Imp artifact-draw bounds and lazy room-loot
//! checks without replaying earlier floors.

#![allow(clippy::option_option)]

use super::seed_preview::SeedPreview;
use crate::builder::RegularLevelBuilder;
use crate::catalog::ItemId;
use crate::flat_engine::Tier1Pool;
use crate::flat_engine::floor::{FloorGoal, generate_regular_floor_gated};
use crate::flat_engine::floor_support::build_graph_into_pool;
use crate::flat_engine::init_rooms::visit_base_rooms;
use crate::floor_filters::RoomType;
use crate::level_prelude::{LimitedDrops, roll_feeling};
use crate::quests::{QuestState, WandmakerQuestType};
use crate::regular_level::prepare_regular_floor_inline;
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory, RunState, SecretRoomState, SpecialRoomState};
use crate::shop::ShopRunState;
use crate::trinkets::TrinketEffects;

#[derive(Clone, Copy, Eq, PartialEq)]
enum ProbeKind {
    Chasm,
    Shop,
    Other,
    Prize,
}

/// Safe for `Some(None)` and 15 of 17 trinkets (excludes `None`, `MossyClump`,
/// and `TrapMechanism`, which mutate `roll_feeling` with persistent shuffles).
pub(super) const fn is_probe_safe_trinket(selected: Option<Option<ItemId>>) -> bool {
    matches!(
        selected,
        Some(trinket) if !matches!(trinket, Some(ItemId::MossyClump | ItemId::TrapMechanism))
    )
}

/// Whether `depth` can be probed in isolation for painted room loot without
/// earlier-floor overall-deck or retry coupling.
pub(super) fn floor_is_probeable_for_loot(
    preview: &SeedPreview,
    depth: u8,
    selected: Option<Option<ItemId>>,
) -> bool {
    if !is_probe_safe_trinket(selected)
        || depth == 0
        || depth > preview.preview_depth
        || depth % 5 == 0
    {
        return false;
    }
    let rooms = preview.budgets[usize::from(depth)].rooms;
    !(rooms.contains(RoomType::StandardGrassyGrave)
        || rooms.contains(RoomType::SecretSummoning)
        || rooms.contains(RoomType::SpecialCrystalPath)
        || preview.wandmaker == Some((WandmakerQuestType::CorpseDust, depth))
        || preview.imp_depth == Some(depth)
        || (preview.imp_depth.is_none() && (17..=19).contains(&depth)))
}

fn imp_probe_kind(preview: &SeedPreview, depth: u8) -> Option<ProbeKind> {
    let budget = preview.budgets[usize::from(depth)];
    let room_max = budget.room_direct_artifact_max();
    if room_max == 0 {
        return None;
    }
    let rooms = budget.rooms;
    let shop = rooms.contains(RoomType::SpecialShop);
    // Overall draws or Crystal Path retries couple floor RNG to earlier floors.
    // Shop stock is rolled during graph construction, before any painter.
    if rooms.contains(RoomType::StandardGrassyGrave)
        || rooms.contains(RoomType::SecretSummoning)
        || rooms.contains(RoomType::SpecialCrystalPath)
        || preview.wandmaker == Some((WandmakerQuestType::CorpseDust, depth))
        || (shop && room_max == 1)
    {
        return shop.then_some(ProbeKind::Shop);
    }
    Some(if rooms.contains(RoomType::SecretChestChasm) {
        ProbeKind::Chasm
    } else {
        ProbeKind::Other
    })
}

pub(super) struct Probe {
    kind: ProbeKind,
    pub(super) depth: u8,
    seed: i64,
    limited: LimitedDrops,
    special_rooms: SpecialRoomState,
    secret_rooms: SecretRoomState,
    wandmaker_spawned: bool,
    wandmaker_quest_type: Option<WandmakerQuestType>,
    blacksmith_spawned: bool,
    imp_spawned: bool,
}

/// Reconstructs room queues and quest spawn flags from `start_depth..=end_depth`
/// using live run state at `start_depth - 1`, capturing snapshots for floors
/// selected by `imp_mode` or `floor_mask`.
#[allow(clippy::too_many_arguments)]
pub(super) fn candidates_from(
    preview: &SeedPreview,
    start_depth: u8,
    end_depth: u8,
    run: &RunState,
    mut limited: LimitedDrops,
    quests: &QuestState,
    floor_mask: u32,
    imp_mode: bool,
) -> [Option<Probe>; 25] {
    let mut probes = [const { None }; 25];
    let (start, end) = (start_depth.max(1), end_depth.min(24));
    if start > end {
        return probes;
    }
    let mut special_rooms = run.special_rooms.clone();
    let mut secret_rooms = run.secret_rooms.clone();
    let mut seeds = DepthSeedStream::new(run.dungeon_seed);
    let mut rng = RandomStack::with_base_seed(0);
    for depth in (start..=end).filter(|d| d % 5 != 0) {
        let seed = seeds.next_for_depth(u32::from(depth));
        let kind = if imp_mode {
            imp_probe_kind(preview, depth)
        } else if (floor_mask & (1_u32 << depth)) != 0 {
            Some(ProbeKind::Prize)
        } else {
            None
        };
        if let Some(kind) = kind {
            let wm_spawned =
                quests.wandmaker.spawned || preview.wandmaker.is_some_and(|(_, d)| d < depth);
            probes[usize::from(depth)] = Some(Probe {
                kind,
                depth,
                seed,
                limited,
                special_rooms: special_rooms.clone(),
                secret_rooms: secret_rooms.clone(),
                wandmaker_spawned: wm_spawned,
                wandmaker_quest_type: (!wm_spawned)
                    .then_some(quests.wandmaker.quest_type)
                    .flatten(),
                blacksmith_spawned: quests.blacksmith.spawned
                    || preview.blacksmith_depth.is_some_and(|d| d < depth),
                imp_spawned: quests.imp.spawned || preview.imp_depth.is_some_and(|d| d < depth),
            });
        }
        if depth == end {
            break;
        }
        rng.push(seed);
        limited.roll_for_floor(i32::from(depth), &mut rng);
        let feeling = roll_feeling(i32::from(depth), &mut rng);
        RegularLevelBuilder::skip_for_regular_level(&mut rng);
        visit_base_rooms(
            &mut special_rooms,
            &mut secret_rooms,
            &mut limited,
            u32::from(depth),
            feeling,
            &mut rng,
            |_, _| {},
        );
        rng.pop();
    }
    probes
}

/// Runs `probe` in isolation and returns `Some(true)` iff zero direct Artifact
/// draws occurred (`Artifact.dropped == before`), leaving painted room loot in
/// `pool.floor_items` for `FloorGoal::RoomLoot`.
pub(super) fn probe_floor_loot(
    probe: &Probe,
    run: &RunState,
    selected_trinket: Option<ItemId>,
    trinket_active: bool,
    pool: &mut Tier1Pool,
) -> Option<bool> {
    let mut shadow = run.clone();
    shadow.generate_vault = false;
    shadow.special_rooms.clone_from(&probe.special_rooms);
    shadow.secret_rooms.clone_from(&probe.secret_rooms);
    let art = GeneratorCategory::Artifact;
    let before = shadow.generator.category(art).dropped;
    let mut limited = probe.limited;
    let mut quests = QuestState::new();
    quests.wandmaker.spawned = probe.wandmaker_spawned;
    quests.wandmaker.quest_type = probe.wandmaker_quest_type;
    quests.blacksmith.spawned = probe.blacksmith_spawned;
    quests.imp.spawned = probe.imp_spawned;
    let mut shop = ShopRunState::default();
    let mut rng = RandomStack::with_base_seed(0);
    rng.skip_cosmetics = true;
    if trinket_active {
        rng.trinket = TrinketEffects::new(selected_trinket, run.dungeon_seed);
    }
    rng.push(probe.seed);
    let depth = u32::from(probe.depth);
    if probe.kind == ProbeKind::Shop {
        let (feeling, ..) =
            prepare_regular_floor_inline(&mut shadow, &mut limited, depth, &mut rng).ok()?;
        let reg = usize::from(probe.depth / 5);
        let (_, _, stock) = build_graph_into_pool(
            reg,
            &mut shadow,
            &mut limited,
            &mut quests,
            &mut shop,
            depth,
            feeling,
            None,
            pool,
            &mut rng,
        )
        .ok()??;
        stock.remaining_items()?;
    } else {
        generate_regular_floor_gated(
            &mut shadow,
            &mut limited,
            &mut quests,
            &mut shop,
            depth,
            None,
            None,
            None,
            FloorGoal::RoomLoot,
            pool,
            &mut rng,
        )
        .ok()??;
    }
    Some(shadow.generator.category(art).dropped == before)
}

pub(super) fn refine(
    preview: &mut SeedPreview,
    run: &RunState,
    selected_trinket: Option<Option<ItemId>>,
    visited: &mut u32,
    pool: &mut Tier1Pool,
    mut still_possible: impl FnMut(&SeedPreview) -> bool,
) -> bool {
    let (Some(imp), Some(selected)) = (preview.imp, selected_trinket) else {
        return true;
    };
    if !is_probe_safe_trinket(selected_trinket) {
        return true;
    }
    let probes = candidates_from(
        preview,
        1,
        imp.depth.saturating_sub(1),
        run,
        LimitedDrops::default(),
        &QuestState::new(),
        0,
        true,
    );
    for kind in [ProbeKind::Chasm, ProbeKind::Shop, ProbeKind::Other] {
        for probe in probes.iter().rev().flatten().filter(|p| p.kind == kind) {
            let bit = 1_u32 << probe.depth;
            if (*visited & bit) != 0 {
                continue;
            }
            let active = preview.budgets[usize::from(probe.depth)].trinket_active;
            match probe_floor_loot(probe, run, selected, active, pool) {
                Some(true) => *visited |= bit,
                Some(false) => {
                    *visited |= bit;
                    continue;
                }
                None => return true,
            }
            let budget = &mut preview.budgets[usize::from(probe.depth)];
            budget.direct_artifact_max = if kind == ProbeKind::Shop {
                budget.direct_artifact_max.saturating_sub(1)
            } else {
                budget.post_room_direct_artifact_max
            };
            if !still_possible(preview) {
                return false;
            }
        }
    }
    true
}
