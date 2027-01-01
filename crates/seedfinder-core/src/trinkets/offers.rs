//! Read the first four unit-weight cards before constructing a dungeon run.
use super::{INITIAL_OFFER_COUNT, draw_order_from_generator};
use crate::catalog::ItemId;
use crate::query::Requirement;
use crate::rng::{JUMP_32, JavaRandom, lcg_jump_params, scramble_seed};
use crate::run::{GeneratorCategory, GeneratorState, RunState};
use crate::seed::DungeonSeed;

mod retry;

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

/// Restrict only slots for which *every* alternative must be among the
/// initial four. Later, the full matcher handles shared choices, transmutations
/// and acquisition constraints as usual.
#[derive(Clone, Debug, Default)]
pub(crate) struct OfferFilter {
    required: u32,
    alternatives: Vec<u32>,
}

impl OfferFilter {
    pub(crate) fn compile(slots: &[Vec<Requirement>]) -> Self {
        let mut filter = Self::default();
        for slot in slots {
            let Some(mask) = slot.iter().try_fold(0_u32, |mask, req| {
                if req.trinket_transmutations > 0 {
                    return None;
                }
                let id = req.item?;
                let index = TRINKET_IDS.iter().position(|&card| card == id)?;
                Some(mask | (1 << index))
            }) else {
                continue;
            };
            if mask.is_power_of_two() {
                filter.required |= mask;
            } else if mask != 0 {
                filter.alternatives.push(mask);
            }
        }
        filter
    }

    #[inline]
    pub(crate) fn possible(&self, dungeon_seed: i64) -> bool {
        if self.required == 0 && self.alternatives.is_empty() {
            return true;
        }
        let mask = offer_indices(trinket_seed(dungeon_seed))
            .into_iter()
            .fold(0_u32, |bits, index| bits | (1 << index));
        mask & self.required == self.required && self.alternatives.iter().all(|m| m & mask != 0)
    }
}

pub(crate) fn initial_offers(seed: DungeonSeed) -> [ItemId; INITIAL_OFFER_COUNT] {
    let dungeon_seed = i64::try_from(seed.value()).expect("seed fits i64");
    offer_indices(trinket_seed(dungeon_seed)).map(|i| TRINKET_IDS[i as usize])
}

pub(crate) fn initial_offers_from_generator(
    generator: &GeneratorState,
) -> [ItemId; INITIAL_OFFER_COUNT] {
    let deck = generator.category(GeneratorCategory::Trinket);
    if deck.dropped == 0 && deck.probabilities.as_slice() == [1.0; 17] {
        return offer_indices(deck.seed.expect("valid trinket deck"))
            .map(|i| TRINKET_IDS[i as usize]);
    }
    draw_order_from_generator(generator)
}

/// The private deck uses the first float of each pair of RNG draws. Jump
/// independently to draw numbers 1, 3, 5 and 7. Undo the previous removals
/// in reverse order to translate each rank to an original card index.
#[inline]
fn offer_indices(seed: i64) -> [u32; INITIAL_OFFER_COUNT] {
    let state = JavaRandom::new(scramble_seed(seed)).state();
    let [first, second, third, fourth] = [17, 16, 15, 14].map(|count| {
        let index = 2 * (17 - count) as usize;
        let (m, add) = JUMP_32[index];
        let rng = JavaRandom::from_raw_state(state.wrapping_mul(m).wrapping_add(add));
        // Read the top 24 bits of the jumped state without advancing again.
        #[allow(clippy::cast_possible_truncation)]
        let bits = (rng.state() >> 24) as u32;
        offer_rank(bits, count)
    });
    let restore = |rank, removed| rank + u32::from(rank >= removed);
    [
        first,
        restore(second, first),
        restore(restore(third, second), first),
        restore(restore(restore(fourth, third), second), first),
    ]
}

