//! Single-pass floor room, quest, and per-floor draw-budget preview.

use crate::artifacts::ArtifactDeck;
use crate::builder::RegularLevelBuilder;
use crate::catalog::ItemId;
use crate::floor_filters::{CompiledFloorRequirement, RoomSet, RoomType};
use crate::generator::deck_sequence_from_category;
use crate::level_prelude::{Feeling, LimitedDrops, roll_feeling};
use crate::quests::{BlacksmithQuest, ImpQuest, WandmakerQuest, WandmakerQuestType};
use crate::regular_level::init_base_rooms_into;
use crate::rng::{DepthSeedStream, RandomStack};
use crate::room::{
    QuestRoomKind, Room, RoomKind, SecretRoomKind, SpecialRoomKind, StandardRoomKind,
    create_quest_room,
};
use crate::run::{GeneratorCategory, RunState};

use super::quest_preview::{BlacksmithPreview, ImpPreview, preview_blacksmith, preview_imp};

const UNKNOWN_ROOMS: u128 = (1 << RoomType::ConnectionTunnel as u8)
    | (1 << RoomType::ConnectionBridge as u8)
    | (1 << RoomType::ConnectionPerimeter as u8)
    | (1 << RoomType::ConnectionWalkway as u8)
    | (1 << RoomType::ConnectionRingTunnel as u8)
    | (1 << RoomType::ConnectionRingBridge as u8)
    | (1 << RoomType::ConnectionMaze as u8)
    | (1 << RoomType::QuestMassGrave as u8)
    | (1 << RoomType::QuestRitualSite as u8)
    | (1 << RoomType::QuestRotGarden as u8)
    | (1 << RoomType::QuestBlacksmith as u8)
    | (1 << RoomType::QuestAmbitiousImp as u8);

/// Static query configuration controlling how much of `SeedPreview` to compute.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct PreflightConfig {
    pub preview_depth: u8,
    pub predict_blacksmith: bool,
    pub predict_imp: bool,
    pub need_artifact_deck: bool,
    pub need_wand_deck: bool,
    pub need_ring_deck: bool,
}

impl PreflightConfig {
    pub(crate) const fn active(self) -> bool {
        self.preview_depth > 0
            || self.predict_blacksmith
            || self.predict_imp
            || self.need_artifact_deck
            || self.need_wand_deck
            || self.need_ring_deck
    }
}

/// Exact worst-case draw upper bounds on one regular floor (`1..=24`, `d % 5 != 0`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct FloorDrawBudget {
    pub overall_max: u8,
    pub direct_artifact_max: u8,
    pub direct_wand_max: u8,
    pub direct_ring_max: u8,
    pub bypasses_ring_wand_deck: bool,
}

/// Seed-level preview computed once at `RunInit` and reused across floor callbacks.
#[derive(Clone, Debug)]
pub(crate) struct SeedPreview {
    pub preview_depth: u8,
    pub budgets: [FloorDrawBudget; 25],
    pub wandmaker: Option<(WandmakerQuestType, u8)>,
    pub blacksmith: Option<BlacksmithPreview>,
    pub imp: Option<ImpPreview>,
    pub artifact_order: Vec<ItemId>,
    pub wand_order: Vec<Option<ItemId>>,
    pub ring_order: Vec<Option<ItemId>>,
}

