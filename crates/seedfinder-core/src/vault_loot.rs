//! Exact v4.0.0 `VaultLevel` loot tables: the four equipment tiers, the
//! consumable lists, the solve-item lookups, and the `itemsToSpawn` queue.
//!
//! `setupEquipmentAtTier` rolls six items per tier straight from the outer
//! depth stream: two melee weapons, a thrown weapon, a fixed armor class, a
//! wand, and a ring. Class identity comes from `Generator.randomUsingDefaults`
//! (default weights, no deck mutation) and then `Item.random()`; the vault
//! then overrides the level and re-rolls or clears the enchantment/glyph
//! with `Random.Int(3) >= lootTier`. `createEquipment` later hands the items
//! out in index order, clears their curse flag, and identifies them.
//!
//! Consumable lists are built from seeded `Random.oneOf` picks but then
//! shuffled with the unseeded `Collections.shuffle(List)`. Only the fixed
//! Potion of Healing that tiers 0–2 insert at index zero is reproducible;
//! every other draw from those lists is recorded as an opaque slot.

// Ports of upstream methods keep their unchecked Java invariants, and
// `setupEquipmentAtTier` is deliberately one long method mirroring upstream.
#![allow(clippy::missing_panics_doc, clippy::too_many_lines)]

use crate::catalog::{Effect, ITEMS, ItemId, ItemKind, item as catalog_item};
use crate::equipment::{
    random_armor_glyph, random_weapon_enchantment_ignoring, roll_wand,
    weapon_effect as initial_weapon_effect, weapon_outer,
};
use crate::generator::{
    FoodKind, MISSILE_TIER_2_ITEMS, MISSILE_TIER_3_ITEMS, MISSILE_TIER_4_ITEMS,
    MISSILE_TIER_5_ITEMS, RING_ITEMS, SeedKind, StoneKind, WAND_ITEMS, WEAPON_TIER_2_ITEMS,
    WEAPON_TIER_3_ITEMS, WEAPON_TIER_4_ITEMS, WEAPON_TIER_5_ITEMS,
};
use crate::model::ItemSource;
use crate::query::{EffectRequirement, Requirement};
use crate::rng::RandomStack;
use crate::run::{GeneratorCategory, PotionKind, ScrollKind};

pub(crate) const EXCLUDED_WANDS: [ItemId; 3] = [
    ItemId::WandRegrowth,
    ItemId::WandTransfusion,
    ItemId::WandCorruption,
];
pub(crate) const EXCLUDED_RINGS: [ItemId; 3] =
    [ItemId::RingWealth, ItemId::RingMight, ItemId::RingForce];

/// Equipment family of a vault loot item, as the Java class hierarchy sees
/// it: wands are not `EquipableItem`s, everything else here is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum VaultEquipmentKind {
    MeleeWeapon,
    ThrownWeapon,
    Armor,
    Wand,
    Ring,
}

/// One rolled vault equipment item after `createEquipment` cleaned it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct VaultEquipment {
    pub kind: VaultEquipmentKind,
    pub item: ItemId,
    pub upgrade: u8,
    pub effect: Option<Effect>,
    /// `Item.quantity()`: thrown weapons come in stacks of three.
    pub quantity: i32,
}

impl VaultEquipment {
    /// Java `EquipableItem` membership (`findPrizeItem(EquipableItem.class)`).
    #[must_use]
    pub const fn is_equipable(self) -> bool {
        !matches!(self.kind, VaultEquipmentKind::Wand)
    }
}

/// A consumable whose identity is fixed by the depth stream.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum VaultConsumable {
    Potion(PotionKind),
    Seed(SeedKind),
    Scroll(ScrollKind),
    Stone(StoneKind),
}

/// Every item that can appear in a vault heap or in `itemsToSpawn`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum VaultItem {
    Equipment(VaultEquipment),
    /// The plain `Dart` stack of two queued by `VaultLevel.build()`.
    Dart,
    Consumable(VaultConsumable),
    /// A draw from one of the unseeded-shuffled consumable lists. `slot` is
    /// the position within the shuffled part of the list and `refill` counts
    /// how many times that list had been rebuilt, so draws stay distinct.
    ShuffledConsumable {
        tier: u8,
        refill: u8,
        slot: u8,
    },
    Food(FoodKind),
    DwarfToken,
    VaultBeacon,
    Torch,
    ImpStatue,
    /// `Imp.Quest.rewardOptions[index]`, emitted on the City floor.
    ImpRewardOption(u8),
}

impl VaultItem {
    #[must_use]
    pub const fn equipment(self) -> Option<VaultEquipment> {
        match self {
            Self::Equipment(equipment) => Some(equipment),
            _ => None,
        }
    }

    /// `EquipableItem.class.isInstance(item)`.
    #[must_use]
    pub const fn is_equipable(self) -> bool {
        match self {
            Self::Equipment(equipment) => equipment.is_equipable(),
            Self::Dart => true,
            _ => false,
        }
    }
}

