//! Catalyst offers and the first transmutation deck. Reading never mutates the world RNG.
use crate::catalog::ItemId;
use crate::model::WorldItem;
use crate::rng::RandomStack;
use crate::run::{GeneratorCategory, GeneratorState};
use crate::seed::DungeonSeed;

/// Resolve the query's complete selection rule for a single scout or replay.
/// Search batches use the prepared policy in `QueryPlan` instead.
#[must_use]
pub fn selected_for_query(seed: DungeonSeed, query: &crate::query::SearchQuery) -> Option<ItemId> {
    crate::auto_trinkets::AutoTrinketPolicy::prepare(query).map_or_else(
        || resolve_selection(seed, &selection_slots(query)),
        |policy| policy.selected_trinket(seed),
    )
}

/// Validate a saved or manually chosen trinket against the actual initial offers.
///
/// # Errors
/// Rejects unknown IDs and items outside the seed's four initial choices.
pub fn parse_offered(seed: DungeonSeed, id: &str) -> Result<ItemId, String> {
    let selected = crate::catalog::item_by_stable_id(id)
        .ok_or_else(|| format!("unknown trinket: {id}"))?
        .id;
    if !initial_offers(seed).contains(&selected) {
        return Err("selected trinket must be one of the four initial catalyst offers".to_owned());
    }
    Ok(selected)
}

/// The full OR slots which request choosing a trinket. Keep every alternative:
/// even an unchecked alternative makes a multiply matching group ambiguous.
#[must_use]
pub fn selection_slots(query: &crate::query::SearchQuery) -> Vec<Vec<crate::query::Requirement>> {
    query
        .slots()
        .into_iter()
        .filter(|slot| slot.iter().any(|&i| query.requirements[i].select_trinket))
        .map(|slot| slot.into_iter().map(|i| query.requirements[i]).collect())
        .collect()
}

/// Resolve against initial offers, never against the remaining private deck.
/// Multiple distinct matching offers (within or across chosen slots) mean no trinket.
#[must_use]
pub fn resolve_selection(
    seed: DungeonSeed,
    slots: &[Vec<crate::query::Requirement>],
) -> Option<ItemId> {
    if slots.is_empty() {
        return None;
    }
    resolve_selection_from_offers(initial_offers(seed), slots)
}

pub(crate) fn resolve_selection_from_generator(
    generator: &GeneratorState,
    slots: &[Vec<crate::query::Requirement>],
) -> Option<ItemId> {
    if slots.is_empty() {
        return None;
    }
    resolve_selection_from_offers(initial_offers_from_generator(generator), slots)
}

fn resolve_selection_from_offers(
    offers: [ItemId; INITIAL_OFFER_COUNT],
    slots: &[Vec<crate::query::Requirement>],
) -> Option<ItemId> {
    let mut matches = offers.iter().copied().filter(|id| {
        slots.iter().any(|slot| {
            slot.iter()
                .any(|r| r.trinket_transmutations == 0 && r.item == Some(*id))
        })
    });
    let selected = matches.next()?;
    if matches.next().is_some() {
        None
    } else {
        Some(selected)
    }
}

/// Per-run, +3 generation effects. Stored alongside the RNG stack so nested
/// category/effect streams inherit the profile without thread-global state.
#[derive(Clone, Debug, Default)]
pub(crate) struct TrinketEffects {
    pub selected: Option<ItemId>,
    dungeon_seed: i64,
    feelings: Vec<bool>,
    shuffles: u32,
}

impl TrinketEffects {
    pub fn new(selected: Option<ItemId>, dungeon_seed: i64) -> Self {
        Self {
            selected,
            dungeon_seed,
            ..Self::default()
        }
    }
    pub fn is(&self, id: ItemId) -> bool {
        self.selected == Some(id)
    }
    pub fn level(&self, id: ItemId) -> i32 {
        if self.is(id) { 3 } else { -1 }
    }
    pub fn mimic_multiplier(&self) -> f32 {
        if self.is(ItemId::MimicTooth) {
            3.0
        } else {
            1.0
        }
    }
    pub fn exotic_multiplier(&self) -> f32 {
        if self.is(ItemId::RatSkull) { 5.0 } else { 1.0 }
    }
    pub fn exotic_chance(&self) -> f32 {
        if self.is(ItemId::ExoticCrystals) {
            0.8
        } else {
            0.0
        }
    }
    /// `ExoticCrystals.extraConsumableChance()` for level 3 or absent.
    #[allow(clippy::cast_precision_loss)] // Java divides the int level in float precision.
    pub fn extra_consumable_chance(&self) -> f32 {
        let level = self.level(ItemId::ExoticCrystals);
        if level < 0 { 0.0 } else { level as f32 / 3.0 }
    }
    pub fn reveal_chance(&self) -> f32 {
        if self.is(ItemId::TrapMechanism) {
            0.4
        } else {
            0.0
        }
    }
    pub fn curse_multiplier(&self) -> f32 {
        if self.is(ItemId::ParchmentScrap) {
            0.0
        } else {
            1.0
        }
    }
    pub fn enchant_multiplier(&self) -> f32 {
        if self.is(ItemId::ParchmentScrap) {
            10.0
        } else {
            1.0
        }
    }
    pub fn next_feeling(&mut self) -> crate::level_prelude::Feeling {
        use crate::level_prelude::Feeling;
        let moss = self.is(ItemId::MossyClump);
        if self.feelings.is_empty() {
            self.feelings = if moss {
                vec![true, true, false, false, false, false]
            } else {
                vec![true, true, true, false, false, false]
            };
            let mut random = RandomStack::with_base_seed(0);
            random.push(self.dungeon_seed.wrapping_add(1));
            for _ in 0..=self.shuffles {
                random.shuffle_list(&mut self.feelings);
            }
            self.shuffles += 1;
        }
        match (moss, self.feelings.remove(0)) {
            (true, true) => Feeling::Grass,
            (true, false) => Feeling::Water,
            (false, true) => Feeling::Traps,
            (false, false) => Feeling::Chasm,
        }
    }
}

