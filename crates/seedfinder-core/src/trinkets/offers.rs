//! Fast private-deck reads before constructing a dungeon run.
use super::{INITIAL_OFFER_COUNT, draw_order_from_generator};
use crate::catalog::ItemId;
use crate::rng::{JUMP_32, JavaRandom, LCG_MASK, lcg_jump_params, scramble_seed};
use crate::run::{GeneratorCategory, GeneratorState, RunState};
use crate::seed::DungeonSeed;

mod compile;
mod filter;
mod order;
mod retry;

pub(crate) use filter::OfferFilter;
pub(crate) use order::gpu_prefers_feelings_first;

pub(super) const TRINKET_IDS: [ItemId; 17] = [
    ItemId::RatSkull,
    ItemId::ParchmentScrap,
    ItemId::PetrifiedSeed,
    ItemId::ExoticCrystals,
    ItemId::MossyClump,
    ItemId::DimensionalSundial,
    ItemId::ThirteenLeafClover,
    ItemId::TrapMechanism,
    ItemId::MimicTooth,
    ItemId::WondrousResin,
    ItemId::EyeOfNewt,
    ItemId::SaltCube,
    ItemId::VialOfBlood,
    ItemId::ShardOfOblivion,
    ItemId::ChaoticCenser,
    ItemId::FerretTuft,
    ItemId::CrackedSpyglass,
];

/// 5-bit packed initial deck `0..17` in a single `u128` (85 bits).
pub(super) const INIT_DECK: u128 = {
    let mut deck = 0_u128;
    let mut i = 0_u32;
    while i < 17 {
        deck |= (i as u128) << (5 * i);
        i += 1;
    }
    deck
};

#[inline]
pub(super) fn card_index(id: ItemId) -> Option<usize> {
    let start = ItemId::RatSkull as usize;
    let raw = id as usize;
    (raw >= start && raw < start + TRINKET_IDS.len() && TRINKET_IDS[raw - start] == id)
        .then_some(raw - start)
}

pub(crate) fn initial_offers(seed: DungeonSeed) -> [ItemId; INITIAL_OFFER_COUNT] {
    let dungeon_seed = i64::try_from(seed.value()).expect("seed fits i64");
    offer_indices_4(trinket_seed(dungeon_seed)).map(|i| TRINKET_IDS[i as usize])
}

pub(crate) fn initial_offers_from_generator(
    generator: &GeneratorState,
) -> [ItemId; INITIAL_OFFER_COUNT] {
    let deck = generator.category(GeneratorCategory::Trinket);
    if deck.dropped == 0 && deck.probabilities.as_slice() == [1.0; 17] {
        return offer_indices_4(deck.seed.expect("valid trinket deck"))
            .map(|i| TRINKET_IDS[i as usize]);
    }
    draw_order_from_generator(generator)
}

pub(super) fn order_for_dungeon_seed(dungeon_seed: i64) -> [ItemId; 17] {
    order_indices(trinket_seed(dungeon_seed)).map(|i| TRINKET_IDS[usize::from(i)])
}

#[inline]
pub(super) fn order_indices(seed: i64) -> [u8; 17] {
    let state = JavaRandom::new(scramble_seed(seed)).state();
    let mut deck = INIT_DECK;
    let mut out = [0_u8; 17];
    for (d, slot) in out[..16].iter_mut().enumerate() {
        let (m, add) = JUMP_32[2 * d];
        let jumped = state.wrapping_mul(m).wrapping_add(add) & LCG_MASK;
        #[allow(clippy::cast_possible_truncation)]
        let bits = (jumped >> 24) as u32;
        #[allow(clippy::cast_possible_truncation)]
        let rank = offer_rank(bits, 17 - d as u32);
        let shift = 5 * rank;
        #[allow(clippy::cast_possible_truncation)]
        {
            *slot = ((deck >> shift) & 0x1F) as u8;
        }
        let low_mask = (1_u128 << shift) - 1;
        deck = (deck & low_mask) | ((deck >> 5) & !low_mask);
    }
    #[allow(clippy::cast_possible_truncation)]
    {
        out[16] = (deck & 0x1F) as u8;
    }
    out
}

#[inline]
pub(super) fn restore(rank: u32, removed: u32) -> u32 {
    rank + u32::from(rank >= removed)
}

/// The private deck uses the first float of each pair of RNG draws. Jump
/// independently to draw numbers 1, 3, 5 and 7. Undo the previous removals
/// in reverse order to translate each rank to an original card index.
#[inline]
pub(super) fn offer_indices_4(seed: i64) -> [u32; INITIAL_OFFER_COUNT] {
    let state = JavaRandom::new(scramble_seed(seed)).state();
    let draw = |index: usize| {
        let (m, add) = JUMP_32[index];
        let jumped = state.wrapping_mul(m).wrapping_add(add) & LCG_MASK;
        #[allow(clippy::cast_possible_truncation)]
        {
            (jumped >> 24) as u32
        }
    };
    let first = (draw(0) * 17) >> 24;
    let second = draw(2) >> 20;
    let third = (draw(4) * 15) >> 24;
    let fourth = offer_rank(draw(6), 14);
    [
        first,
        restore(second, first),
        restore(restore(third, second), first),
        restore(restore(restore(fourth, third), second), first),
    ]
}

/// Exact branchless integer replica of `((bits as f32 / 2^24) * count as f32) as u32`
/// across all `bits in 0..2^24` and `count in 1..=100`.
#[inline]
pub(super) fn offer_rank(bits: u32, count: u32) -> u32 {
    let product = bits * count;
    let half_ulp = 0x80_u32 >> (product | 1).leading_zeros();
    (product + half_ulp) >> 24
}

// Three appearance decks (including their final Int(1)), special room
// shuffles, five secret count floats, secret shuffle, overall deck Int(2).
// Trinket is the first private seed. Only non-power-of-two Int draws can
// retry, so they are the only states needed to validate the single jump.
const PREFIX: u64 = 3 * 12 + 8 + 9 + 5 + 11 + 1;
const PREFIX_JUMP: (u64, u64) = lcg_jump_params(PREFIX);

#[inline]
pub(super) fn trinket_seed(dungeon_seed: i64) -> i64 {
    let state = JavaRandom::new(scramble_seed(dungeon_seed.wrapping_add(1))).state();
    if retry::possible(state) {
        return replay_seed(dungeon_seed);
    }
    JavaRandom::from_raw_state(
        state
            .wrapping_mul(PREFIX_JUMP.0)
            .wrapping_add(PREFIX_JUMP.1),
    )
    .next_i64()
}

pub(super) type PrefixRetryConstants = (u32, (u64, u64), [(u32, u32, u32); 43]);

/// Exports the 70-draw jump and 43 retry triples for WGSL constant parity tests.
pub(super) const fn prefix_retry_constants() -> PrefixRetryConstants {
    (
        retry::POSSIBLE_THRESHOLD,
        PREFIX_JUMP,
        retry::retry_triples(),
    )
}

#[cold]
#[inline(never)]
fn replay_seed(dungeon_seed: i64) -> i64 {
    RunState::new(dungeon_seed)
        .generator
        .category(GeneratorCategory::Trinket)
        .seed
        .expect("valid trinket deck")
}

#[cfg(test)]
mod filter_tests;
#[cfg(test)]
mod tests;
