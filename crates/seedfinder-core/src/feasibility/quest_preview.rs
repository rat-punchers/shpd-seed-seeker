//! Exact Blacksmith and Imp floor-RNG previews and Blacksmith matcher.

use crate::catalog::{ArmorEffect, Effect, ItemId, WeaponCategory, WeaponEffect};
use crate::equipment::{
    EquipmentRoll, random_armor_glyph, random_armor_glyph_ignoring, random_weapon_enchantment,
    roll_wand, roll_weapon,
};
use crate::generator::{
    MissileKind, random_armor, random_missile_using_defaults, random_weapon_using_defaults,
};
use crate::model::{Accessibility, ItemSource, WorldItem};
use crate::query::Requirement;
use crate::quests::{imp_level, imp_reenchant};
use crate::rng::RandomStack;
use crate::trinkets::TrinketEffects;

/// Exact Blacksmith reward rolls (`useDefaults = true`, independent of decks).
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlacksmithPreview {
    pub depth: u8,
    pub weapons: [ItemId; 2],
    pub missile: MissileKind,
    pub armor: ItemId,
    pub upgrade: u8,
    pub enchantment: WeaponEffect,
    pub glyph: ArmorEffect,
    pub keep_roll: f32,
}

/// Exact floor-RNG rolls of Imp options 1..5 (plus Option 0 ring if exhausted).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ImpFloorRolls {
    pub opt0_ring_upgrade: Option<u8>,
    pub extra_ring_draws: u8,
    pub ring_upgrade: u8,
    pub t4_is_melee: bool,
    pub t5_upgrade: u8,
    pub t5_effect: WeaponEffect,
    pub t4_upgrade: u8,
    pub t4_effect: WeaponEffect,
    pub armor_upgrade: u8,
    pub armor_glyph: ArmorEffect,
    pub wand_upgrade: u8,
}

impl ImpFloorRolls {
    pub(crate) const fn t5_category(self) -> WeaponCategory {
        if self.t4_is_melee {
            WeaponCategory::Thrown
        } else {
            WeaponCategory::Melee
        }
    }

    pub(crate) const fn t4_category(self) -> WeaponCategory {
        if self.t4_is_melee {
            WeaponCategory::Melee
        } else {
            WeaponCategory::Thrown
        }
    }
}

/// Imp floor-RNG outcomes for non-Spellbook and Spellbook Option 0, plus the
/// saved floor-RNG state for lazy Option 0 ring-fallback simulation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ImpPreview {
    pub depth: u8,
    pub rng_state: u64,
    pub dungeon_seed: i64,
    pub trinkets: [Option<ItemId>; 2],
    pub normal: [ImpFloorRolls; 2],
    pub spellbook: [ImpFloorRolls; 2],
    pub variant_count: u8,
}

pub(crate) fn preview_blacksmith(random: &mut RandomStack, depth: u8) -> BlacksmithPreview {
    let _quest_type = random.int_range(1, 2);
    let first = random_weapon_using_defaults(random, 3).expect("valid weapon defaults");
    let mut second = random_weapon_using_defaults(random, 3).expect("valid weapon defaults");
    while first.item == second.item {
        second = random_weapon_using_defaults(random, 3).expect("valid weapon defaults");
    }
    let missile = random_missile_using_defaults(random, 3).expect("valid missile defaults");
    let armor = random_armor(random, 3).expect("valid armor defaults");

    let level_roll = random.float();
    let upgrade = if level_roll < 0.3 {
        0
    } else if level_roll < 0.75 {
        1
    } else if level_roll < 0.95 {
        2
    } else {
        3
    };
    let enchantment = random_weapon_enchantment(random);
    let glyph = random_armor_glyph(random);
    let keep_roll = random.float();

    BlacksmithPreview {
        depth,
        weapons: [first.item, second.item],
        missile: missile.kind,
        armor: armor.item,
        upgrade,
        enchantment,
        glyph,
        keep_roll,
    }
}

#[allow(clippy::option_option)]
pub(crate) fn preview_imp(
    base_random: &RandomStack,
    dungeon_seed: i64,
    depth: u8,
    selected_trinket: Option<Option<ItemId>>,
) -> ImpPreview {
    let (trinkets, variant_count) = match selected_trinket {
        Some(selected) => ([selected, selected], 1_u8),
        None => ([None, Some(ItemId::ParchmentScrap)], 2_u8),
    };
    let normal0 = simulate_imp_rolls(base_random, dungeon_seed, trinkets[0], false);
    let normal1 = if variant_count == 2 {
        simulate_imp_rolls(base_random, dungeon_seed, trinkets[1], false)
    } else {
        normal0
    };
    let spell0 = simulate_imp_rolls(base_random, dungeon_seed, trinkets[0], true);
    let spell1 = if variant_count == 2 {
        simulate_imp_rolls(base_random, dungeon_seed, trinkets[1], true)
    } else {
        spell0
    };
    ImpPreview {
        depth,
        rng_state: base_random.top_raw_state(),
        dungeon_seed,
        trinkets,
        normal: [normal0, normal1],
        spellbook: [spell0, spell1],
        variant_count,
    }
}

