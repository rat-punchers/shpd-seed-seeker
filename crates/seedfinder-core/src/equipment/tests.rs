use crate::catalog::{ALL_ARMOR_EFFECTS, ALL_WEAPON_EFFECTS, ArmorEffect, Effect, WeaponEffect};
use crate::rng::RandomStack;

use super::{
    ARMOR_COMMON, ARMOR_CURSES, ARMOR_RARE, ARMOR_UNCOMMON, EquipmentRoll, WEAPON_COMMON,
    WEAPON_CURSES, WEAPON_RARE, WEAPON_UNCOMMON, roll_armor, roll_wand, roll_weapon,
};

fn stack(seed: i64) -> RandomStack {
    let mut random = RandomStack::with_base_seed(0);
    random.push(seed);
    random
}

/// The catalog enums (and so the effect wire codes) follow the game
/// journal: enchantments by rarity, then the curses. The rarity lists
/// here are the source of that order.
#[test]
fn catalog_order_is_the_journal_order() {
    let weapon: Vec<WeaponEffect> = WEAPON_COMMON
        .into_iter()
        .chain(WEAPON_UNCOMMON)
        .chain(WEAPON_RARE)
        .chain(WEAPON_CURSES)
        .collect();
    assert_eq!(weapon, ALL_WEAPON_EFFECTS);
    assert!(
        weapon
            .windows(2)
            .all(|pair| (pair[0] as u8) < (pair[1] as u8))
    );

    let armor: Vec<ArmorEffect> = ARMOR_COMMON
        .into_iter()
        .chain(ARMOR_UNCOMMON)
        .chain(ARMOR_RARE)
        .chain(ARMOR_CURSES)
        .collect();
    assert_eq!(armor, ALL_ARMOR_EFFECTS);
    assert!(
        armor
            .windows(2)
            .all(|pair| (pair[0] as u8) < (pair[1] as u8))
    );
}

#[test]
fn actual_java_game_sequence_matches_for_abc_numeric_seed() {
    let mut random = stack(8_687_205_886);
    assert_eq!(
        roll_weapon(&mut random),
        EquipmentRoll {
            upgrade: 2,
            effect: None,
            cursed: false
        }
    );
    assert_eq!(
        roll_armor(&mut random),
        EquipmentRoll {
            upgrade: 0,
            effect: None,
            cursed: false
        }
    );
    assert_eq!(
        roll_wand(&mut random),
        EquipmentRoll {
            upgrade: 0,
            effect: None,
            cursed: false
        }
    );
    assert_eq!(roll_weapon(&mut random).upgrade, 0);
    assert_eq!(roll_armor(&mut random).upgrade, 0);
    assert_eq!(roll_wand(&mut random).upgrade, 0);
}

#[test]
fn actual_java_game_curse_and_enchantment_fixtures_match() {
    let weapon_zero = roll_weapon(&mut stack(0));
    assert_eq!(weapon_zero.upgrade, 0);
    assert_eq!(
        weapon_zero.effect,
        Some(Effect::Weapon(WeaponEffect::Polarized))
    );
    assert!(weapon_zero.cursed);

    let armor_zero = roll_armor(&mut stack(0));
    assert_eq!(
        armor_zero.effect,
        Some(Effect::Armor(ArmorEffect::Overgrowth))
    );
    assert!(armor_zero.cursed);

    let weapon_nine = roll_weapon(&mut stack(9));
    assert_eq!(
        weapon_nine.effect,
        Some(Effect::Weapon(WeaponEffect::Blazing))
    );
    assert!(!weapon_nine.cursed);

    let armor_nine = roll_armor(&mut stack(9));
    assert_eq!(
        armor_nine.effect,
        Some(Effect::Armor(ArmorEffect::Potential))
    );
    assert!(!armor_nine.cursed);
}

#[test]
fn skipped_effect_has_the_same_draw_as_a_filtered_list() {
    fn reference<T: Copy + PartialEq>(random: &mut RandomStack, tables: [&[T]; 3], ignore: T) -> T {
        let rarity = random.chances(&[50.0, 40.0, 10.0]).unwrap();
        let mut choices = tables[rarity].to_vec();
        choices.retain(|&value| value != ignore);
        let index = random.int_bound(i32::try_from(choices.len()).unwrap());
        choices[usize::try_from(index).unwrap()]
    }

    let mut expected = stack(123);
    let mut actual = expected.clone();
    for _ in 0..16 {
        for &effect in ALL_WEAPON_EFFECTS {
            assert_eq!(
                super::random_weapon_enchantment_ignoring(&mut actual, Some(effect)),
                reference(
                    &mut expected,
                    [&WEAPON_COMMON, &WEAPON_UNCOMMON, &WEAPON_RARE],
                    effect
                ),
            );
        }
        for &effect in ALL_ARMOR_EFFECTS {
            assert_eq!(
                super::random_armor_glyph_ignoring(&mut actual, Some(effect)),
                reference(
                    &mut expected,
                    [&ARMOR_COMMON, &ARMOR_UNCOMMON, &ARMOR_RARE],
                    effect
                ),
            );
        }
        assert_eq!(actual.int(), expected.int());
    }
}