/// All vault class tables have equal positive weights followed by at most
/// one zero-weight slot. Preserve Java's rounded float product *before*
/// dividing by the slot weight (multiplying by the class count can differ).
#[inline]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn default_class(random: &mut RandomStack, category: GeneratorCategory) -> ItemId {
    use GeneratorCategory as C;
    match category {
        C::WeaponTier2 => WEAPON_TIER_2_ITEMS[random.float_bound(12.0) as usize / 2],
        C::WeaponTier3 => WEAPON_TIER_3_ITEMS[random.float_bound(12.0) as usize / 2],
        C::WeaponTier4 => WEAPON_TIER_4_ITEMS[random.float_bound(14.0) as usize / 2],
        C::WeaponTier5 => WEAPON_TIER_5_ITEMS[random.float_bound(14.0) as usize / 2],
        C::MissileTier2 => MISSILE_TIER_2_ITEMS[random.float_bound(9.0) as usize / 3].item_id(),
        C::MissileTier3 => MISSILE_TIER_3_ITEMS[random.float_bound(9.0) as usize / 3].item_id(),
        C::MissileTier4 => MISSILE_TIER_4_ITEMS[random.float_bound(9.0) as usize / 3].item_id(),
        C::MissileTier5 => MISSILE_TIER_5_ITEMS[random.float_bound(9.0) as usize / 3].item_id(),
        C::Wand => Some(WAND_ITEMS[random.float_bound(39.0) as usize / 3]),
        C::Ring => Some(RING_ITEMS[random.float_bound(36.0) as usize / 3].item_id()),
        _ => unreachable!("vault equipment uses fixed-table categories only"),
    }
    .expect("zero-weight classes are never selected")
}

/// `Generator.randomUsingDefaults(Category.FOOD)`: `Random.chances({4,1,0})`
/// then `Food.random()`, which draws nothing.
pub fn random_food_using_defaults(random: &mut RandomStack) -> FoodKind {
    let probabilities = GeneratorCategory::Food
        .primary_probabilities()
        .expect("food has a default table");
    match random
        .chances(probabilities)
        .expect("food table has positive weight")
    {
        0 => FoodKind::Ration,
        1 => FoodKind::Pasty,
        _ => FoodKind::MysteryMeat,
    }
}

const FIRST_WEAPON_CATEGORIES: [GeneratorCategory; 4] = [
    GeneratorCategory::WeaponTier2,
    GeneratorCategory::WeaponTier2,
    GeneratorCategory::WeaponTier3,
    GeneratorCategory::WeaponTier4,
];
const SECOND_WEAPON_CATEGORIES: [GeneratorCategory; 4] = [
    GeneratorCategory::WeaponTier2,
    GeneratorCategory::WeaponTier3,
    GeneratorCategory::WeaponTier4,
    GeneratorCategory::WeaponTier5,
];
const MISSILE_CATEGORIES: [GeneratorCategory; 4] = [
    GeneratorCategory::MissileTier2,
    GeneratorCategory::MissileTier3,
    GeneratorCategory::MissileTier4,
    GeneratorCategory::MissileTier5,
];
const ARMOR_CLASSES: [ItemId; 4] = [
    ItemId::LeatherArmor,
    ItemId::MailArmor,
    ItemId::ScaleArmor,
    ItemId::PlateArmor,
];

/// `VaultLevel.equipmentLoot`, `lowerTierIdx`, `higherTierIdx`, and the
/// `generatedClasses` duplicate-rejection set.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VaultEquipmentLoot {
    tiers: [Option<[Option<VaultEquipment>; 6]>; 4],
    lower_tier_index: usize,
    higher_tier_index: usize,
    generated_classes: [u64; ITEMS.len().div_ceil(64)],
}

impl VaultEquipmentLoot {
    /// Returns true on the first occurrence. Classes remain seen across refills.
    fn record_class(&mut self, item: ItemId) -> bool {
        let word = &mut self.generated_classes[item as usize / 64];
        let bit = 1_u64 << (item as usize % 64);
        let fresh = *word & bit == 0;
        *word |= bit;
        fresh
    }

    fn draw_weapon(
        &mut self,
        random: &mut RandomStack,
        category: GeneratorCategory,
        allow_duplicate: bool,
    ) -> (ItemId, i64) {
        loop {
            let item = default_class(random, category);
            let (_, seed) = weapon_outer(random);
            if self.record_class(item) || allow_duplicate {
                return (item, seed);
            }
        }
    }

    /// Items still held by one tier, in slot order.
    #[must_use]
    pub fn tier(&self, tier: usize) -> Option<&[Option<VaultEquipment>; 6]> {
        self.tiers[tier].as_ref()
    }

    /// `VaultLevel.setupEquipment()`: (re)generate every tier that is unset
    /// or fully handed out, in tier order.
    pub fn setup_equipment(&mut self, random: &mut RandomStack) {
        for tier in 0..4 {
            let empty = self.tiers[tier]
                .as_ref()
                .is_none_or(|items| items.iter().all(Option::is_none));
            if empty {
                self.setup_tier(tier, random);
            }
        }
    }

