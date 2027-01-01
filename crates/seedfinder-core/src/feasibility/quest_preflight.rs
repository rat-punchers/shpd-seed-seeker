//! Per-seed exact quest, deck, room-loot, and vault preflight state built once
//! at `RunInit` and re-checked after each floor and Imp roll.

#![allow(clippy::option_option)]

use crate::catalog::{ItemId, ItemKind};
use crate::challenges::Challenges;
use crate::flat_engine::Tier1Pool;
use crate::level_prelude::LimitedDrops;
use crate::model::WorldItem;
use crate::quests::{ImpRewardOption, QuestState, QuestSummary};
use crate::run::RunState;
use crate::trinkets::TrinketEffects;

use super::imp_matching::continue_after_imp_roll;
use super::quest_preview::blacksmith_matches;
use super::seed_preview::SeedPreview;
use super::{QueryPlan, RequirementPlan};

#[path = "imp_probe.rs"]
mod imp_probe;
#[path = "lazy_probe.rs"]
mod lazy_probe;
#[path = "multi_deck.rs"]
mod multi_deck;
#[path = "slot_checks.rs"]
mod slot_checks;
#[path = "vault_cache.rs"]
mod vault_cache;

use lazy_probe::RoomLootProbe;
use vault_cache::VaultEquipmentCache;

/// Per-seed preflight state built once at `RunInit` and reused across floors.
pub(crate) struct SeedPreflight<'a> {
    pub(super) plan: &'a QueryPlan,
    dungeon_seed: i64,
    challenges: Challenges,
    pub(super) selected_trinket: Option<Option<ItemId>>,
    pub(super) preview: SeedPreview,
    vault_equipment: VaultEquipmentCache,
    room_loot_cache: [RoomLootProbe; 25],
    pub(super) probed_items: Vec<WorldItem>,
    #[cfg(test)]
    pub(super) prize_probes: u32,
    #[cfg(test)]
    pub(super) depth0_prize_probes: u32,
    #[cfg(test)]
    pub(super) probed_mask: u32,
}

impl<'a> SeedPreflight<'a> {
    /// Validates run-init constraints and builds mid-run preflight state when
    /// needed. Returns `Err(())` when proven unable to match, or `Ok(None)`
    /// when alive and needing no mid-run preflight checks.
    pub(crate) fn init(
        plan: &'a QueryPlan,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
        check_pre_run_init: bool,
    ) -> Result<Option<Self>, ()> {
        Self::init_inner(plan, run, selected_trinket, check_pre_run_init, None)
    }

    /// Like [`Self::init`], reusing `pool` when exact Vault preflight runs so
    /// the cell-sorted vault items can be reused without rebuilding the vault.
    pub(crate) fn init_with_pool(
        plan: &'a QueryPlan,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
        check_pre_run_init: bool,
        pool: &mut Tier1Pool,
    ) -> Result<Option<Self>, ()> {
        Self::init_inner(plan, run, selected_trinket, check_pre_run_init, Some(pool))
    }