/// Reproduce `floor(nextFloat() * count)` for the four unit-weight draws.
/// The only way floating-point rounding can change the rank is by rounding
/// up to `k * 2^24`. For counts 15 and 17 the nearest smaller product is
/// k units below that boundary (2^24 mod count = 1), outside half an ulp.
/// Count 16 is exact. For count 14 the gaps for k=1..8 are 8,2,10,4,12,6,14,8.
/// Above `8 * 2^24` half an ulp is 8, with ties rounding up to the boundary.
#[inline]
fn offer_rank(bits: u32, count: u32) -> u32 {
    let product = bits * count;
    let correction = if count == 14 && product >= (8 << 24) {
        8
    } else {
        0
    };
    (product + correction) >> 24
}

// Three appearance decks (including their final Int(1)), special room
// shuffles, five secret count floats, secret shuffle, overall deck Int(2).
// Trinket is the first private seed. Only non-power-of-two Int draws can
// retry, so they are the only states needed to validate the single jump.
const PREFIX: u64 = 3 * 12 + 8 + 9 + 5 + 11 + 1;

#[inline]
fn trinket_seed(dungeon_seed: i64) -> i64 {
    const JUMP: (u64, u64) = lcg_jump_params(PREFIX);
    let state = JavaRandom::new(scramble_seed(dungeon_seed.wrapping_add(1))).state();
    if retry::possible(state) {
        return replay_seed(dungeon_seed);
    }
    JavaRandom::from_raw_state(state.wrapping_mul(JUMP.0).wrapping_add(JUMP.1)).next_i64()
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
mod tests {
    use super::*;
    use crate::rng::LCG_MASK;

    #[test]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation
    )]
    fn integer_offer_ranks_match_java_at_every_transition() {
        for count in 14..=17 {
            for rank in 1..=count {
                let boundary = (rank << 24) / count;
                for bits in boundary - 1..=(boundary + 1).min((1 << 24) - 1) {
                    let roll = bits as f32 / 16_777_216.0;
                    assert_eq!(offer_rank(bits, count), (roll * count as f32) as u32);
                }
            }
        }
    }

    #[test]
    fn every_shuffle_can_force_a_java_retry_before_the_private_seed() {
        // At the specified draw the Java RNG state is 2^48-1, forcing a
        // retry at each shuffle's first bound (and the last bound of 3).
        for (seed, draw) in [
            (6_022_558_980_965_420_433_i64, 1),
            (-6_227_612_817_427_042_571, 13),
            (3_680_003_057_082_725_729, 25),
            (-240_873_716_263_099_442, 37),
            (-5_264_637_157_560_847_973, 45),
            (-3_879_573_583_733_306_857, 59),
            (-5_257_296_883_048_039_328, 68),
        ] {
            let mut rng = JavaRandom::new(scramble_seed(seed + 1));
            rng.advance(draw);
            assert_eq!(rng.state(), LCG_MASK);
            rng.advance(PREFIX - draw);
            let actual = trinket_seed(seed);
            assert_ne!(actual, rng.next_i64(), "ignored retry at draw {draw}");
            let generator = RunState::new(seed).generator;
            assert_eq!(
                Some(actual),
                generator.category(GeneratorCategory::Trinket).seed
            );
        }
    }

    #[test]
    fn filter_keeps_mixed_transmutations_and_tests_offer_alternatives() {
        use crate::catalog::ItemKind;
        let [first, second, third, fourth, fifth, sixth, ..] =
            super::super::trinket_order(DungeonSeed::MIN);
        let req = |id| Requirement {
            item: Some(id),
            ..Requirement::any(ItemKind::Trinket)
        };
        let filter = |last| {
            OfferFilter::compile(&[vec![req(first)], vec![req(second)], vec![req(third)], last])
        };
        assert!(filter(vec![req(fourth)]).possible(0));
        assert!(!filter(vec![req(fifth)]).possible(0));
        assert!(filter(vec![req(fifth), req(fourth)]).possible(0));
        assert!(!filter(vec![req(fifth), req(sixth)]).possible(0));
        let later = Requirement {
            trinket_transmutations: 1,
            ..req(fifth)
        };
        assert!(filter(vec![later, req(sixth)]).possible(0));
    }
}
