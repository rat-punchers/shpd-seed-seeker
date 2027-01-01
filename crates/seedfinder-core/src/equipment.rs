//! Exact v4.0.0 randomization of generated weapons, armor, and wands.

use crate::catalog::{ArmorEffect, Effect, WeaponEffect};
use crate::rng::{JavaRandom, RandomStack, scramble_seed};
use crate::trinkets::TrinketEffects;

pub(crate) const WEAPON_COMMON: [WeaponEffect; 5] = [
    WeaponEffect::Blazing,
    WeaponEffect::Chilling,
    WeaponEffect::Kinetic,
    WeaponEffect::Shocking,
    WeaponEffect::Venomous,
];
pub(crate) const WEAPON_UNCOMMON: [WeaponEffect; 8] = [
    WeaponEffect::Blocking,
    WeaponEffect::Blooming,
    WeaponEffect::Eldritch,
    WeaponEffect::Elastic,
    WeaponEffect::Lucky,
    WeaponEffect::Projecting,
    WeaponEffect::Unstable,
    WeaponEffect::Vorpal,
];
pub(crate) const WEAPON_RARE: [WeaponEffect; 4] = [
    WeaponEffect::Corrupting,
    WeaponEffect::Crystal,
    WeaponEffect::Grim,
    WeaponEffect::Vampiric,
];
pub(crate) const WEAPON_CURSES: [WeaponEffect; 10] = [
    WeaponEffect::Annoying,
    WeaponEffect::Displacing,
    WeaponEffect::Dazzling,
    WeaponEffect::Explosive,
    WeaponEffect::Friendly,
    WeaponEffect::Polarized,
    WeaponEffect::Pressurized,
    WeaponEffect::Sacrificial,
    WeaponEffect::Wayward,
    WeaponEffect::Wondrous,
];

pub(crate) const ARMOR_COMMON: [ArmorEffect; 4] = [
    ArmorEffect::Obfuscation,
    ArmorEffect::Swiftness,
    ArmorEffect::Viscosity,
    ArmorEffect::Potential,
];
pub(crate) const ARMOR_UNCOMMON: [ArmorEffect; 6] = [
    ArmorEffect::Brimstone,
    ArmorEffect::Stone,
    ArmorEffect::Entanglement,
    ArmorEffect::Repulsion,
    ArmorEffect::Camouflage,
    ArmorEffect::Flow,
];
pub(crate) const ARMOR_RARE: [ArmorEffect; 3] = [
    ArmorEffect::Affection,
    ArmorEffect::AntiMagic,
    ArmorEffect::Thorns,
];
pub(crate) const ARMOR_CURSES: [ArmorEffect; 8] = [
    ArmorEffect::AntiEntropy,
    ArmorEffect::Corrosion,
    ArmorEffect::Displacement,
    ArmorEffect::Metabolism,
    ArmorEffect::Multiplicity,
    ArmorEffect::Stench,
    ArmorEffect::Overgrowth,
    ArmorEffect::Bulk,
];

/// Mutable properties assigned by an equipment class's `random()` method.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EquipmentRoll {
    pub upgrade: u8,
    pub effect: Option<Effect>,
    pub cursed: bool,
}

/// Draws the outer part of `Weapon.random()`. Vault loot overwrites the
/// upgrade and only needs the isolated effect when it re-enchants the item.
pub(crate) fn weapon_outer(random: &mut RandomStack) -> (u8, i64) {
    (nested_upgrade_roll(random, 4), random.long())
}

/// A pushed effect generator is independent of the caller. Keep it local
/// instead of saving the parent and restoring it for every piece of equipment.
pub(crate) fn weapon_effect(seed: i64, trinket: &TrinketEffects) -> Option<WeaponEffect> {
    let mut child = JavaRandom::new(scramble_seed(seed));
    let roll = child.next_f32();
    if roll < 0.3 * trinket.curse_multiplier() {
        Some(select_ignoring(&mut child, &WEAPON_CURSES, None))
    } else if roll >= 1.0 - 0.1 * trinket.enchant_multiplier() {
        Some(weapon_enchantment(&mut child, None))
    } else {
        None
    }
}

/// Mirrors `Weapon.random()`.
pub fn roll_weapon(random: &mut RandomStack) -> EquipmentRoll {
    let (upgrade, seed) = weapon_outer(random);
    let effect = weapon_effect(seed, &random.trinket);
    EquipmentRoll {
        upgrade,
        effect: effect.map(Effect::Weapon),
        cursed: effect.is_some_and(WeaponEffect::is_curse),
    }
}