    /// `VaultLevel.setupEquipmentAtTier(lootTier)`.
    #[allow(clippy::cast_possible_truncation)] // tier is 0..=3.
    pub fn setup_tier(&mut self, tier: usize, random: &mut RandomStack) {
        let tier_i32 = i32::try_from(tier).expect("tier is 0..=3");
        let tier_u8 = tier as u8;

        let (item, seed) = self.draw_weapon(random, FIRST_WEAPON_CATEGORIES[tier], tier <= 1);
        let upgrade = if tier == 0 { 0 } else { tier_u8 + 1 };
        let effect = Self::weapon_effect(seed, tier_i32, random);
        let first_weapon = VaultEquipment {
            kind: VaultEquipmentKind::MeleeWeapon,
            item,
            upgrade,
            effect,
            quantity: 1,
        };

        let (item, seed) = self.draw_weapon(random, SECOND_WEAPON_CATEGORIES[tier], tier == 0);
        let effect = Self::weapon_effect(seed, tier_i32, random);
        let second_weapon = VaultEquipment {
            kind: VaultEquipmentKind::MeleeWeapon,
            item,
            upgrade: tier_u8,
            effect,
            quantity: 1,
        };

        let (item, seed) = self.draw_weapon(random, MISSILE_CATEGORIES[tier], false);
        let effect = Self::weapon_effect(seed, tier_i32, random);
        let missile = VaultEquipment {
            kind: VaultEquipmentKind::ThrownWeapon,
            item,
            upgrade: tier_u8,
            effect,
            quantity: 3,
        };

        let armor_item = ARMOR_CLASSES[tier];
        self.record_class(armor_item);
        // A freshly constructed armor carries no glyph, so `inscribe()`
        // ignores nothing.
        let glyph = if random.int_bound(3) >= tier_i32 {
            None
        } else {
            Some(Effect::Armor(random_armor_glyph(random)))
        };
        let armor = VaultEquipment {
            kind: VaultEquipmentKind::Armor,
            item: armor_item,
            upgrade: tier_u8,
            effect: glyph,
            quantity: 1,
        };

        let item = loop {
            let candidate = default_class(random, GeneratorCategory::Wand);
            let _ = roll_wand(random);
            if !EXCLUDED_WANDS.contains(&candidate) && self.record_class(candidate) {
                break candidate;
            }
        };
        let wand = VaultEquipment {
            kind: VaultEquipmentKind::Wand,
            item,
            upgrade: tier_u8,
            effect: None,
            quantity: 1,
        };

        let item = loop {
            let candidate = default_class(random, GeneratorCategory::Ring);
            let _ = roll_wand(random);
            if !EXCLUDED_RINGS.contains(&candidate) && self.record_class(candidate) {
                break candidate;
            }
        };
        let ring = VaultEquipment {
            kind: VaultEquipmentKind::Ring,
            item,
            upgrade: tier_u8,
            effect: None,
            quantity: 1,
        };

        self.tiers[tier] = Some([
            Some(first_weapon),
            Some(second_weapon),
            Some(missile),
            Some(armor),
            Some(wand),
            Some(ring),
        ]);
    }

    /// `Random.Int(3) >= lootTier ? enchant(null) : enchant()`, where
    /// `enchant()` ignores whatever `Weapon.random()` already attached.
    fn weapon_effect(seed: i64, tier: i32, random: &mut RandomStack) -> Option<Effect> {
        if random.int_bound(3) >= tier {
            None
        } else {
            // Only retained weapons with a reroll need their isolated effect.
            let current = initial_weapon_effect(seed, &random.trinket);
            Some(Effect::Weapon(random_weapon_enchantment_ignoring(
                random, current,
            )))
        }
    }

    /// `VaultLevel.createEquipment(lootTier)`.
    pub fn create_equipment(&mut self, tier: usize, random: &mut RandomStack) -> VaultEquipment {
        self.setup_equipment(random);
        let cursor = if tier >= 2 {
            &mut self.higher_tier_index
        } else {
            &mut self.lower_tier_index
        };
        let mut index = *cursor;
        if index >= 6 {
            index = 0;
            *cursor = 0;
        } else {
            *cursor += 1;
        }
        let items = self.tiers[tier]
            .as_mut()
            .expect("setupEquipment fills every tier");
        while items[index].is_none() {
            index += 1;
            if index >= 6 {
                index = 0;
            }
        }
        items[index]
            .take()
            .expect("the null-skipping loop stops on a live slot")
    }
}

/// One `consumableLoot` list: the reproducible healing potion (for tiers
/// 0–2) followed by the unseeded-shuffled remainder.
#[derive(Clone, Debug, Eq, PartialEq)]
struct ConsumableList {
    items: [VaultItem; 5],
    head: u8,
    len: u8,
    refills: u8,
}

impl ConsumableList {
    const fn new() -> Self {
        Self {
            items: [VaultItem::Dart; 5],
            head: 0,
            len: 0,
            refills: 0,
        }
    }

    const fn is_empty(&self) -> bool {
        self.head >= self.len
    }

    fn push(&mut self, item: VaultItem) {
        self.items[usize::from(self.len)] = item;
        self.len += 1;
    }

    fn pop_front(&mut self) -> VaultItem {
        let item = self.items[usize::from(self.head)];
        self.head += 1;
        item
    }
}

/// `VaultLevel.consumableLoot`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultConsumables {
    lists: Option<[ConsumableList; 4]>,
    /// Seeded `Random.oneOf` picks made while building each list, in Java
    /// order, for diagnostics; their placement inside the shuffled list is
    /// not reproducible.
    pub rolled: Vec<(u8, VaultConsumable)>,
    record_rolled: bool,
}

