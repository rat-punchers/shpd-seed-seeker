//! Per-seed exact quest, deck, and vault preflight state built once at
//! `RunInit` and re-checked after each floor and Imp roll.

#![allow(clippy::option_option)]

use crate::catalog::{ItemId, ItemKind};
use crate::challenges::Challenges;
use crate::model::{Accessibility, ItemSource, WorldItem};
use crate::quests::{ImpRewardOption, QuestSummary};
use crate::run::{GeneratorState, RunState};
use crate::trinkets::TrinketEffects;
use crate::vault_floor::{
    VaultEquipmentSuperset, vault_equipment_preflight, vault_equipment_superset_preflight,
};
use crate::vault_loot::VaultEquipment;

use super::deck_reachability::{
    imp_reward_viable, open_deck_reachable, transmuted_artifact_viable, wandmaker_viable,
};
use super::imp_matching::{already_satisfied_non_transmuted, continue_after_imp_roll};
use super::quest_preview::blacksmith_matches;
use super::seed_preview::SeedPreview;
use super::{QueryPlan, Quest, RequirementPlan};

#[path = "imp_probe.rs"]
mod imp_probe;

enum VaultEquipmentCache {
    Unchecked,
    Superset(Option<Box<VaultEquipmentSuperset>>),
    Exact(Option<Vec<VaultEquipment>>),
}

/// Per-seed preflight state built once at `RunInit` and reused across floors.
pub(crate) struct SeedPreflight<'a> {
    plan: &'a QueryPlan,
    dungeon_seed: i64,
    challenges: Challenges,
    selected_trinket: Option<Option<ItemId>>,
    preview: SeedPreview,
    vault_equipment: VaultEquipmentCache,
}

impl<'a> SeedPreflight<'a> {
    /// Validates run-init constraints and builds mid-run preflight state when
    /// needed. Returns `Err(())` when proven unable to match, or `Ok(None)`
    /// when alive and needing no mid-run preflight checks.
    pub(crate) fn init(
        plan: &'a QueryPlan,
        run: &RunState,
        selected_trinket: Option<Option<ItemId>>,
        check_feelings: bool,
    ) -> Result<Option<Self>, ()> {
        if !plan.continue_after_run_init_trinkets_and_feelings(run, check_feelings) {
            return Err(());
        }
        let config = plan.preflight_config;
        if !config.active() {
            return Ok(None);
        }
        let preview = SeedPreview::compute(
            config,
            &plan.floor_requirements,
            plan.wandmaker_deadline,
            run,
            selected_trinket,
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
        };
        if !preflight.check_all_slots(0, &run.generator, &[], QuestSummary::default(), None) {
            return Err(());
        }
        Ok(config.needs_floor_checks().then_some(preflight))
    }