impl SeedPreview {
    /// Computes the preview through `config.preview_depth`. Returns `None` if
    /// any floor-room requirement or Wandmaker-variant filter is already violated.
    #[allow(clippy::too_many_lines, clippy::option_option)]
    pub(crate) fn compute(
        config: PreflightConfig,
        floor_requirements: &[Option<CompiledFloorRequirement>; 25],
        wandmaker_deadline: Option<(WandmakerQuestType, u8)>,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
    ) -> Option<Self> {
        let last_depth = config.preview_depth;
        let mut depth_seeds = DepthSeedStream::new(run.dungeon_seed);
        let mut special_rooms = run.special_rooms.clone();
        let mut secret_rooms = run.secret_rooms.clone();
        let mut limited = LimitedDrops::default();
        let mut random = RandomStack::with_base_seed(0);

        let mut wandmaker_quest = WandmakerQuest::default();
        let mut blacksmith_quest = BlacksmithQuest::default();
        let mut imp_quest = ImpQuest::default();

        let mut budgets = [FloorDrawBudget::default(); 25];
        let mut wandmaker: Option<(WandmakerQuestType, u8)> = None;
        let mut blacksmith: Option<BlacksmithPreview> = None;
        let mut imp: Option<ImpPreview> = None;
        let mut catalyst_depth: Option<u8> = None;
        let mut lab_depth: Option<u8> = None;
        let mut rooms = Vec::with_capacity(24);

        for depth in (1..=last_depth).filter(|depth| depth % 5 != 0) {
            random.push(depth_seeds.next_for_depth(u32::from(depth)));
            let mandatory = limited.roll_for_floor(i32::from(depth), &mut random);
            if mandatory.trinket_catalyst && catalyst_depth.is_none() {
                catalyst_depth = Some(depth);
            }
            let feeling = roll_feeling(i32::from(depth), &mut random);
            RegularLevelBuilder::skip_for_regular_level(&mut random);
            let _ = init_base_rooms_into(
                &mut rooms,
                &mut special_rooms,
                &mut secret_rooms,
                &mut limited,
                u32::from(depth),
                feeling,
                &mut random,
            );
            if depth <= 4 && lab_depth.is_none() && has_alchemy_room(&rooms) {
                lab_depth = Some(depth);
            }
            let mut predicted = RoomSet::from_rooms(&rooms).0 | UNKNOWN_ROOMS;
            if depth >= 21 {
                predicted |= 1 << RoomType::SpecialDemonSpawner as u8;
            }
            if floor_requirements[usize::from(depth)]
                .is_some_and(|requirement| !requirement.matches_rooms(RoomSet(predicted)))
            {
                random.pop();
                return None;
            }

            let mut mass_grave_here = false;
            if WandmakerQuestType::WINDOW.contains(&depth) {
                if let Some(variant) = wandmaker_quest.schedule_room(&mut random, depth) {
                    wandmaker_quest.spawned = true;
                    wandmaker = Some((variant, depth));
                    mass_grave_here = variant == WandmakerQuestType::CorpseDust;
                }
                if let Some((wanted, deadline)) = wandmaker_deadline {
                    match wandmaker {
                        Some((actual, _)) if actual != wanted => {
                            random.pop();
                            return None;
                        }
                        None if depth >= deadline => {
                            random.pop();
                            return None;
                        }
                        _ => {}
                    }
                }
            } else if config.predict_blacksmith
                && (12..=14).contains(&depth)
                && blacksmith_quest.begin_room_schedule(&mut random, depth)
            {
                let _ = create_quest_room(QuestRoomKind::Blacksmith, &mut random);
                blacksmith = Some(preview_blacksmith(&mut random, depth));
            } else if config.predict_imp
                && (17..=19).contains(&depth)
                && imp_quest.begin_room_schedule(&mut random, depth)
            {
                imp = Some(preview_imp(
                    &random,
                    run.dungeon_seed,
                    depth,
                    selected_trinket,
                ));
            }
            random.pop();

            let trinket_active = catalyst_depth
                .zip(lab_depth)
                .is_some_and(|(cat, lab)| depth > cat.max(lab));
            budgets[usize::from(depth)] = floor_budget(
                depth,
                feeling,
                &rooms,
                mass_grave_here,
                trinket_active,
                selected_trinket,
            );
        }

        let artifact_order = if config.need_artifact_deck || config.predict_imp {
            ArtifactDeck::capture_order(run.generator.category(GeneratorCategory::Artifact))
        } else {
            Vec::new()
        };
        let wand_order = if config.need_wand_deck {
            deck_sequence_from_category(run.generator.category(GeneratorCategory::Wand), 26)
        } else {
            Vec::new()
        };
        let ring_order = if config.need_ring_deck {
            deck_sequence_from_category(run.generator.category(GeneratorCategory::Ring), 24)
        } else {
            Vec::new()
        };

        Some(Self {
            preview_depth: last_depth,
            budgets,
            wandmaker,
            blacksmith,
            imp,
            artifact_order,
            wand_order,
            ring_order,
        })
    }
}

fn has_alchemy_room(rooms: &[Room]) -> bool {
    rooms.iter().any(|room| {
        matches!(
            room.kind,
            RoomKind::Special(SpecialRoomKind::Laboratory)
                | RoomKind::Secret(SecretRoomKind::Laboratory)
        )
    })
}

#[allow(clippy::option_option)]
fn floor_budget(
    depth: u8,
    feeling: Feeling,
    rooms: &[Room],
    mass_grave_here: bool,
    trinket_active: bool,
    selected_trinket: Option<Option<ItemId>>,
) -> FloorDrawBudget {
    let regular_items_max: u8 = if feeling == Feeling::Large { 7 } else { 5 };
    let (mut grave, mut sus, mut cv, mut cc, mut pit, mut shop, mut treas, mut chasm, mut summ) =
        (0_u8, 0_u8, 0_u8, 0_u8, 0_u8, 0_u8, 0_u8, 0_u8, 0_u8);
    for room in rooms {
        match room.kind {
            RoomKind::Standard(StandardRoomKind::GrassyGrave) => grave += 1,
            RoomKind::Standard(StandardRoomKind::SuspiciousChest) => sus += 1,
            RoomKind::Special(SpecialRoomKind::CrystalVault) => cv += 1,
            RoomKind::Special(SpecialRoomKind::CrystalChoice) => cc += 1,
            RoomKind::Special(SpecialRoomKind::Pit) => pit += 1,
            RoomKind::Special(SpecialRoomKind::Shop) => shop += 1,
            RoomKind::Special(SpecialRoomKind::Treasury) => treas += 1,
            RoomKind::Secret(SecretRoomKind::ChestChasm) => chasm += 1,
            RoomKind::Secret(SecretRoomKind::Summoning) => summ += 1,
            _ => {}
        }
    }
    let mimic_tooth =
        trinket_active && matches!(selected_trinket, None | Some(Some(ItemId::MimicTooth)));
    let spyglass =
        trinket_active && matches!(selected_trinket, None | Some(Some(ItemId::CrackedSpyglass)));

    let overall_max = regular_items_max + grave + summ + u8::from(mass_grave_here);
    let mut direct_artifact_max = cv + cc + pit + shop + 4 * chasm;
    if mimic_tooth {
        direct_artifact_max =
            direct_artifact_max.saturating_add(regular_items_max + sus + 3 * treas + 2);
    }
    if spyglass {
        direct_artifact_max = direct_artifact_max.saturating_add(2);
    }
    let direct_wand_max = cv + cc + shop;
    let mut direct_ring_max = cv + cc + pit + shop + sus;
    if depth > 1 {
        direct_ring_max = direct_ring_max.saturating_add(regular_items_max + 3 * treas);
    }
    FloorDrawBudget {
        overall_max,
        direct_artifact_max,
        direct_wand_max,
        direct_ring_max,
        bypasses_ring_wand_deck: chasm > 0 || mimic_tooth || spyglass,
    }
}
