//! Exact compiled filter over the 17-card trinket deck (offers + transmutations).

use super::compile::compile_offer_filter;
use super::{INIT_DECK, TRINKET_IDS, offer_indices_4, offer_rank, restore, trinket_seed};
use crate::query::Requirement;
use crate::rng::{JUMP_32, JavaRandom, LCG_MASK, scramble_seed};
use crate::run::{GeneratorCategory, GeneratorState};

pub(super) const DECK_SIZE: usize = 17;
pub(super) const ALL_CARDS_MASK: u32 = (1_u32 << DECK_SIZE) - 1;
pub(super) const NO_LIMIT: u8 = 18;

#[derive(Clone, Debug)]
pub(super) struct CardSlot {
    pub(super) max_limit: u8,
    pub(super) always_mask: u32,
    pub(super) by_limit: Vec<(u8, u32)>,
}

impl CardSlot {
    #[inline]
    fn available_mask(&self, seen_at: &[u32; DECK_SIZE]) -> u32 {
        let mut avail = self.always_mask;
        for &(lim, mask) in &self.by_limit {
            avail |= seen_at[usize::from(lim)] & mask;
        }
        avail
    }
}

/// Exact pre-init and post-init filter over mandatory trinket slots, covering
/// initial offers (`t=0`), transmutations (`t=1..=13`), blankets, `TrinketCatalyst`,
/// OR-slots, and distinct-card bipartite matching.
#[derive(Clone, Debug, Default)]
pub(crate) struct OfferFilter {
    pub(super) impossible: bool,
    pub(super) max_draw: u8,
    /// Per-prefix-length (`4..=16`) singleton cards that must have appeared by `L` draws.
    pub(super) required_at: [u32; DECK_SIZE],
    /// Bitmask of lengths `L in 4..=16` where an `or_slot` has `max_limit == L`.
    pub(super) or_deadline_mask: u32,
    pub(super) or_slots: Vec<CardSlot>,
    pub(super) match_slots: Vec<CardSlot>,
}

impl OfferFilter {
    pub(crate) fn compile(slots: &[Vec<Requirement>]) -> Self {
        compile_offer_filter(slots)
    }

    pub(super) fn impossible() -> Self {
        Self {
            impossible: true,
            ..Self::default()
        }
    }

    #[inline]
    pub(crate) const fn is_active(&self) -> bool {
        !self.impossible && self.max_draw > 0
    }

    #[inline]
    pub(crate) const fn is_impossible(&self) -> bool {
        self.impossible
    }

    #[cfg(test)]
    pub(crate) fn needs_matching(&self) -> bool {
        !self.match_slots.is_empty()
    }

    #[cfg(test)]
    pub(crate) const fn max_draw(&self) -> u8 {
        self.max_draw
    }

    #[inline]
    pub(crate) fn possible(&self, dungeon_seed: i64) -> bool {
        !self.impossible
            && (self.max_draw == 0 || self.possible_from_trinket_seed(trinket_seed(dungeon_seed)))
    }

    #[inline]
    pub(crate) fn possible_from_generator(&self, generator: &GeneratorState) -> bool {
        if self.impossible {
            return false;
        }
        if self.max_draw == 0 {
            return true;
        }
        let deck = generator.category(GeneratorCategory::Trinket);
        if deck.dropped == 0 && deck.probabilities.as_slice() == [1.0; DECK_SIZE] {
            return self.possible_from_trinket_seed(deck.seed.expect("valid trinket deck"));
        }
        let order = super::super::draw_order_from_generator::<DECK_SIZE>(generator);
        self.check_order(&order)
    }

    #[inline]
    pub(super) fn possible_from_trinket_seed(&self, seed: i64) -> bool {
        match self.max_draw {
            4 => self.check_4(seed),
            5 => self.check_5(seed),
            _ => self.check_general(seed),
        }
    }

    #[inline(always)]
    #[allow(clippy::inline_always)]
    pub(super) fn check_4(&self, seed: i64) -> bool {
        let mask4 = offer_mask4(seed);
        if mask4 & self.required_at[4] != self.required_at[4] {
            return false;
        }
        if self.or_slots.is_empty() && self.match_slots.is_empty() {
            return true;
        }
        if !self.or_slots.iter().all(|s| (mask4 & s.by_limit[0].1) != 0) {
            return false;
        }
        if self.match_slots.is_empty() {
            return true;
        }
        let mut seen_at = [0_u32; DECK_SIZE];
        seen_at[4] = mask4;
        match_slots_fit(&self.match_slots, &seen_at)
    }