/// Simulates Imp options when the Artifact deck is exhausted and Option 0 falls
/// back to a Ring. Each duplicate for Option 1 still rolls its own upgrade.
pub(crate) fn simulate_imp_ring_fallback(
    imp: ImpPreview,
    variant_idx: usize,
    retries: u8,
) -> ImpFloorRolls {
    let mut random = RandomStack::with_top_raw_state(imp.rng_state);
    random.trinket = TrinketEffects::new(imp.trinkets[variant_idx], imp.dungeon_seed);

    let _opt0_roll = roll_wand(&mut random);
    let opt0_ring_upgrade = imp_level(&mut random, 2, 4);

    let _ring_roll = roll_wand(&mut random);
    for _ in 0..retries {
        let _dup_roll = roll_wand(&mut random);
    }
    let ring_upgrade = imp_level(&mut random, 2, 4);
    finish_imp_weapon_armor_wand(
        &mut random,
        Some(opt0_ring_upgrade),
        1 + retries,
        ring_upgrade,
    )
}

fn simulate_imp_rolls(
    base_random: &RandomStack,
    dungeon_seed: i64,
    selected: Option<ItemId>,
    option0_is_spellbook: bool,
) -> ImpFloorRolls {
    let mut random = base_random.clone();
    random.trinket = TrinketEffects::new(selected, dungeon_seed);

    if option0_is_spellbook {
        // One float per positive Scroll weight, including Transmutation.
        // Removing each chosen weight leaves an empty deck after 11 draws.
        random.current_generator().advance(11);
    }
    let _artifact_cursed = random.float();

    let _ring_roll = roll_wand(&mut random);
    let ring_upgrade = imp_level(&mut random, 2, 4);
    finish_imp_weapon_armor_wand(&mut random, None, 0, ring_upgrade)
}

fn finish_imp_weapon_armor_wand(
    random: &mut RandomStack,
    opt0_ring_upgrade: Option<u8>,
    extra_ring_draws: u8,
    ring_upgrade: u8,
) -> ImpFloorRolls {
    let t4_is_melee = random.int_bound(2) != 0;
    let roll2 = roll_weapon(random);
    let t5_effect = imp_reenchant(random, roll2.effect);
    let t5_upgrade = imp_level(random, 2, 4);

    let roll3 = roll_weapon(random);
    let t4_effect = imp_reenchant(random, roll3.effect);
    let t4_upgrade = imp_level(random, 3, 5);

    let armor_glyph = random_armor_glyph_ignoring(random, None);
    let armor_upgrade = imp_level(random, 2, 4);

    let _wand_roll = roll_wand(random);
    let wand_upgrade = imp_level(random, 2, 4);

    ImpFloorRolls {
        opt0_ring_upgrade,
        extra_ring_draws,
        ring_upgrade,
        t4_is_melee,
        t5_upgrade,
        t5_effect,
        t4_upgrade,
        t4_effect,
        armor_upgrade,
        armor_glyph,
        wand_upgrade,
    }
}

#[allow(clippy::option_option)]
pub(crate) fn blacksmith_matches(
    bs: BlacksmithPreview,
    req: &Requirement,
    selected_trinket: Option<Option<ItemId>>,
) -> bool {
    let keep_without = bs.keep_roll <= 0.3;
    let keep_with_parchment = bs.keep_roll <= 3.0;
    let keep_variants: &[bool] = match selected_trinket {
        Some(Some(ItemId::ParchmentScrap)) => &[keep_with_parchment],
        Some(_) => &[keep_without],
        None if keep_without == keep_with_parchment => &[keep_without],
        None => &[false, true],
    };
    for &keep in keep_variants {
        let ench = keep.then_some(Effect::Weapon(bs.enchantment));
        let glyph = keep.then_some(Effect::Armor(bs.glyph));
        let candidates = [
            (Some(bs.weapons[0]), ench),
            (Some(bs.weapons[1]), ench),
            (bs.missile.item_id(), ench),
            (Some(bs.armor), glyph),
        ];
        for (idx, (item, effect)) in candidates.into_iter().enumerate() {
            let Some(item) = item else { continue };
            let world_item = WorldItem::from_equipment_roll(
                item,
                EquipmentRoll {
                    upgrade: bs.upgrade,
                    effect,
                    cursed: false,
                },
                bs.depth,
                ItemSource::BlacksmithReward,
                Accessibility::Choice {
                    group: 0,
                    option: u8::try_from(idx).unwrap_or(0),
                },
            );
            if req.matches(&world_item) {
                return true;
            }
        }
    }
    false
}
