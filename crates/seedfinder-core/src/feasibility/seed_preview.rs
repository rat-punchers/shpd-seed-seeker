//! Single-pass floor room, quest, and per-floor draw-budget preview.

use crate::artifacts::ArtifactDeck;
use crate::builder::RegularLevelBuilder;
use crate::catalog::ItemId;
use crate::flat_engine::init_rooms::visit_base_rooms;
use crate::floor_filters::{CompiledFloorRequirement, RoomType};
use crate::generator::deck_sequence_from_category;
use crate::level_prelude::{LimitedDrops, roll_feeling};
use crate::quests::{BlacksmithQuest, ImpQuest, WandmakerQuest, WandmakerQuestType};
use crate::rng::{DepthSeedStream, RandomStack};
use crate::room::{QuestRoomKind, RoomKind, draw_size_category};
use crate::run::{GeneratorCategory, RunState};

mod budget;

use super::deck_bounds::{dropped_usize, live_overall_counts, max_overall_category_draws};
use super::quest_preview::{BlacksmithPreview, ImpPreview, preview_blacksmith, preview_imp};
pub(crate) use budget::FloorDrawBudget;
use budget::RoomCounts;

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
    pub check_prize_rooms: bool,
    pub predict_blacksmith: bool,
    pub predict_imp: bool,
    pub need_artifact_deck: bool,
    pub need_wand_deck: bool,
    pub need_ring_deck: bool,
}

impl PreflightConfig {
    pub(crate) const fn active(self) -> bool {
        self.preview_depth > 0 || self.predict_blacksmith || self.needs_floor_checks()
    }

    pub(super) const fn needs_floor_checks(self) -> bool {
        self.check_prize_rooms
            || self.predict_imp
            || self.need_artifact_deck
            || self.need_wand_deck
            || self.need_ring_deck
    }
}

/// Seed-level preview computed once at `RunInit` and reused across floor callbacks.
#[derive(Clone, Debug)]
pub(crate) struct SeedPreview {
    pub preview_depth: u8,
    pub budgets: [FloorDrawBudget; 25],
    pub wandmaker: Option<(WandmakerQuestType, u8)>,
    pub blacksmith_depth: Option<u8>,
    pub blacksmith: Option<BlacksmithPreview>,
    pub imp_depth: Option<u8>,
    pub imp: Option<ImpPreview>,
    pub artifact_order: Vec<ItemId>,
    pub wand_order: Vec<Option<ItemId>>,
    pub ring_order: Vec<Option<ItemId>>,
}

impl SeedPreview {
    /// Computes the preview through `config.preview_depth`. Returns `None` if
    /// any floor requirement or Wandmaker variant is already ruled out.
    #[cfg(test)]
    #[allow(clippy::option_option)]
    pub(crate) fn compute(
        config: PreflightConfig,
        floor_requirements: &[Option<CompiledFloorRequirement>; 25],
        wandmaker_deadline: Option<(WandmakerQuestType, u8)>,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
    ) -> Option<Self> {
        Self::compute_with_early_artifacts(
            config,
            floor_requirements,
            wandmaker_deadline,
            run,
            selected_trinket,
            &[],
        )
    }

