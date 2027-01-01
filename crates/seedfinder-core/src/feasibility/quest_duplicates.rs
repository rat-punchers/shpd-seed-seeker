//! Both quests draw until their two choices are different. There are three
//! copies of each identity per deck, so a run can span six cards at a reset.

use crate::generator::draw_seeded_index_from_category;
use crate::run::{GeneratorCategory, GeneratorState};

pub(super) const MAX_RETRIES: u8 = 5;

/// Bound the number of duplicates following the first reward, wherever it
/// falls in the allowed window. Finish a run even if it crosses the window.
/// A truncated preview must allow the longest possible run.
pub(super) fn max_retries<T: Eq>(mut cards: impl Iterator<Item = T>, latest: usize) -> u8 {
    let Some(mut previous) = cards.next() else {
        return MAX_RETRIES;
    };
    let mut longest = 0;
    let mut repeats = 0;
    for (start, card) in cards.enumerate() {
        if previous == card {
            repeats += 1;
            longest = longest.max(repeats);
            if longest == MAX_RETRIES {
                return longest;
            }
        } else {
            if start >= latest {
                return longest;
            }
            previous = card;
            repeats = 0;
        }
    }
    MAX_RETRIES
}

/// Only reached for an exhausted artifact deck when the ordinary Imp rolls
/// could not match. Stream the live ring deck without allocating a prefix.
pub(super) fn ring_retries(generator: &GeneratorState, latest: usize) -> u8 {
    if latest == usize::MAX {
        return MAX_RETRIES;
    }
    let mut deck = *generator.category(GeneratorCategory::Ring);
    max_retries(
        std::iter::from_fn(|| draw_seeded_index_from_category(&mut deck, true)),
        latest,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_include_runs_that_start_on_the_last_allowed_card() {
        let cards = [1, 2, 3, 3, 3, 4, 5];
        assert_eq!(max_retries(cards.into_iter(), 1), 0);
        assert_eq!(max_retries(cards.into_iter(), 2), 2);
        assert_eq!(max_retries(cards.into_iter(), 5), 2);
        assert_eq!(max_retries(cards.into_iter(), 6), MAX_RETRIES);
        assert_eq!(max_retries([2, 2, 2, 2, 2, 2, 3].into_iter(), 0), 5);
    }

    #[test]
    fn exhausted_artifact_fallback_allows_more_than_one_ring_retry() {
        use crate::catalog::Effect;
        use crate::feasibility::quest_preview::{preview_imp, simulate_imp_ring_fallback};
        use crate::quests::ImpQuest;
        use crate::rng::RandomStack;

        let mut run = crate::run::RunState::new(1);
        let artifacts = run.generator.category_mut(GeneratorCategory::Artifact);
        artifacts.probabilities.as_mut_slice().fill(0.0);
        artifacts.dropped = 11;
        let rings = run.generator.category_mut(GeneratorCategory::Ring);
        rings.probabilities.as_mut_slice().fill(0.0);
        rings.probabilities.as_mut_slice()[0] = 3.0;
        let before = *rings;
        let retries = ring_retries(&run.generator, 0);
        assert!(retries >= 2);
        assert_eq!(*run.generator.category(GeneratorCategory::Ring), before);

        let mut rng = RandomStack::with_base_seed(17);
        let mut quest = ImpQuest::default();
        assert!(quest.begin_room_schedule(&mut rng, 19));
        let preview = preview_imp(&rng, run.dungeon_seed, 19, Some(None));
        let predicted = simulate_imp_ring_fallback(preview, 0, retries);
        quest
            .finish_room_schedule(&mut rng, &mut run.generator)
            .unwrap();
        let dropped = run.generator.category(GeneratorCategory::Ring).dropped;
        assert_eq!(dropped, 2 + i32::from(retries));
        let reward = |index: usize| quest.reward_options[index].searchable().unwrap().1;
        assert_eq!(reward(1).upgrade, predicted.ring_upgrade);
        assert_eq!(reward(3).upgrade, predicted.t4_upgrade);
        assert_eq!(reward(3).effect, Some(Effect::Weapon(predicted.t4_effect)));
        assert_eq!(reward(4).upgrade, predicted.armor_upgrade);
        assert_eq!(reward(5).upgrade, predicted.wand_upgrade);
    }
}
