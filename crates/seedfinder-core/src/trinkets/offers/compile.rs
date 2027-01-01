//! Compilation and cost/survival estimation for [`OfferFilter`].

use super::card_index;
use super::filter::{ALL_CARDS_MASK, CardSlot, DECK_SIZE, NO_LIMIT, OfferFilter, kuhn_assign};
use crate::catalog::ItemKind;
use crate::query::Requirement;

struct RawSlot {
    limits: [u8; DECK_SIZE],
    cards_mask: u32,
}

impl RawSlot {
    fn parse(slot: &[Requirement]) -> Self {
        let mut limits = [0_u8; DECK_SIZE];
        let mut cards_mask = 0_u32;
        for req in slot {
            #[allow(clippy::cast_possible_truncation)]
            let lim = 4_usize
                .saturating_add(usize::from(req.trinket_transmutations))
                .min(DECK_SIZE) as u8;
            match req.item {
                Some(id) => {
                    if let Some(card) = card_index(id) {
                        limits[card] = limits[card].max(lim);
                        cards_mask |= 1_u32 << card;
                    }
                }
                None if req.kind == ItemKind::Trinket => {
                    for l in &mut limits {
                        *l = (*l).max(lim);
                    }
                    cards_mask = ALL_CARDS_MASK;
                }
                None => {}
            }
        }
        Self { limits, cards_mask }
    }

    fn max_limit(&self) -> u8 {
        self.limits.iter().copied().max().unwrap_or(0)
    }
}

impl CardSlot {
    #[allow(clippy::cast_possible_truncation)]
    fn from_limits(limits: &[u8; DECK_SIZE]) -> Self {
        let (mut always_mask, mut max_limit, mut by_lim) = (0_u32, 0_u8, [0_u32; DECK_SIZE]);
        for (card, &lim) in limits.iter().enumerate() {
            if lim >= 17 {
                always_mask |= 1_u32 << card;
            } else if lim > 0 {
                by_lim[usize::from(lim)] |= 1_u32 << card;
                max_limit = max_limit.max(lim);
            }
        }
        let by_limit = by_lim
            .iter()
            .enumerate()
            .skip(4)
            .filter_map(|(l, &m)| (m != 0).then_some((l as u8, m)))
            .collect();
        Self {
            max_limit,
            always_mask,
            by_limit,
        }
    }

    fn finite_card_count(&self) -> u32 {
        self.by_limit.iter().map(|&(_, m)| m.count_ones()).sum()
    }
}

fn static_kuhn_fit(masks: &[u32]) -> bool {
    let mut choices = [0_u32; DECK_SIZE];
    let mut owners = [usize::MAX; DECK_SIZE];
    for (slot_idx, &mask) in masks.iter().enumerate() {
        choices[slot_idx] = mask;
        if !kuhn_assign(slot_idx, &choices, &mut owners, &mut 0) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_lines)]