pub const INITIAL_OFFER_COUNT: usize = 4;
/// The remaining unique cards before the first deck refill.
pub const TRANSMUTATION_COUNT: u8 = 13;

/// Complete first private-deck draw order. Brewing consumes all four offers;
/// the remaining 13 are successive transmutations, regardless of the chosen offer.
///
/// # Panics
/// Panics only if a validated dungeon seed or the pinned trinket deck violates
/// its generation invariants.
#[must_use]
pub fn trinket_order(seed: DungeonSeed) -> [ItemId; 17] {
    let dungeon_seed = i64::try_from(seed.value()).expect("seed fits i64");
    offers::order_for_dungeon_seed(dungeon_seed)
}

/// Add virtual transmutation outcomes only when matching a query that needs them.
/// They inherit the catalyst's acquisition constraints, not a claim that enough
/// scrolls exist by that floor. Generated worlds and native scout indices stay intact.
pub(crate) fn matching_items<'a>(
    query: &crate::query::SearchQuery,
    world: &'a crate::model::GeneratedWorld,
) -> std::borrow::Cow<'a, [WorldItem]> {
    use std::borrow::Cow;
    if !query
        .requirements
        .iter()
        .any(|r| r.trinket_transmutations > 0)
    {
        return Cow::Borrowed(&world.items);
    }
    let Some(catalyst) = world
        .items
        .iter()
        .find(|entry| crate::catalog::item(entry.item).kind == crate::catalog::ItemKind::Trinket)
    else {
        return Cow::Borrowed(&world.items);
    };
    let mut items = world.items.clone();
    items.extend(
        trinket_order(world.seed)[INITIAL_OFFER_COUNT..]
            .iter()
            .map(|&item| WorldItem {
                item,
                ..catalyst.clone()
            }),
    );
    Cow::Owned(items)
}

pub(crate) fn order_from_generator(generator: &GeneratorState) -> [ItemId; 17] {
    let deck = generator.category(GeneratorCategory::Trinket);
    if deck.dropped == 0 && deck.probabilities.as_slice() == [1.0; 17] {
        return offers::order_indices(deck.seed.expect("valid trinket deck"))
            .map(|i| offers::TRINKET_IDS[usize::from(i)]);
    }
    draw_order_from_generator(generator)
}

#[doc(hidden)]
pub type PrefixRetryConstants = offers::PrefixRetryConstants;

/// Exposes the 70-draw prefix jump and 43 retry triples for WGSL parity tests.
#[doc(hidden)]
#[must_use]
pub const fn prefix_retry_constants() -> PrefixRetryConstants {
    offers::prefix_retry_constants()
}

mod offers;
pub(crate) use offers::{
    OfferFilter, gpu_prefers_feelings_first, initial_offers, initial_offers_from_generator,
};

fn draw_order_from_generator<const N: usize>(generator: &GeneratorState) -> [ItemId; N] {
    let mut category_state = *generator.category(GeneratorCategory::Trinket);
    std::array::from_fn(|_| {
        let index = crate::generator::draw_seeded_index_from_category(&mut category_state, true)
            .expect("valid trinket deck");
        offers::TRINKET_IDS[index]
    })
}

pub(crate) fn expand_catalyst_offers(items: &mut Vec<WorldItem>, generator: &GeneratorState) {
    let Some(first) = items
        .iter()
        .position(|item| item.item == ItemId::TrinketCatalyst)
    else {
        return;
    };
    let offers = initial_offers_from_generator(generator);
    let mut idx = first;
    while idx < items.len() {
        if items[idx].item == ItemId::TrinketCatalyst {
            let base = items[idx].clone();
            let expanded = offers.map(|item| WorldItem {
                item,
                ..base.clone()
            });
            items.splice(idx..=idx, expanded);
            idx += offers.len();
        } else {
            idx += 1;
        }
    }
}

#[cfg(test)]
mod tests;