impl Default for VaultConsumables {
    fn default() -> Self {
        Self {
            lists: None,
            rolled: Vec::new(),
            record_rolled: true,
        }
    }
}

impl VaultConsumables {
    #[must_use]
    pub(crate) const fn without_rolled() -> Self {
        Self {
            lists: None,
            rolled: Vec::new(),
            record_rolled: false,
        }
    }

    /// `VaultLevel.setupConsumables()`: every empty list is rebuilt.
    fn setup(&mut self, random: &mut RandomStack) {
        let lists = self
            .lists
            .get_or_insert_with(|| std::array::from_fn(|_| ConsumableList::new()));
        for tier in 0..4_u8 {
            let list = &mut lists[usize::from(tier)];
            if !list.is_empty() {
                continue;
            }
            let picks = roll_consumable_tier(tier, random);
            if self.record_rolled {
                self.rolled
                    .extend(picks.iter().map(|consumable| (tier, *consumable)));
            }
            let refill = list.refills;
            list.refills = list.refills.wrapping_add(1);
            list.head = 0;
            list.len = 0;
            let shuffled_count: u8 = if tier == 3 { 5 } else { 4 };
            if tier < 3 {
                list.push(VaultItem::Consumable(VaultConsumable::Potion(
                    PotionKind::Healing,
                )));
            }
            for slot in 0..shuffled_count {
                list.push(VaultItem::ShuffledConsumable { tier, refill, slot });
            }
        }
    }

    /// `VaultLevel.createConsumabe(tier)`.
    pub fn create_consumable(&mut self, tier: usize, random: &mut RandomStack) -> VaultItem {
        if self
            .lists
            .as_ref()
            .is_none_or(|lists| lists[tier].is_empty())
        {
            self.setup(random);
        }
        let lists = self.lists.as_mut().expect("setup created the lists");
        lists[tier].pop_front()
    }
}

fn one_of<T: Copy>(choices: &[T], random: &mut RandomStack) -> T {
    let bound = i32::try_from(choices.len()).expect("choice table fits Java int");
    choices[usize::try_from(random.int_bound(bound)).expect("Random.Int is non-negative")]
}

/// The four seeded `Random.oneOf` picks for one consumable tier.
fn roll_consumable_tier(tier: u8, random: &mut RandomStack) -> [VaultConsumable; 4] {
    match tier {
        0 => [
            VaultConsumable::Potion(one_of(&[PotionKind::Frost, PotionKind::Levitation], random)),
            VaultConsumable::Seed(one_of(
                &[SeedKind::Mageroyal, SeedKind::Icecap, SeedKind::Stormvine],
                random,
            )),
            VaultConsumable::Scroll(one_of(
                &[ScrollKind::MirrorImage, ScrollKind::Teleportation],
                random,
            )),
            VaultConsumable::Stone(one_of(
                &[StoneKind::Flock, StoneKind::Shock, StoneKind::Fear],
                random,
            )),
        ],
        1 => [
            VaultConsumable::Potion(one_of(
                &[PotionKind::ToxicGas, PotionKind::ParalyticGas],
                random,
            )),
            VaultConsumable::Seed(one_of(
                &[
                    SeedKind::Firebloom,
                    SeedKind::Sorrowmoss,
                    SeedKind::Blindweed,
                ],
                random,
            )),
            VaultConsumable::Scroll(one_of(
                &[ScrollKind::Recharging, ScrollKind::Terror],
                random,
            )),
            VaultConsumable::Stone(one_of(
                &[
                    StoneKind::DeepSleep,
                    StoneKind::Clairvoyance,
                    StoneKind::Aggression,
                ],
                random,
            )),
        ],
        2 => [
            VaultConsumable::Potion(one_of(
                &[PotionKind::MindVision, PotionKind::LiquidFlame],
                random,
            )),
            VaultConsumable::Seed(one_of(
                &[SeedKind::Swiftthistle, SeedKind::Sungrass],
                random,
            )),
            VaultConsumable::Scroll(one_of(
                &[ScrollKind::Lullaby, ScrollKind::MagicMapping],
                random,
            )),
            VaultConsumable::Stone(one_of(&[StoneKind::Blast, StoneKind::Blink], random)),
        ],
        _ => [
            VaultConsumable::Potion(one_of(
                &[PotionKind::Experience, PotionKind::Invisibility],
                random,
            )),
            VaultConsumable::Seed(one_of(&[SeedKind::Earthroot, SeedKind::Starflower], random)),
            VaultConsumable::Scroll(one_of(
                &[ScrollKind::Retribution, ScrollKind::Transmutation],
                random,
            )),
            VaultConsumable::Stone(one_of(
                &[StoneKind::Enchantment, StoneKind::Augmentation],
                random,
            )),
        ],
    }
}

/// `Level.itemsToSpawn` for the vault, with the `findPrizeItem` lookups.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VaultSpawnQueue {
    pub items: Vec<VaultItem>,
}

/// A class filter for `findPrizeItem(Class)`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrizeFilter {
    Equipable,
    StoneOfBlink,
    PotionOfInvisibility,
}