pub(super) fn compile_offer_filter(slots: &[Vec<Requirement>]) -> OfferFilter {
    let (mut nb, mut blankets) = (Vec::new(), Vec::new());
    for slot in slots {
        let raw = RawSlot::parse(slot);
        if slot.is_empty() || raw.cards_mask == 0 {
            return OfferFilter::impossible();
        }
        if slot[0].blanket {
            blankets.push(raw);
        } else {
            nb.push(raw);
        }
    }

    let (mut reserved_mask, mut req_limit, mut reserved_limits) =
        (0_u32, [NO_LIMIT; DECK_SIZE], Vec::new());

    // Fixed-point singleton reservation across non-blanket slots only.
    while let Some(pos) = nb.iter().position(|s| s.cards_mask.count_ones() <= 1) {
        let singleton = nb.swap_remove(pos);
        if singleton.cards_mask == 0 {
            return OfferFilter::impossible();
        }
        let card = singleton.cards_mask.trailing_zeros() as usize;
        let bit = 1_u32 << card;
        if (reserved_mask & bit) != 0 {
            return OfferFilter::impossible();
        }
        let lim = singleton.limits[card];
        reserved_mask |= bit;
        req_limit[card] = req_limit[card].min(lim);
        reserved_limits.push(lim);
        for other in &mut nb {
            if (other.cards_mask & bit) != 0 {
                other.cards_mask &= !bit;
                other.limits[card] = 0;
                if other.cards_mask == 0 {
                    return OfferFilter::impossible();
                }
            }
        }
    }

    if nb.len() + reserved_limits.len() > DECK_SIZE
        || (4..=16_u8).any(|lim| {
            reserved_limits.iter().filter(|&&l| l <= lim).count()
                + nb.iter().filter(|s| s.max_limit() <= lim).count()
                > usize::from(lim)
        })
    {
        return OfferFilter::impossible();
    }

    // Split remaining non-blanket slots into disjoint ORs vs overlapping match slots.
    let mut card_freq = [0_u8; DECK_SIZE];
    for s in &nb {
        let mut m = s.cards_mask;
        while m != 0 {
            card_freq[m.trailing_zeros() as usize] += 1;
            m &= m - 1;
        }
    }
    let (mut or_slots, mut match_slots, mut match_static) = (Vec::new(), Vec::new(), [0_u32; 17]);
    for s in &nb {
        let shared = (0..DECK_SIZE).any(|c| (s.cards_mask & (1 << c)) != 0 && card_freq[c] > 1);
        let compiled = CardSlot::from_limits(&s.limits);
        if shared {
            match_static[match_slots.len()] = s.cards_mask;
            match_slots.push(compiled);
        } else if compiled.always_mask == 0 && !s.limits.iter().all(|&l| l >= 4) {
            or_slots.push(compiled);
        }
    }

    if !match_slots.is_empty() {
        if !static_kuhn_fit(&match_static[..match_slots.len()]) {
            return OfferFilter::impossible();
        }
        if match_slots.iter().all(|s| s.by_limit.is_empty()) {
            match_slots.clear();
        }
    }

    // Blankets consume no deck cards and never reserve cards from non-blanket slots.
    for bl in &blankets {
        if bl.cards_mask.is_power_of_two() {
            let card = bl.cards_mask.trailing_zeros() as usize;
            req_limit[card] = req_limit[card].min(bl.limits[card]);
        } else if !(0..DECK_SIZE).any(|c| bl.limits[c] > 0 && req_limit[c] <= bl.limits[c])
            && !bl.limits.iter().all(|&l| l >= 4)
        {
            let compiled = CardSlot::from_limits(&bl.limits);
            if compiled.always_mask == 0 {
                or_slots.push(compiled);
            }
        }
    }

    let (mut required_at, mut max_draw) = ([0_u32; DECK_SIZE], 0_u8);
    for (card, &lim) in req_limit.iter().enumerate() {
        if (4..17).contains(&lim) {
            required_at[usize::from(lim)] |= 1_u32 << card;
            max_draw = max_draw.max(lim);
        }
    }
    let mut cum_req = 0_u32;
    for (lim, &mask) in required_at.iter().enumerate().skip(4) {
        cum_req += mask.count_ones();
        if cum_req as usize > lim {
            return OfferFilter::impossible();
        }
    }

    or_slots.retain(|slot| {
        !slot.by_limit.iter().any(|&(lim, mut mask)| {
            while mask != 0 {
                if req_limit[mask.trailing_zeros() as usize] <= lim {
                    return true;
                }
                mask &= mask - 1;
            }
            false
        })
    });

    let mut or_deadline_mask = 0_u32;
    for slot in &or_slots {
        max_draw = max_draw.max(slot.max_limit);
        or_deadline_mask |= 1_u32 << slot.max_limit;
    }
    for slot in &match_slots {
        max_draw = max_draw.max(slot.max_limit);
    }

    OfferFilter {
        impossible: false,
        max_draw,
        required_at,
        or_deadline_mask,
        or_slots,
        match_slots,
    }
}

impl OfferFilter {
    /// Estimated `(survival_prob, cost)` for Smith's-rule pre-init ordering.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn survival_and_cost(&self) -> (f64, f64) {
        if self.impossible {
            return (0.0, 0.0);
        }
        if self.max_draw == 0 {
            return (1.0, 0.0);
        }
        let (mut survival, mut assigned) = (1.0_f64, 0_u32);
        for (lim, &mask) in self.required_at.iter().enumerate().skip(4) {
            for _ in 0..mask.count_ones() {
                if (lim as u32) <= assigned {
                    return (0.0, 0.0);
                }
                survival *= f64::from(lim as u32 - assigned) / f64::from(17 - assigned);
                assigned += 1;
            }
        }
        for slot in self.or_slots.iter().chain(&self.match_slots) {
            if slot.always_mask != 0 || slot.max_limit == 0 {
                continue;
            }
            let cards = slot.finite_card_count();
            let miss_pool = 17_u32.saturating_sub(u32::from(slot.max_limit));
            if cards <= miss_pool {
                let miss = (0..cards).fold(1.0_f64, |acc, j| {
                    acc * f64::from(miss_pool - j) / f64::from(17 - j)
                });
                survival *= (1.0 - miss).clamp(0.0, 1.0);
            }
        }
        (
            survival.clamp(0.0, 1.0),
            2.5 + 0.15 * f64::from(self.max_draw),
        )
    }
}
