//! Necessary room types for drops outside quests. Base room draws precede
//! spatial generation, so an empty set of future sources is conclusive even
//! when we don't know which prizes those rooms will roll.

use crate::catalog::{ItemId, ItemKind, WeaponCategory, item as catalog_item};
use crate::floor_filters::{RoomSet, RoomType};
use crate::generator::FLOOR_SET_TIER_PROBABILITIES;
use crate::model::{ItemSource, WorldItem};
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
            || req.item.and_then(ItemId::weapon_category) == Some(WeaponCategory::Thrown);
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

/// Whether `depth` has at least one room in `required_rooms(req)` whose
/// floor-set tier distribution can roll `req`.
pub(super) fn floor_can_supply(preview: &SeedPreview, req: &Requirement, depth: u8) -> bool {
    if depth == 0 || depth > preview.preview_depth || depth % 5 == 0 {
        return false;
    }
    let Some(mask) = required_rooms(req) else {
        return true;
    };
    let rooms = preview.budgets[usize::from(depth)].rooms;
    if rooms.0 & mask.0 == 0 {
        return false;
    }
    if req.level_sum.is_some() || !matches!(req.kind, ItemKind::Weapon | ItemKind::Armor) {
        return true;
    }
    let curr_region = usize::from(depth / 5).min(4);
    let next_region = usize::from(depth / 5 + 1).min(4);
    if needs_bonus(req) || req.source == Some(ItemSource::SacrificialFire) {
        return floor_set_supports_requirement(req, &FLOOR_SET_TIER_PROBABILITIES[next_region]);
    }
    match req.source {
        Some(ItemSource::Statue | ItemSource::ArmoredStatue) => {
            floor_set_supports_requirement(req, &FLOOR_SET_TIER_PROBABILITIES[curr_region])
        }
        Some(ItemSource::Tomb) => {
            let grave_ok = rooms.contains(RoomType::StandardGrassyGrave)
                && floor_set_supports_requirement(req, &FLOOR_SET_TIER_PROBABILITIES[curr_region]);
            let crypt_ok = mask.contains(RoomType::SpecialCrypt)
                && rooms.contains(RoomType::SpecialCrypt)
                && floor_set_supports_requirement(req, &FLOOR_SET_TIER_PROBABILITIES[next_region]);
            grave_ok || crypt_ok
        }
        _ => true,
    }
}

/// Only rule out a future open drop. Existing items, quest options and
/// pending vault loot must be considered independently by the caller.
#[cfg(test)]
pub(super) fn reachable(
    preview: &SeedPreview,
    req: &Requirement,
    completed: u8,
    deadline: u8,
) -> bool {
    if required_rooms(req).is_none() || deadline > preview.preview_depth {
        return true;
    }
    (completed + 1..=deadline).any(|depth| floor_can_supply(preview, req, depth))
}

/// Weakened predicate for items painted during an isolated `FloorGoal::RoomLoot`
/// probe with zero direct Artifact draws. Every deck-invariant property
/// (kind, weapon category, tier, upgrade, effect, curse, source) is exact;
/// exact item ID is also invariant for Armor (no deck) and secret rooms
/// (`use_defaults = true` / `DefaultsOverall`, excluding `SecretSummoning`).
pub(super) fn probed_item_could_match(req: &Requirement, candidate: &WorldItem) -> bool {
    if req.trinket_transmutations > 0 || req.artifact_transmutations > 0 {
        return true;
    }
    if req.kind == ItemKind::Trinket && candidate.item == ItemId::TrinketCatalyst {
        return req.upgrade.matches(0)
            && req.effect.matches(None)
            && req.source.is_none_or(|wanted| wanted == candidate.source);
    }
    let cand_def = catalog_item(candidate.item);
    if cand_def.kind != req.kind {
        return false;
    }
    let wanted_cat = req
        .weapon_category
        .or_else(|| req.item.and_then(ItemId::weapon_category));
    if wanted_cat.is_some_and(|wanted| cand_def.weapon_category() != Some(wanted)) {
        return false;
    }
    if let Some(wanted) = req.item {
        if cand_def.tier != catalog_item(wanted).tier {
            return false;
        }
        if (req.kind == ItemKind::Armor || candidate.secret) && candidate.item != wanted {
            return false;
        }
    } else if !req.tier.matches(cand_def.tier) {
        return false;
    }
    req.upgrade.matches(candidate.upgrade)
        && req.effect.matches(candidate.effect)
        && (!req.require_uncursed || !candidate.cursed)
        && req.source.is_none_or(|wanted| wanted == candidate.source)
}

#[cfg(test)]
mod tests;