    pub(crate) fn continue_after_floor(
        &mut self,
        completed_depth: u8,
        run: &RunState,
        items: &[WorldItem],
        quests: QuestSummary,
        pending_vault_depth: Option<u8>,
    ) -> bool {
        self.check_all_slots(
            completed_depth,
            &run.generator,
            items,
            quests,
            pending_vault_depth,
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

    fn check_all_slots(
        &mut self,
        completed_depth: u8,
        generator: &GeneratorState,
        items: &[WorldItem],
        quests: QuestSummary,
        pending_vault_depth: Option<u8>,
    ) -> bool {
        for (slot_idx, slot) in self.plan.slots.iter().enumerate() {
            if self.plan.waivable(slot_idx)
                || slot.iter().any(|p| p.requirement.level_sum.is_some())
            {
                continue;
            }
            if !slot.iter().any(|p| {
                self.member_viable(
                    p,
                    completed_depth,
                    generator,
                    items,
                    quests,
                    pending_vault_depth,
                )
            }) {
                return false;
            }
        }
        true
    }

    fn member_viable(
        &mut self,
        plan: &RequirementPlan,
        completed_depth: u8,
        generator: &GeneratorState,
        items: &[WorldItem],
        quests: QuestSummary,
        pending_vault_depth: Option<u8>,
    ) -> bool {
        if plan.requirement.trinket_transmutations > 0 {
            return true;
        }
        if plan.requirement.kind == ItemKind::Artifact
            && plan.requirement.artifact_transmutations > 0
        {
            return transmuted_artifact_viable(
                &self.preview,
                plan,
                completed_depth,
                generator,
                items,
            );
        }
        if let Some(deadline) = plan.open_deadline
            && completed_depth < deadline
            && (!self.plan.preflight_config.check_prize_rooms
                || super::prize_rooms::reachable(
                    &self.preview,
                    &plan.requirement,
                    completed_depth,
                    deadline,
                ))
            && open_deck_reachable(&self.preview, plan, completed_depth, deadline, generator)
        {
            return true;
        }
        if already_satisfied_non_transmuted(plan, items) {
            return true;
        }
        if (plan.quests & Quest::Ghost.bit()) != 0
            && quests.ghost.is_none()
            && completed_depth < 4.min(plan.max_depth)
        {
            return true;
        }
        if (plan.quests & Quest::Wandmaker.bit()) != 0
            && quests.wandmaker.is_none()
            && wandmaker_viable(&self.preview, plan, completed_depth, generator)
        {
            return true;
        }
        if (plan.quests & Quest::Blacksmith.bit()) != 0
            && quests.blacksmith.is_none()
            && self.blacksmith_viable(plan, completed_depth)
        {
            return true;
        }
        if plan.imp_reward
            && quests.imp.is_none()
            && imp_reward_viable(&self.preview, plan, completed_depth, generator)
        {
            return true;
        }
        plan.vault
            && (quests.imp.is_none() || pending_vault_depth.is_some())
            && self.vault_viable(plan, completed_depth, pending_vault_depth)
    }

    fn blacksmith_viable(&self, plan: &RequirementPlan, completed_depth: u8) -> bool {
        let Some(bs) = self.preview.blacksmith else {
            if self.plan.preflight_config.predict_blacksmith
                && self.preview.preview_depth >= 14.min(plan.max_depth)
            {
                return false;
            }
            return completed_depth < 14.min(plan.max_depth);
        };
        completed_depth < bs.depth
            && bs.depth <= plan.max_depth
            && blacksmith_matches(bs, &plan.requirement, self.selected_trinket)
    }

    fn vault_viable(
        &mut self,
        plan: &RequirementPlan,
        completed_depth: u8,
        pending_vault_depth: Option<u8>,
    ) -> bool {
        let vault_depth = if let Some(depth) = pending_vault_depth {
            depth
        } else {
            let Some(imp) = self.preview.imp else {
                return completed_depth < 19.min(plan.max_depth);
            };
            if completed_depth >= imp.depth {
                return false;
            }
            imp.depth
        };
        if vault_depth > plan.max_depth {
            return false;
        }
        let Some(selected) = self.selected_trinket else {
            return true;
        };
        if matches!(self.vault_equipment, VaultEquipmentCache::Unchecked) {
            let trinket = TrinketEffects::new(selected, self.dungeon_seed);
            let superset =
                vault_equipment_superset_preflight(self.dungeon_seed, vault_depth, &trinket)
                    .ok()
                    .map(Box::new);
            self.vault_equipment = VaultEquipmentCache::Superset(superset);
        }
        if let VaultEquipmentCache::Superset(ref superset) = self.vault_equipment {
            let Some(superset) = superset.as_ref() else {
                return true;
            };
            if !superset.maybe_matches(&plan.requirement, vault_depth) {
                return false;
            }
            let trinket = TrinketEffects::new(selected, self.dungeon_seed);
            let exact = vault_equipment_preflight(
                self.dungeon_seed,
                vault_depth,
                self.challenges,
                &trinket,
            )
            .ok();
            self.vault_equipment = VaultEquipmentCache::Exact(exact);
        }
        let VaultEquipmentCache::Exact(Some(ref equipment)) = self.vault_equipment else {
            return true;
        };
        equipment.iter().any(|eq| {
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
            plan.requirement.matches(&world_item)
        })
    }
}