    fn init_inner(
        plan: &'a QueryPlan,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
        check_pre_run_init: bool,
        pool: Option<&mut Tier1Pool>,
    ) -> Result<Option<Self>, ()> {
        if !plan.continue_after_run_init_trinkets_and_feelings(run, check_pre_run_init) {
            return Err(());
        }
        let config = plan.preflight_config;
        if !config.active() {
            return Ok(None);
        }
        let (early_buf, early_len) = lazy_probe::extract_early_artifacts(plan);
        let preview = SeedPreview::compute_with_early_artifacts(
            config,
            &plan.floor_requirements,
            plan.wandmaker_deadline,
            run,
            selected_trinket,
            &early_buf[..early_len],
        )
        .ok_or(())?;

        if let Some(deadline) = plan.blacksmith_deadline
            && config.predict_blacksmith
            && preview.preview_depth >= deadline
            && preview.blacksmith.is_none_or(|bs| bs.depth > deadline)
        {
            return Err(());
        }

        let mut preflight = Self {
            plan,
            dungeon_seed: run.dungeon_seed,
            challenges: run.challenges,
            selected_trinket,
            preview,
            vault_equipment: VaultEquipmentCache::Unchecked,
            room_loot_cache: [RoomLootProbe::Unprobed; 25],
            probed_items: Vec::new(),
            #[cfg(test)]
            prize_probes: 0,
            #[cfg(test)]
            depth0_prize_probes: 0,
            #[cfg(test)]
            probed_mask: 0,
        };
        let empty_quests = QuestState::new();
        if !slot_checks::check_all_slots(
            &mut preflight,
            0,
            run,
            LimitedDrops::default(),
            &empty_quests,
            &[],
            QuestSummary::default(),
            None,
            pool,
            false,
        ) {
            return Err(());
        }
        Ok(config.needs_floor_checks().then_some(preflight))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn continue_after_floor(
        &mut self,
        completed_depth: u8,
        run: &RunState,
        limited: LimitedDrops,
        quests_state: &QuestState,
        items: &[WorldItem],
        quests: QuestSummary,
        pending_vault_depth: Option<u8>,
        pool: Option<&mut Tier1Pool>,
    ) -> bool {
        let allow_probing = pool.is_some();
        slot_checks::check_all_slots(
            self,
            completed_depth,
            run,
            limited,
            quests_state,
            items,
            quests,
            pending_vault_depth,
            pool,
            allow_probing,
        )
    }

    pub(crate) fn continue_after_imp_roll(
        &self,
        imp_depth: u8,
        options: &[ImpRewardOption],
        items: &[WorldItem],
        quests: QuestSummary,
    ) -> bool {
        continue_after_imp_roll(self.plan, imp_depth, options, items, quests)
    }

    /// Returns cached cell-sorted `VaultTreasure` items if exact preflight
    /// already built this vault for `(vault_depth, challenges, trinket.selected)`.
    pub(crate) fn take_vault_world_items(
        &mut self,
        vault_depth: u8,
        challenges: Challenges,
        trinket: &TrinketEffects,
        group: u16,
    ) -> Option<Vec<WorldItem>> {
        self.vault_equipment.take_world_items(
            self.challenges,
            vault_depth,
            challenges,
            trinket,
            group,
        )
    }

    pub(super) fn blacksmith_viable(&self, plan: &RequirementPlan, completed_depth: u8) -> bool {
        if let Some(bs) = self.preview.blacksmith {
            return completed_depth < bs.depth
                && bs.depth <= plan.max_depth
                && blacksmith_matches(bs, &plan.requirement, self.selected_trinket);
        }
        if let Some(bs_depth) = self.preview.blacksmith_depth {
            return completed_depth < bs_depth && bs_depth <= plan.max_depth;
        }
        if self.plan.preflight_config.predict_blacksmith
            && self.preview.preview_depth >= 14.min(plan.max_depth)
        {
            return false;
        }
        completed_depth < 14.min(plan.max_depth)
    }

    pub(super) fn vault_viable(
        &mut self,
        plan: &RequirementPlan,
        completed_depth: u8,
        pending_vault_depth: Option<u8>,
        pool: Option<&mut Tier1Pool>,
    ) -> bool {
        let vault_depth = if let Some(depth) = pending_vault_depth {
            depth
        } else {
            let Some(depth) = self.preview.imp_depth else {
                return completed_depth < 19.min(plan.max_depth);
            };
            if completed_depth >= depth {
                return false;
            }
            depth
        };
        if vault_depth > plan.max_depth {
            return false;
        }
        self.vault_equipment.matches_req(
            self.dungeon_seed,
            self.challenges,
            self.selected_trinket,
            &plan.requirement,
            vault_depth,
            pool,
        )
    }

    pub(super) fn vault_may_contain_item(
        &mut self,
        target: ItemId,
        kind: ItemKind,
        vault_depth: u8,
        pool: Option<&mut Tier1Pool>,
    ) -> bool {
        self.vault_equipment.matches_item(
            self.dungeon_seed,
            self.challenges,
            self.selected_trinket,
            target,
            kind,
            vault_depth,
            pool,
        )
    }

    #[cfg(test)]
    pub(super) fn record_prize_probe(&mut self, completed_depth: u8, depth: u8) {
        assert_eq!(
            self.probed_mask & (1_u32 << depth),
            0,
            "probed floor {depth} twice on seed {}",
            self.dungeon_seed
        );
        self.probed_mask |= 1_u32 << depth;
        self.prize_probes += 1;
        if completed_depth == 0 {
            self.depth0_prize_probes += 1;
        }
    }
}

#[cfg(test)]
#[path = "imp_refine_and_vault_tests.rs"]
mod imp_refine_and_vault_tests;
#[cfg(test)]
#[path = "preflight_speedup_tests.rs"]
mod preflight_speedup_tests;
#[cfg(test)]
#[path = "room_probe_tests.rs"]
mod room_probe_tests;