    /// Like [`Self::compute`], plus optional `(artifact, trigger_depth)` early
    /// checks for open-only non-transmuted singleton Artifact slots whose
    /// deadline precedes `config.preview_depth`.
    #[allow(clippy::too_many_lines, clippy::option_option)]
    pub(crate) fn compute_with_early_artifacts(
        config: PreflightConfig,
        floor_requirements: &[Option<CompiledFloorRequirement>; 25],
        wandmaker_deadline: Option<(WandmakerQuestType, u8)>,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
        early_artifacts: &[(ItemId, u8)],
    ) -> Option<Self> {
        let last_depth = config.preview_depth;
        let artifact_order = if config.need_artifact_deck || config.predict_imp {
            ArtifactDeck::capture_order(run.generator.category(GeneratorCategory::Artifact))
        } else {
            Vec::new()
        };
        let art_dropped = dropped_usize(&run.generator, GeneratorCategory::Artifact);
        let (art_first, art_rem_total, art_rem_cat) =
            live_overall_counts(&run.generator, GeneratorCategory::Artifact);

        let mut early_checks = [(0_usize, 0_u8); 4];
        let mut early_count = 0_usize;
        if !artifact_order.is_empty() {
            for &(target, trigger_depth) in early_artifacts {
                let pos = artifact_order.iter().position(|&id| id == target)?;
                if pos < art_dropped {
                    return None;
                }
                if trigger_depth > 0 && trigger_depth < last_depth && early_count < 4 {
                    early_checks[early_count] = (pos, trigger_depth);
                    early_count += 1;
                }
            }
        }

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
        let mut blacksmith_depth: Option<u8> = None;
        let mut blacksmith: Option<BlacksmithPreview> = None;
        let mut imp_depth: Option<u8> = None;
        let mut imp: Option<ImpPreview> = None;
        let mut lab_seen = false;
        let mut cum_overall_max = 0_usize;
        let mut cum_direct_art_max = 0_usize;

        for depth in (1..=last_depth).filter(|depth| depth % 5 != 0) {
            random.push(depth_seeds.next_for_depth(u32::from(depth)));
            // Brewing only affects floors *after* the first opportunity.
            let trinket_active = lab_seen && limited.trinket_catalyst_dropped;
            limited.roll_for_floor(i32::from(depth), &mut random);
            let feeling = roll_feeling(i32::from(depth), &mut random);
            let floor = floor_requirements[usize::from(depth)];
            if let Some(wanted) = floor.and_then(|f| f.feeling)
                && !super::future_feelings::possible(depth, feeling, wanted, selected_trinket)
            {
                return None;
            }
            RegularLevelBuilder::skip_for_regular_level(&mut random);
            let mut counts = RoomCounts::default();
            visit_base_rooms(
                &mut special_rooms,
                &mut secret_rooms,
                &mut limited,
                u32::from(depth),
                feeling,
                &mut random,
                |kind, _| counts.observe(kind),
            );
            counts.rooms.0 |= UNKNOWN_ROOMS;
            if depth <= 4 {
                lab_seen |= counts.rooms.contains(RoomType::SpecialLaboratory)
                    || counts.rooms.contains(RoomType::SecretLaboratory);
            }
            if depth >= 21 {
                counts.rooms.0 |= 1 << RoomType::SpecialDemonSpawner as u8;
            }
            if floor.is_some_and(|requirement| !requirement.matches_rooms(counts.rooms)) {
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
            } else if (12..=14).contains(&depth)
                && blacksmith_quest.begin_room_schedule(&mut random, depth)
            {
                blacksmith_depth = Some(depth);
                if config.predict_blacksmith {
                    let kind = RoomKind::Quest(QuestRoomKind::Blacksmith);
                    draw_size_category(kind, 0, 2, &mut random).expect("blacksmith category");
                    blacksmith = Some(preview_blacksmith(&mut random, depth));
                }
            } else if (17..=19).contains(&depth)
                && imp_quest.begin_room_schedule(&mut random, depth)
            {
                imp_depth = Some(depth);
                if config.predict_imp {
                    imp = Some(preview_imp(
                        &random,
                        run.dungeon_seed,
                        depth,
                        selected_trinket,
                    ));
                }
            }
            random.pop();

            let budget = counts.budget(
                depth,
                feeling,
                mass_grave_here,
                trinket_active,
                selected_trinket,
            );
            budgets[usize::from(depth)] = budget;
            if early_count > 0 {
                cum_overall_max += usize::from(budget.overall_max);
                cum_direct_art_max += usize::from(budget.direct_artifact_max);
                for &(pos, trigger_depth) in &early_checks[..early_count] {
                    debug_assert!(trigger_depth < 20);
                    if trigger_depth == depth {
                        let max_rem = max_overall_category_draws(
                            cum_overall_max,
                            art_first,
                            art_rem_total,
                            art_rem_cat,
                            0,
                            1,
                        ) + cum_direct_art_max
                            + usize::from(imp_depth.is_some());
                        if art_dropped.saturating_add(max_rem) <= pos {
                            return None;
                        }
                    }
                }
            }
        }

        let wand_order = if config.need_wand_deck {
            deck_sequence_from_category(run.generator.category(GeneratorCategory::Wand), 36)
        } else {
            Vec::new()
        };
        let ring_order = if config.need_ring_deck {
            deck_sequence_from_category(run.generator.category(GeneratorCategory::Ring), 36)
        } else {
            Vec::new()
        };

        Some(Self {
            preview_depth: last_depth,
            budgets,
            wandmaker,
            blacksmith_depth,
            blacksmith,
            imp_depth,
            imp,
            artifact_order,
            wand_order,
            ring_order,
        })
    }
}
