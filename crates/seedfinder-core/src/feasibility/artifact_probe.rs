//! Tighten direct artifact draw bounds for an Imp reward without replaying
//! every earlier floor. Only used for runs without a trinket.

use super::seed_preview::SeedPreview;
use crate::builder::RegularLevelBuilder;
use crate::flat_engine::Tier1Pool;
use crate::flat_engine::floor::generate_regular_floor_gated;
use crate::flat_engine::floor_support::build_graph_into_pool;
use crate::flat_engine::init_rooms::visit_base_rooms;
use crate::floor_filters::RoomType;
use crate::level_prelude::{LimitedDrops, roll_feeling};
use crate::quests::{BlacksmithQuest, QuestState, WandmakerQuestType};
use crate::regular_level::prepare_regular_floor_inline;
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory, RunState, SecretRoomState, SpecialRoomState};
use crate::shop::ShopRunState;

#[derive(Clone, Copy, Eq, PartialEq)]
enum ProbeKind {
    Chasm,
    Shop,
    Other,
    Prize,
}

fn probe_kind(preview: &SeedPreview, depth: u8, prizes: u128) -> Option<ProbeKind> {
    let budget = preview.budgets[usize::from(depth)];
    let rooms = budget.rooms;
    if prizes == 0 {
        if budget.direct_artifact_max == 0 {
            return None;
        }
    } else if depth < 4 || rooms.0 & prizes == 0 {
        return None;
    }
    let shop = rooms.contains(RoomType::SpecialShop);
    // Overall draws in a painter can change the floor RNG based on earlier
    // floors. Crystal Path also retries duplicate potion/scroll identities.
    // Shop stock is rolled while building the graph, before any painter.
    if rooms.contains(RoomType::StandardGrassyGrave)
        || rooms.contains(RoomType::SecretSummoning)
        || rooms.contains(RoomType::SpecialCrystalPath)
        || preview.wandmaker == Some((WandmakerQuestType::CorpseDust, depth))
        || (prizes == 0 && shop && budget.direct_artifact_max == 1)
    {
        return (prizes == 0 && shop).then_some(ProbeKind::Shop);
    }
    Some(if prizes != 0 {
        ProbeKind::Prize
    } else if rooms.contains(RoomType::SecretChestChasm) {
        ProbeKind::Chasm
    } else {
        ProbeKind::Other
    })
}

struct Probe {
    kind: ProbeKind,
    depth: u8,
    seed: i64,
    limited: LimitedDrops,
    special_rooms: SpecialRoomState,
    secret_rooms: SecretRoomState,
    blacksmith_spawned: bool,
    wandmaker_spawned: bool,
}

/// Reconstruct just the room queues and quest schedules, saving the initial
/// state of each candidate floor so expensive probes can run in any order.
fn candidates(preview: &SeedPreview, run: &RunState, end: u8, prizes: u128) -> [Option<Probe>; 19] {
    let mut probes = [const { None }; 19];
    let mut special_rooms = run.special_rooms.clone();
    let mut secret_rooms = run.secret_rooms.clone();
    let mut limited = LimitedDrops::default();
    let mut blacksmith = BlacksmithQuest::default();
    let mut seeds = DepthSeedStream::new(run.dungeon_seed);
    let mut rng = RandomStack::with_base_seed(0);
    for depth in (1..end).filter(|depth| depth % 5 != 0) {
        let seed = seeds.next_for_depth(u32::from(depth));
        if let Some(kind) = probe_kind(preview, depth, prizes) {
            probes[usize::from(depth)] = Some(Probe {
                kind,
                depth,
                seed,
                limited,
                special_rooms: special_rooms.clone(),
                secret_rooms: secret_rooms.clone(),
                blacksmith_spawned: blacksmith.spawned,
                wandmaker_spawned: preview.wandmaker.is_some_and(|(_, d)| d < depth),
            });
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
        if (12..=14).contains(&depth) {
            blacksmith.begin_room_schedule(&mut rng, depth);
        }
        rng.pop();
    }
    probes
}

/// Until the first direct artifact request on a candidate floor, deck
/// identities come from private RNG streams with identity-independent floor
/// RNG consumption. After that request a Spellbook or ring fallback could
/// alter the stream, so a nonzero count tells us nothing about later draws.
fn proves_no_draw(probe: &Probe, run: &RunState, pool: &mut Tier1Pool) -> Option<bool> {
    let mut shadow = run.clone();
    shadow.generate_vault = false;
    shadow.special_rooms.clone_from(&probe.special_rooms);
    shadow.secret_rooms.clone_from(&probe.secret_rooms);
    let mut limited = probe.limited;
    let mut quests = QuestState::new();
    quests.blacksmith.spawned = probe.blacksmith_spawned;
    quests.wandmaker.spawned = probe.wandmaker_spawned;
    let mut shop = ShopRunState::default();
    let mut rng = RandomStack::with_base_seed(0);
    rng.skip_cosmetics = true;
    rng.push(probe.seed);
    let depth = u32::from(probe.depth);
    if probe.kind == ProbeKind::Shop {
        let (feeling, ..) =
            prepare_regular_floor_inline(&mut shadow, &mut limited, depth, &mut rng).ok()?;
        let (_, _, stock) = build_graph_into_pool(
            usize::from(probe.depth / 5),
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
            crate::flat_engine::floor::FloorGoal::RoomLoot,
            pool,
            &mut rng,
        )
        .ok()??;
    }
    Some(
        shadow
            .generator
            .category(GeneratorCategory::Artifact)
            .dropped
            == 0,
    )
}

pub(super) fn refine(
    preview: &mut SeedPreview,
    run: &RunState,
    pool: &mut Tier1Pool,
    mut still_possible: impl FnMut(&SeedPreview) -> bool,
) -> bool {
    let Some(imp) = preview.imp else {
        return true;
    };
    let probes = candidates(preview, run, imp.depth, 0);
    // Chasms can remove four draws. Shops only need the graph. Prefer late
    // floors within each group as normal generation would reach them last.
    for kind in [ProbeKind::Chasm, ProbeKind::Shop, ProbeKind::Other] {
        for probe in probes.iter().rev().flatten().filter(|p| p.kind == kind) {
            match proves_no_draw(probe, run, pool) {
                Some(true) => {}
                Some(false) => continue,
                None => return true,
            }
            let max = &mut preview.budgets[usize::from(probe.depth)].direct_artifact_max;
            if kind == ProbeKind::Shop {
                *max -= 1;
            } else {
                *max = 0;
            }
            if !still_possible(preview) {
                return false;
            }
        }
    }
    true
}

/// Until the first artifact request, seeded equipment identities do not
/// affect upgrade rolls. A floor without any +3 prize cannot contribute one
/// to a bonus-room requirement. Keep quests, vaults and ordinary +2 drops
/// separate. Stay before the first possible Imp floor.
pub(super) fn refine_prizes(
    preview: &mut SeedPreview,
    run: &RunState,
    pool: &mut Tier1Pool,
    rooms: u128,
) {
    let end = preview.preview_depth.min(16) + 1;
    if !(4..end).any(|d| preview.budgets[usize::from(d)].rooms.0 & rooms != 0) {
        return;
    }
    let probes = candidates(preview, run, end, rooms);
    for probe in probes.iter().rev().flatten() {
        if proves_no_draw(probe, run, pool) == Some(true)
            && pool.floor_items.iter().all(|item| item.upgrade < 3)
        {
            preview.budgets[usize::from(probe.depth)].no_bonus_prize = true;
        }
    }
}