/// Mirrors `Armor.random()`.
pub fn roll_armor(random: &mut RandomStack) -> EquipmentRoll {
    let upgrade = nested_upgrade_roll(random, 4);
    let mut child = JavaRandom::new(scramble_seed(random.long()));
    let roll = child.next_f32();
    let effect = if roll < 0.3 * random.trinket.curse_multiplier() {
        Some(select_ignoring(&mut child, &ARMOR_CURSES, None))
    } else if roll >= 1.0 - 0.15 * random.trinket.enchant_multiplier() {
        Some(armor_glyph(&mut child, None))
    } else {
        None
    };
    EquipmentRoll {
        upgrade,
        effect: effect.map(Effect::Armor),
        cursed: effect.is_some_and(ArmorEffect::is_curse),
    }
}

/// Mirrors `Wand.random()`. Wands have a cursed flag but no enchantment type.
pub fn roll_wand(random: &mut RandomStack) -> EquipmentRoll {
    EquipmentRoll {
        upgrade: nested_upgrade_roll(random, 3),
        effect: None,
        cursed: random.float() < 0.3,
    }
}

fn nested_upgrade_roll(random: &mut RandomStack, first_bound: i32) -> u8 {
    if random.int_bound(first_bound) != 0 {
        return 0;
    }
    if random.int_bound(5) == 0 { 2 } else { 1 }
}

/// Mirrors `Weapon.Enchantment.random()` with no ignored class.
pub fn random_weapon_enchantment(random: &mut RandomStack) -> WeaponEffect {
    weapon_enchantment(random.current_generator(), None)
}

/// Mirrors `Weapon.Enchantment.random(toIgnore)`, which `Weapon.enchant()`
/// calls with the weapon's current enchantment class (possibly a curse). The
/// rarity is drawn first; the ignored class is then removed from that rarity's
/// list before `Random.element`.
pub fn random_weapon_enchantment_ignoring(
    random: &mut RandomStack,
    to_ignore: Option<WeaponEffect>,
) -> WeaponEffect {
    weapon_enchantment(random.current_generator(), to_ignore)
}

fn weapon_enchantment(random: &mut JavaRandom, to_ignore: Option<WeaponEffect>) -> WeaponEffect {
    let rarity = random.next_f32() * 100.0;
    if rarity < 50.0 {
        select_ignoring(random, &WEAPON_COMMON, to_ignore)
    } else if rarity < 90.0 {
        select_ignoring(random, &WEAPON_UNCOMMON, to_ignore)
    } else {
        select_ignoring(random, &WEAPON_RARE, to_ignore)
    }
}

/// Mirrors `Armor.Glyph.random()` with no ignored class.
pub fn random_armor_glyph(random: &mut RandomStack) -> ArmorEffect {
    armor_glyph(random.current_generator(), None)
}

/// Mirrors `Armor.Glyph.random(toIgnore)`; see
/// [`random_weapon_enchantment_ignoring`].
pub fn random_armor_glyph_ignoring(
    random: &mut RandomStack,
    to_ignore: Option<ArmorEffect>,
) -> ArmorEffect {
    armor_glyph(random.current_generator(), to_ignore)
}

fn armor_glyph(random: &mut JavaRandom, to_ignore: Option<ArmorEffect>) -> ArmorEffect {
    let rarity = random.next_f32() * 100.0;
    if rarity < 50.0 {
        select_ignoring(random, &ARMOR_COMMON, to_ignore)
    } else if rarity < 90.0 {
        select_ignoring(random, &ARMOR_UNCOMMON, to_ignore)
    } else {
        select_ignoring(random, &ARMOR_RARE, to_ignore)
    }
}

/// The rarity tables contain distinct entries and at least three choices.
/// Skip the ignored slot in-place, preserving the order of the remaining list.
fn select_ignoring<T: Copy + PartialEq>(
    random: &mut JavaRandom,
    values: &[T],
    to_ignore: Option<T>,
) -> T {
    let skip = to_ignore.and_then(|effect| values.iter().position(|&v| v == effect));
    let count = values.len() - usize::from(skip.is_some());
    let bound = i32::try_from(count).expect("effect tables are tiny");
    let pick = usize::try_from(random.next_i32_bound(bound)).unwrap_or_default();
    values[pick + usize::from(skip.is_some_and(|i| pick >= i))]
}

#[cfg(test)]
mod tests;