    #[inline(always)]
    #[allow(clippy::inline_always)]
    pub(super) fn check_5(&self, seed: i64) -> bool {
        let state = JavaRandom::new(scramble_seed(seed)).state();
        let d0 = (draw_bits(state, 0) * 17) >> 24;
        let d1 = draw_bits(state, 2) >> 20;
        let d2 = (draw_bits(state, 4) * 15) >> 24;
        let d3 = offer_rank(draw_bits(state, 6), 14);
        let c0 = d0;
        let c1 = restore(d1, d0);
        let c2 = restore(restore(d2, d1), d0);
        let c3 = restore(restore(restore(d3, d2), d1), d0);
        let mask4 = (1_u32 << c0) | (1_u32 << c1) | (1_u32 << c2) | (1_u32 << c3);
        let req4 = self.required_at[4];
        if req4 != 0 && (mask4 & req4) != req4 {
            return false;
        }
        if (self.or_deadline_mask & (1_u32 << 4)) != 0
            && !self
                .or_slots
                .iter()
                .filter(|s| s.max_limit == 4)
                .all(|s| (mask4 & s.by_limit[0].1) != 0)
        {
            return false;
        }
        let d4 = (draw_bits(state, 8) * 13) >> 24;
        let c4 = restore(restore(restore(restore(d4, d3), d2), d1), d0);
        let mask5 = mask4 | (1_u32 << c4);
        if (mask5 & self.required_at[5]) != self.required_at[5] {
            return false;
        }
        if self.or_slots.is_empty() && self.match_slots.is_empty() {
            return true;
        }
        let mut seen_at = [0_u32; DECK_SIZE];
        seen_at[4] = mask4;
        seen_at[5] = mask5;
        self.or_slots
            .iter()
            .filter(|s| s.max_limit == 5)
            .all(|s| s.available_mask(&seen_at) != 0)
            && (self.match_slots.is_empty() || match_slots_fit(&self.match_slots, &seen_at))
    }

    pub(super) fn check_general(&self, seed: i64) -> bool {
        let state = JavaRandom::new(scramble_seed(seed)).state();
        let mut deck = INIT_DECK;
        let mut drawn = 0_u32;
        let mut seen_at = [0_u32; DECK_SIZE];
        for d in 0..usize::from(self.max_draw) {
            #[allow(clippy::cast_possible_truncation)]
            let rank = offer_rank(draw_bits(state, 2 * d), 17 - d as u32);
            let shift = 5 * rank;
            #[allow(clippy::cast_possible_truncation)]
            let card = ((deck >> shift) & 0x1F) as u32;
            let low_mask = (1_u128 << shift) - 1;
            deck = (deck & low_mask) | ((deck >> 5) & !low_mask);
            drawn |= 1_u32 << card;
            let len = d + 1;
            seen_at[len] = drawn;
            let req = self.required_at[len];
            if req != 0 && (drawn & req) != req {
                return false;
            }
            if (self.or_deadline_mask & (1_u32 << len)) != 0
                && !self
                    .or_slots
                    .iter()
                    .filter(|s| usize::from(s.max_limit) == len)
                    .all(|s| s.available_mask(&seen_at) != 0)
            {
                return false;
            }
        }
        self.match_slots.is_empty() || match_slots_fit(&self.match_slots, &seen_at)
    }

    fn check_order(&self, order: &[crate::catalog::ItemId; DECK_SIZE]) -> bool {
        let mut seen = 0_u32;
        let mut seen_at = [0_u32; DECK_SIZE];
        for (d, &id) in order.iter().take(usize::from(self.max_draw)).enumerate() {
            if let Some(card) = TRINKET_IDS.iter().position(|&c| c == id) {
                seen |= 1_u32 << card;
            }
            let len = d + 1;
            seen_at[len] = seen;
            let req = self.required_at[len];
            if req != 0 && (seen & req) != req {
                return false;
            }
        }
        self.or_slots
            .iter()
            .all(|s| s.available_mask(&seen_at) != 0)
            && (self.match_slots.is_empty() || match_slots_fit(&self.match_slots, &seen_at))
    }
}

#[inline(always)]
#[allow(clippy::inline_always)]
pub(super) fn offer_mask4(seed: i64) -> u32 {
    let [c0, c1, c2, c3] = offer_indices_4(seed);
    (1_u32 << c0) | (1_u32 << c1) | (1_u32 << c2) | (1_u32 << c3)
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
fn draw_bits(state: u64, jump_index: usize) -> u32 {
    let (m, add) = JUMP_32[jump_index];
    ((state.wrapping_mul(m).wrapping_add(add) & LCG_MASK) >> 24) as u32
}

fn match_slots_fit(match_slots: &[CardSlot], seen_at: &[u32; DECK_SIZE]) -> bool {
    let mut choices = [0_u32; DECK_SIZE];
    let mut owners = [usize::MAX; DECK_SIZE];
    for (slot_idx, slot) in match_slots.iter().enumerate() {
        let mask = slot.available_mask(seen_at);
        if mask == 0 {
            return false;
        }
        choices[slot_idx] = mask;
        if !kuhn_assign(slot_idx, &choices, &mut owners, &mut 0) {
            return false;
        }
    }
    true
}

pub(super) fn kuhn_assign(
    slot: usize,
    choices: &[u32; DECK_SIZE],
    owners: &mut [usize; DECK_SIZE],
    seen: &mut u32,
) -> bool {
    let mut remaining = choices[slot] & !*seen;
    while remaining != 0 {
        let card = remaining.trailing_zeros() as usize;
        *seen |= 1_u32 << card;
        if owners[card] == usize::MAX || kuhn_assign(owners[card], choices, owners, seen) {
            owners[card] = slot;
            return true;
        }
        remaining &= !*seen;
    }
    false
}
