//! Necessary room types for drops outside quests. Base room draws precede
//! spatial generation, so an empty set of future sources is conclusive even
//! when we don't know which prizes those rooms will roll.

use crate::catalog::{ItemKind, WeaponCategory};
use crate::floor_filters::{RoomSet, RoomType};
use crate::generator::FLOOR_SET_TIER_PROBABILITIES;
use crate::model::ItemSource;
use crate::query::{EffectRequirement, Requirement, UpgradeRequirement};

use super::seed_preview::SeedPreview;
use super::{RequirementPlan, floor_set_supports_requirement};

pub(super) fn needs_bonus(req: &Requirement) -> bool {
    matches!(req.kind, ItemKind::Armor | ItemKind::Weapon)
        && matches!(
            req.upgrade,
            UpgradeRequirement::Exact(3) | UpgradeRequirement::AtLeast(3)
        )
}

/// None leaves ordinary sources unrestricted. An empty mask means that no
/// non-quest prize is compatible (for example, an uncursed Sacrifice prize).
pub(super) fn required_rooms(req: &Requirement) -> Option<RoomSet> {
    use ItemSource as S;
    use RoomType as R;
    if needs_bonus(req) {
        // Only these chests can raise a natural +2 to +3. They all strip
        // curse effects. Only Pool and Sentry can also roll thrown weapons.
        let mut rooms = RoomSet::default();
        let thrown = req.weapon_category == Some(WeaponCategory::Thrown)
            || req.item.and_then(crate::catalog::ItemId::weapon_category)
                == Some(WeaponCategory::Thrown);
        let curses = matches!(req.effect, EffectRequirement::OneOf(set) if set.is_curses_only());
        if !curses && matches!(req.source, None | Some(S::Chest)) {
            rooms = RoomSet::from_types([R::SpecialPool, R::SpecialSentry]);
            if !thrown {
                rooms.0 |= RoomSet::from_types([R::SpecialTraps, R::SecretMaze]).0;
            }
        }
        // The other two rooms always curse the prize, even if it already
        // carries a good enchantment or glyph.
        if !req.require_uncursed && !thrown {
            match (req.kind, req.source) {
                (ItemKind::Weapon, None | Some(S::SacrificialFire)) => {
                    rooms.0 |= 1 << R::SpecialSacrifice as u8;
                }
                (ItemKind::Armor, None | Some(S::Tomb)) => rooms.0 |= 1 << R::SpecialCrypt as u8,
                _ => {}
            }
        }
        return Some(rooms);
    }
    match req.source? {
        S::Statue | S::ArmoredStatue => Some(RoomSet::from_types([R::SpecialStatue])),
        S::CrystalChest | S::CrystalMimic => Some(RoomSet::from_types([R::SpecialCrystalVault])),
        S::Tomb if req.kind == ItemKind::Armor && !req.require_uncursed => {
            Some(RoomSet::from_types([
                R::StandardGrassyGrave,
                R::SpecialCrypt,
            ]))
        }
        S::Tomb => Some(RoomSet::from_types([R::StandardGrassyGrave])),
        S::SacrificialFire => Some(RoomSet::from_types([R::SpecialSacrifice])),
        _ => None,
    }
}

pub(super) fn constrained(plan: &RequirementPlan) -> bool {
    plan.open_deadline.is_some() && required_rooms(&plan.requirement).is_some()
}

/// Only rule out a future open drop. Existing items, quest options and
/// pending vault loot must be considered independently by the caller.
pub(super) fn reachable(
    preview: &SeedPreview,
    req: &Requirement,
    completed: u8,
    deadline: u8,
) -> bool {
    let Some(mask) = required_rooms(req) else {
        return true;
    };
    if deadline > preview.preview_depth {
        return true;
    }
    (completed + 1..=deadline).any(|depth| {
        let budget = &preview.budgets[usize::from(depth)];
        if budget.rooms.0 & mask.0 == 0 || (budget.no_bonus_prize && needs_bonus(req)) {
            return false;
        }
        // Every bonus prize uses the next region's tier distribution.
        if needs_bonus(req) || req.source == Some(ItemSource::SacrificialFire) {
            let region = usize::from(depth / 5 + 1).min(4);
            return floor_set_supports_requirement(req, &FLOOR_SET_TIER_PROBABILITIES[region]);
        }
        true
    })
}

#[cfg(test)]
mod tests;