impl PrizeFilter {
    const fn matches(self, item: VaultItem) -> bool {
        match self {
            Self::Equipable => item.is_equipable(),
            Self::StoneOfBlink => matches!(
                item,
                VaultItem::Consumable(VaultConsumable::Stone(StoneKind::Blink))
            ),
            Self::PotionOfInvisibility => matches!(
                item,
                VaultItem::Consumable(VaultConsumable::Potion(PotionKind::Invisibility))
            ),
        }
    }
}

impl VaultSpawnQueue {
    /// `Level.addItemToSpawn`.
    pub fn add(&mut self, item: VaultItem) {
        self.items.push(item);
    }

    /// `Level.findPrizeItem(Class match)`: the first queued instance.
    pub fn find_prize_item(&mut self, filter: PrizeFilter) -> Option<VaultItem> {
        let index = self.items.iter().position(|item| filter.matches(*item))?;
        Some(self.items.remove(index))
    }

    /// `Level.findPrizeItem()`: a Trinket Catalyst first (never queued in
    /// the vault), otherwise `Random.element(itemsToSpawn)`.
    pub fn find_random_prize_item(&mut self, random: &mut RandomStack) -> Option<VaultItem> {
        if self.items.is_empty() {
            return None;
        }
        let bound = i32::try_from(self.items.len()).expect("queue fits Java int");
        let index = usize::try_from(random.int_bound(bound)).expect("Random.Int is non-negative");
        Some(self.items.remove(index))
    }

    /// `VaultLevel.findT3SolveItem()`.
    pub fn find_t3_solve_item(&mut self, random: &mut RandomStack) -> Option<VaultItem> {
        let mut order = [PrizeFilter::StoneOfBlink, PrizeFilter::PotionOfInvisibility];
        random.shuffle_array(&mut order);
        order
            .into_iter()
            .find_map(|filter| self.find_prize_item(filter))
    }

    /// `VaultLevel.findT2SolveItem()`: the same two classes, then the tier
    /// three lookup as a fallback.
    pub fn find_t2_solve_item(&mut self, random: &mut RandomStack) -> Option<VaultItem> {
        let mut order = [PrizeFilter::StoneOfBlink, PrizeFilter::PotionOfInvisibility];
        random.shuffle_array(&mut order);
        if let Some(item) = order
            .into_iter()
            .find_map(|filter| self.find_prize_item(filter))
        {
            return Some(item);
        }
        self.find_t3_solve_item(random)
    }
}

fn weapon_items_for_category(category: GeneratorCategory) -> &'static [Option<ItemId>] {
    match category {
        GeneratorCategory::WeaponTier2 => &WEAPON_TIER_2_ITEMS,
        GeneratorCategory::WeaponTier3 => &WEAPON_TIER_3_ITEMS,
        GeneratorCategory::WeaponTier4 => &WEAPON_TIER_4_ITEMS,
        GeneratorCategory::WeaponTier5 => &WEAPON_TIER_5_ITEMS,
        _ => &[],
    }
}

fn missile_items_for_category(
    category: GeneratorCategory,
) -> &'static [crate::generator::MissileKind] {
    match category {
        GeneratorCategory::MissileTier2 => &MISSILE_TIER_2_ITEMS,
        GeneratorCategory::MissileTier3 => &MISSILE_TIER_3_ITEMS,
        GeneratorCategory::MissileTier4 => &MISSILE_TIER_4_ITEMS,
        GeneratorCategory::MissileTier5 => &MISSILE_TIER_5_ITEMS,
        _ => &[],
    }
}

fn candidate_matches_req(
    req: &Requirement,
    item_id: ItemId,
    upgrade: u8,
    effect_possible: bool,
) -> bool {
    if !effect_possible || req.item.is_some_and(|wanted| wanted != item_id) {
        return false;
    }
    let def = catalog_item(item_id);
    def.kind == req.kind
        && req
            .weapon_category
            .is_none_or(|wanted| def.weapon_category() == Some(wanted))
        && req.tier.matches(def.tier)
        && req.upgrade.matches(upgrade)
}

/// Conservative check for whether a refilled `setup_tier(tier)` batch could
/// ever produce an item satisfying `req`, given that all 24 items in
/// `initial_24` are permanently recorded in `generated_classes`.
///
/// Returns `false` only if the refilled tier cannot hand out a match within
/// the available room and cursor budget.
pub(crate) fn tier_refill_could_match(
    tier: u8,
    req: &Requirement,
    initial_24: &[VaultEquipment; 24],
) -> bool {
    tier_refill_could_match_with(tier, req, |id| initial_24.iter().any(|eq| eq.item == id))
}

/// Seed-independent conservative check for whether a refilled `setup_tier(tier)`
/// batch could match `req` under any initial 24-item vault state.
pub(crate) fn tier_refill_could_match_any(tier: u8, req: &Requirement) -> bool {
    tier_refill_could_match_with(tier, req, |_| false)
}

