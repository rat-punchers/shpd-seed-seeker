//! Cached Vault equipment preflight with zero-alloc exact `WorldItem` reuse.

#![allow(clippy::option_option)]

use crate::catalog::{ItemId, ItemKind};
use crate::challenges::Challenges;
use crate::city_floor::VAULT_FIRST_OPTION;
use crate::flat_engine::Tier1Pool;
use crate::flat_engine::floor_helpers::generate_vault_pooled_items;
use crate::model::{Accessibility, ItemSource, WorldItem};
use crate::query::Requirement;
use crate::trinkets::TrinketEffects;
use crate::vault_floor::{
    VaultEquipmentSuperset, vault_equipment_preflight, vault_equipment_superset_preflight,
};
use crate::vault_loot::VaultEquipment;

pub(super) enum VaultEquipmentCache {
    Unchecked,
    Superset {
        depth: u8,
        superset: Option<Box<VaultEquipmentSuperset>>,
    },
    ExactWorld {
        depth: u8,
        selected: Option<ItemId>,
        items: Option<Vec<WorldItem>>,
    },
    ExactUnordered {
        depth: u8,
        equipment: Option<Vec<VaultEquipment>>,
    },
}

impl VaultEquipmentCache {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn matches_req(
        &mut self,
        dungeon_seed: i64,
        challenges: Challenges,
        selected_trinket: Option<Option<ItemId>>,
        req: &Requirement,
        vault_depth: u8,
        pool: Option<&mut Tier1Pool>,
    ) -> bool {
        let Some(selected) = selected_trinket else {
            return true;
        };
        let depth_mismatch = match self {
            Self::Unchecked => true,
            Self::Superset { depth, .. }
            | Self::ExactWorld { depth, .. }
            | Self::ExactUnordered { depth, .. } => *depth != vault_depth,
        };
        if depth_mismatch {
            let trinket = TrinketEffects::new(selected, dungeon_seed);
            let superset = vault_equipment_superset_preflight(dungeon_seed, vault_depth, &trinket)
                .ok()
                .map(Box::new);
            *self = Self::Superset {
                depth: vault_depth,
                superset,
            };
        }
        if let Self::Superset { superset, .. } = self {
            let Some(superset) = superset.as_ref() else {
                return true;
            };
            if !superset.maybe_matches(req, vault_depth) {
                return false;
            }
            let trinket = TrinketEffects::new(selected, dungeon_seed);
            if let Some(pool) = pool {
                let items = generate_vault_pooled_items(
                    dungeon_seed,
                    vault_depth,
                    challenges,
                    &trinket,
                    0,
                    VAULT_FIRST_OPTION,
                    pool,
                )
                .ok()
                .map(|()| std::mem::take(&mut pool.vault_items));
                *self = Self::ExactWorld {
                    depth: vault_depth,
                    selected,
                    items,
                };
            } else {
                let equipment =
                    vault_equipment_preflight(dungeon_seed, vault_depth, challenges, &trinket).ok();
                *self = Self::ExactUnordered {
                    depth: vault_depth,
                    equipment,
                };
            }
        }
        match self {
            Self::ExactWorld {
                items: Some(items), ..
            } => items.iter().any(|item| req.matches(item)),
            Self::ExactUnordered {
                equipment: Some(equipment),
                ..
            } => equipment.iter().any(|eq| {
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
            }),
            _ => true,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn matches_item(
        &mut self,
        dungeon_seed: i64,
        challenges: Challenges,
        selected_trinket: Option<Option<ItemId>>,
        target: ItemId,
        kind: ItemKind,
        vault_depth: u8,
        pool: Option<&mut Tier1Pool>,
    ) -> bool {
        let req = Requirement {
            item: Some(target),
            ..Requirement::any(kind)
        };
        self.matches_req(
            dungeon_seed,
            challenges,
            selected_trinket,
            &req,
            vault_depth,
            pool,
        )
    }

    /// Returns cached cell-sorted `VaultTreasure` items if exact preflight
    /// already built this vault for `(vault_depth, challenges, trinket.selected)`,
    /// patching `Accessibility::Choice { group, .. }` to `group`.
    pub(super) fn take_world_items(
        &mut self,
        stored_challenges: Challenges,
        vault_depth: u8,
        challenges: Challenges,
        trinket: &TrinketEffects,
        group: u16,
    ) -> Option<Vec<WorldItem>> {
        if stored_challenges != challenges {
            return None;
        }
        let matches = matches!(
            self,
            Self::ExactWorld {
                depth,
                selected,
                items: Some(_),
            } if *depth == vault_depth && *selected == trinket.selected
        );
        if !matches {
            return None;
        }
        let Self::ExactWorld {
            items: Some(mut items),
            ..
        } = std::mem::replace(self, Self::Unchecked)
        else {
            unreachable!()
        };
        for item in &mut items {
            if let Accessibility::Choice { group: g, .. } = &mut item.accessibility {
                *g = group;
            }
        }
        Some(items)
    }
}