fn tier_refill_could_match_with(
    tier: u8,
    req: &Requirement,
    in_initial: impl Fn(ItemId) -> bool,
) -> bool {
    if req.trinket_transmutations > 0
        || req.artifact_transmutations > 0
        || req
            .source
            .is_some_and(|src| src != ItemSource::VaultTreasure)
    {
        return false;
    }
    // The two high tiers share a cursor. Seven treasure rooms supply two
    // T2 and two T3 draws, Tokens and SimpleEnemy one more apiece, and at
    // most four Quadrants/EnemyCenter rooms can add one each. The cursor
    // starts at 0,1,2,3,4,5,0,0,1,2. A seventh or eighth draw from one tier
    // can therefore only take a weapon (including skipping a used slot 0).
    // Low tiers share another cursor. After four T0 queue draws and at most
    // one AlternatingFire, a seventh T1 draw starts at 3 or 4. T0 never refills.
    if !matches!(
        (tier, req.kind),
        (1, ItemKind::Armor | ItemKind::Wand) | (2 | 3, ItemKind::Weapon)
    ) {
        return false;
    }
    let t = usize::from(tier);
    let enchant_possible = match req.effect {
        EffectRequirement::Any => true,
        EffectRequirement::OneOf(set) => set.family() == req.kind && set.without_curses().is_some(),
    };

    match req.kind {
        ItemKind::Weapon => {
            let first_upg = tier + 1;
            let first_ok = weapon_items_for_category(FIRST_WEAPON_CATEGORIES[t])
                .iter()
                .flatten()
                .copied()
                .any(|id| {
                    !in_initial(id) && candidate_matches_req(req, id, first_upg, enchant_possible)
                });
            if first_ok {
                return true;
            }
            let second_ok = weapon_items_for_category(SECOND_WEAPON_CATEGORIES[t])
                .iter()
                .flatten()
                .copied()
                .any(|id| {
                    !in_initial(id) && candidate_matches_req(req, id, tier, enchant_possible)
                });
            if second_ok {
                return true;
            }
            missile_items_for_category(MISSILE_CATEGORIES[t])
                .iter()
                .filter_map(|m| m.item_id())
                .any(|id| !in_initial(id) && candidate_matches_req(req, id, tier, enchant_possible))
        }
        ItemKind::Armor => candidate_matches_req(req, ARMOR_CLASSES[t], tier, enchant_possible),
        ItemKind::Wand => {
            let eff_ok = req.effect.matches(None);
            WAND_ITEMS.iter().copied().any(|id| {
                !EXCLUDED_WANDS.contains(&id)
                    && !in_initial(id)
                    && candidate_matches_req(req, id, tier, eff_ok)
            })
        }
        ItemKind::Ring | ItemKind::Artifact | ItemKind::Trinket => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_class_draws_match_vault_probability_tables() {
        let mut expected = RandomStack::with_base_seed(234);
        let mut actual = expected.clone();
        for category in SECOND_WEAPON_CATEGORIES
            .into_iter()
            .chain(MISSILE_CATEGORIES)
            .chain([GeneratorCategory::Wand, GeneratorCategory::Ring])
        {
            let probabilities = category.primary_probabilities().unwrap();
            for _ in 0..32 {
                let index = expected.chances(probabilities).unwrap();
                let item = match category {
                    GeneratorCategory::Wand => WAND_ITEMS[index],
                    GeneratorCategory::Ring => RING_ITEMS[index].item_id(),
                    _ if !weapon_items_for_category(category).is_empty() => {
                        weapon_items_for_category(category)[index].unwrap()
                    }
                    _ => missile_items_for_category(category)[index]
                        .item_id()
                        .unwrap(),
                };
                assert_eq!(default_class(&mut actual, category), item);
            }
        }
        assert_eq!(actual.int(), expected.int());
    }

    #[test]
    fn vault_cursors_limit_equipment_reachable_from_refills() {
        use VaultEquipmentKind::{Armor, MeleeWeapon, ThrownWeapon, Wand};

        for (tiers, expected) in [
            (&[0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1][..], Armor),
            (&[0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 1][..], Wand),
            (&[2, 2, 2, 2, 2, 2, 2][..], MeleeWeapon),
            (&[2, 2, 2, 2, 2, 2, 3, 3, 3, 2][..], ThrownWeapon),
            (&[3, 3, 3, 3, 3, 3, 3, 3][..], MeleeWeapon),
            (&[3, 3, 3, 3, 3, 3, 3, 2, 2, 3][..], ThrownWeapon),
        ] {
            let mut random = RandomStack::with_base_seed(123);
            let mut loot = VaultEquipmentLoot::default();
            let mut last = None;
            for &tier in tiers {
                last = Some(loot.create_equipment(tier, &mut random));
            }
            let item = last.unwrap();
            assert_eq!(item.kind, expected, "{tiers:?}");
            let tier = u8::try_from(*tiers.last().unwrap()).unwrap();
            let req = Requirement::any(catalog_item(item.item).kind);
            assert!(tier_refill_could_match_any(tier, &req));
            assert!(!tier_refill_could_match_any(
                tier,
                &Requirement::any(ItemKind::Ring)
            ));
        }
        assert!(!tier_refill_could_match_any(
            3,
            &Requirement::any(ItemKind::Armor)
        ));
        assert!(!tier_refill_could_match_any(
            2,
            &Requirement::any(ItemKind::Wand)
        ));
        assert!(!tier_refill_could_match_any(
            1,
            &Requirement::any(ItemKind::Weapon)
        ));
    }

    #[test]
    fn create_equipment_cycles_shared_indices_and_skips_taken_slots() {
        let mut random = RandomStack::with_base_seed(0);
        random.push(0x5eed);
        let mut loot = VaultEquipmentLoot::default();
        let tier0: Vec<_> = (0..4)
            .map(|_| loot.create_equipment(0, &mut random))
            .collect();
        assert_eq!(
            tier0.iter().map(|item| item.kind).collect::<Vec<_>>(),
            [
                VaultEquipmentKind::MeleeWeapon,
                VaultEquipmentKind::MeleeWeapon,
                VaultEquipmentKind::ThrownWeapon,
                VaultEquipmentKind::Armor
            ]
        );
        assert!(
            tier0
                .iter()
                .all(|item| item.upgrade == 0 && item.effect.is_none())
        );
        // The lower cursor is shared with tier one: the next tier-one item is
        // slot four (the wand), then the ring, then a wrap back to slot zero.
        let tier1: Vec<_> = (0..4)
            .map(|_| loot.create_equipment(1, &mut random))
            .collect();
        assert_eq!(
            tier1.iter().map(|item| item.kind).collect::<Vec<_>>(),
            [
                VaultEquipmentKind::Wand,
                VaultEquipmentKind::Ring,
                VaultEquipmentKind::MeleeWeapon,
                VaultEquipmentKind::MeleeWeapon
            ]
        );
        assert_eq!(tier1[0].upgrade, 1);
        assert_eq!(tier1[2].upgrade, 2);
        assert_eq!(tier1[3].upgrade, 1);
        // Tier zero still holds its wand and ring untouched.
        let remaining = loot.tier(0).unwrap();
        assert!(remaining[..4].iter().all(Option::is_none));
        assert_eq!(remaining[4].unwrap().kind, VaultEquipmentKind::Wand);
        assert_eq!(remaining[5].unwrap().kind, VaultEquipmentKind::Ring);
    }

    /// Captured from the official v4.0.0-BETA-3 JAR: `new VaultLevel()`,
    /// `Random.pushGenerator(1234567)`, `setupEquipment()`, then the listed
    /// `createEquipment` hand-outs, with `Random.Int()` sampled after each
    /// phase.
    #[test]
    fn setup_equipment_and_hand_outs_match_official_oracle() {
        use crate::catalog::{ArmorEffect, WeaponEffect};
        let mut random = RandomStack::with_base_seed(0);
        random.push(1_234_567);
        let mut loot = VaultEquipmentLoot::default();
        loot.setup_equipment(&mut random);
        assert_eq!(random.int(), -167_166_909);

        let summary = |tier: usize| -> Vec<(ItemId, u8, Option<Effect>)> {
            loot.tier(tier)
                .unwrap()
                .iter()
                .map(|item| {
                    let item = item.unwrap();
                    (item.item, item.upgrade, item.effect)
                })
                .collect()
        };
        assert_eq!(
            summary(0),
            [
                (ItemId::Spear, 0, None),
                (ItemId::Sickle, 0, None),
                (ItemId::Shuriken, 0, None),
                (ItemId::LeatherArmor, 0, None),
                (ItemId::WandLightning, 0, None),
                (ItemId::RingElements, 0, None),
            ]
        );
        assert_eq!(
            summary(1),
            [
                (ItemId::Shortsword, 2, None),
                (ItemId::Sai, 1, None),
                (ItemId::Kunai, 1, None),
                (ItemId::MailArmor, 1, None),
                (ItemId::WandCorrosion, 1, None),
                (ItemId::RingAccuracy, 1, None),
            ]
        );
        assert_eq!(
            summary(2),
            [
                (
                    ItemId::Whip,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Shocking))
                ),
                (ItemId::Longsword, 2, None),
                (
                    ItemId::Tomahawk,
                    2,
                    Some(Effect::Weapon(WeaponEffect::Unstable))
                ),
                (
                    ItemId::ScaleArmor,
                    2,
                    Some(Effect::Armor(ArmorEffect::Repulsion))
                ),
                (ItemId::WandDisintegration, 2, None),
                (ItemId::RingEnergy, 2, None),
            ]
        );
        assert_eq!(
            summary(3),
            [
                (
                    ItemId::Katana,
                    4,
                    Some(Effect::Weapon(WeaponEffect::Vorpal))
                ),
                (
                    ItemId::StoneGauntlet,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Vorpal))
                ),
                (
                    ItemId::Trident,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Kinetic))
                ),
                (
                    ItemId::PlateArmor,
                    3,
                    Some(Effect::Armor(ArmorEffect::Brimstone))
                ),
                (ItemId::WandFireblast, 3, None),
                (ItemId::RingHaste, 3, None),
            ]
        );
        assert_eq!(loot.tier(2).unwrap()[2].unwrap().quantity, 3);

        let sequence = [0, 0, 0, 0, 1, 1, 1, 3, 2, 3, 3, 2, 2, 3, 1, 0, 3];
        let handed: Vec<ItemId> = sequence
            .into_iter()
            .map(|tier| loot.create_equipment(tier, &mut random).item)
            .collect();
        assert_eq!(
            handed,
            [
                ItemId::Spear,
                ItemId::Sickle,
                ItemId::Shuriken,
                ItemId::LeatherArmor,
                ItemId::WandCorrosion,
                ItemId::RingAccuracy,
                ItemId::Shortsword,
                ItemId::Katana,
                ItemId::Longsword,
                ItemId::Trident,
                ItemId::PlateArmor,
                ItemId::WandDisintegration,
                ItemId::RingEnergy,
                ItemId::StoneGauntlet,
                ItemId::Sai,
                ItemId::WandLightning,
                ItemId::WandFireblast,
            ]
        );
        assert_eq!(random.int(), 1_219_675_430);

        // Second official vector: only the tier contents are pinned.
        let mut random = RandomStack::with_base_seed(0);
        random.push(987_654_321);
        let mut loot = VaultEquipmentLoot::default();
        loot.setup_equipment(&mut random);
        assert_eq!(random.int(), -325_163_783);
        let tier3: Vec<(ItemId, u8, Option<Effect>)> = loot
            .tier(3)
            .unwrap()
            .iter()
            .map(|item| {
                let item = item.unwrap();
                (item.item, item.upgrade, item.effect)
            })
            .collect();
        assert_eq!(
            tier3,
            [
                (
                    ItemId::Crossbow,
                    4,
                    Some(Effect::Weapon(WeaponEffect::Chilling))
                ),
                (
                    ItemId::WarHammer,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Eldritch))
                ),
                (
                    ItemId::ThrowingHammer,
                    3,
                    Some(Effect::Weapon(WeaponEffect::Chilling))
                ),
                (
                    ItemId::PlateArmor,
                    3,
                    Some(Effect::Armor(ArmorEffect::Obfuscation))
                ),
                (ItemId::WandCorrosion, 3, None),
                (ItemId::RingEnergy, 3, None),
            ]
        );
        let tier1: Vec<(ItemId, u8, Option<Effect>)> = loot
            .tier(1)
            .unwrap()
            .iter()
            .map(|item| {
                let item = item.unwrap();
                (item.item, item.upgrade, item.effect)
            })
            .collect();
        assert_eq!(
            tier1,
            [
                (ItemId::Sickle, 2, None),
                (ItemId::Sword, 1, None),
                (
                    ItemId::Bolas,
                    1,
                    Some(Effect::Weapon(WeaponEffect::Blazing))
                ),
                (ItemId::MailArmor, 1, None),
                (ItemId::WandDisintegration, 1, None),
                (ItemId::RingEvasion, 1, None),
            ]
        );
    }

    #[test]
    fn tier_three_items_are_always_enchanted_and_tier_zero_never() {
        for seed in 1..40_i64 {
            let mut random = RandomStack::with_base_seed(0);
            random.push(seed);
            let mut loot = VaultEquipmentLoot::default();
            loot.setup_equipment(&mut random);
            let tier0 = loot.tier(0).unwrap();
            assert!(tier0[..4].iter().all(|item| item.unwrap().effect.is_none()));
            let tier3 = loot.tier(3).unwrap();
            assert!(tier3[..4].iter().all(|item| item.unwrap().effect.is_some()));
            assert_eq!(tier3[0].unwrap().upgrade, 4);
            assert_eq!(tier3[1].unwrap().upgrade, 3);
            assert_eq!(tier3[3].unwrap().item, ItemId::PlateArmor);
            let wand = tier3[4].unwrap().item;
            assert!(!matches!(
                wand,
                ItemId::WandRegrowth | ItemId::WandTransfusion | ItemId::WandCorruption
            ));
            let ring = tier3[5].unwrap().item;
            assert!(!matches!(
                ring,
                ItemId::RingWealth | ItemId::RingMight | ItemId::RingForce
            ));
        }
    }

    #[test]
    fn consumable_lists_keep_the_fixed_healing_potion_first() {
        let mut random = RandomStack::with_base_seed(0);
        random.push(3);
        let mut consumables = VaultConsumables::default();
        let first = consumables.create_consumable(0, &mut random);
        assert_eq!(
            first,
            VaultItem::Consumable(VaultConsumable::Potion(PotionKind::Healing))
        );
        assert_eq!(consumables.rolled.len(), 16);
        let second = consumables.create_consumable(0, &mut random);
        assert_eq!(
            second,
            VaultItem::ShuffledConsumable {
                tier: 0,
                refill: 0,
                slot: 0
            }
        );
        let tier3 = consumables.create_consumable(3, &mut random);
        assert_eq!(
            tier3,
            VaultItem::ShuffledConsumable {
                tier: 3,
                refill: 0,
                slot: 0
            }
        );
    }

    #[test]
    fn solve_item_lookups_shuffle_before_searching() {
        let mut random = RandomStack::with_base_seed(0);
        random.push(5);
        let mut queue = VaultSpawnQueue::default();
        queue.add(VaultItem::Consumable(VaultConsumable::Stone(
            StoneKind::Blink,
        )));
        let before = random.clone();
        assert_eq!(
            queue.find_t2_solve_item(&mut random),
            Some(VaultItem::Consumable(VaultConsumable::Stone(
                StoneKind::Blink
            )))
        );
        let mut expected = before;
        let _ = expected.int_bound(2);
        assert_eq!(random.int(), expected.int());
        // Nothing left: both shuffles draw, then None.
        let before = random.clone();
        assert_eq!(queue.find_t2_solve_item(&mut random), None);
        let mut expected = before;
        let _ = expected.int_bound(2);
        let _ = expected.int_bound(2);
        assert_eq!(random.int(), expected.int());
    }
}
