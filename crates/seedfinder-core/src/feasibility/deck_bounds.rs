//! Bounds on Artifact, Wand, and Ring deck draws over a floor range.
//!
//! Uses live overall-deck counts (`GeneratorState`) plus the per-floor room
//! budgets computed by [`super::seed_preview::SeedPreview`] to bound which
//! indices of each seeded identity deck can be reached before a depth cap.

use crate::catalog::ItemId;
use crate::run::{GeneratorCategory, GeneratorState};

use super::seed_preview::SeedPreview;

pub(crate) const ARTIFACT_DECK_SIZE: usize = 11;

/// Exact adversary upper bound on how many times a category can be drawn from
/// `n` calls to the alternating 35-card overall deck (`generator::random`).
#[must_use]
pub(crate) fn max_overall_category_draws(
    mut n: usize,
    mut using_first: bool,
    mut rem_total: usize,
    mut rem_cat: usize,
    cat_in_first: usize,
    cat_in_second: usize,
) -> usize {
    let mut drawn = 0;
    while n > 0 {
        if rem_total == 0 {
            using_first = !using_first;
            rem_total = 35;
            rem_cat = if using_first {
                cat_in_first
            } else {
                cat_in_second
            };
        }
        if rem_cat > 0 {
            drawn += 1;
            n -= 1;
            rem_total -= 1;
            rem_cat -= 1;
        } else {
            if n <= rem_total {
                break;
            }
            n -= rem_total;
            rem_total = 0;
        }
    }
    drawn
}

pub(crate) fn live_overall_counts(
    generator: &GeneratorState,
    category: GeneratorCategory,
) -> (bool, usize, usize) {
    let mut rem_total = 0_usize;
    for &weight in &generator.category_probabilities {
        if weight > 0.0 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                rem_total += weight as usize;
            }
        }
    }
    let cat_weight = generator.category_probabilities[category as usize];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rem_cat = if cat_weight > 0.0 {
        cat_weight as usize
    } else {
        0
    };
    (generator.using_first_deck, rem_total, rem_cat)
}

fn sum_overall_max(preview: &SeedPreview, from_depth: u8, to_depth: u8) -> usize {
    let mut total = 0_usize;
    for depth in from_depth..=to_depth {
        if depth % 5 != 0 {
            total += usize::from(preview.budgets[usize::from(depth)].overall_max);
        }
    }
    total
}

fn covers_regular_floors(preview: &SeedPreview, from_depth: u8, to_depth: u8) -> bool {
    let last_regular = if to_depth % 5 == 0 {
        to_depth.saturating_sub(1)
    } else {
        to_depth
    };
    from_depth > to_depth || last_regular <= preview.preview_depth
}

fn imp_overlaps(preview: &SeedPreview, from_depth: u8, to_depth: u8) -> bool {
    preview
        .imp_depth
        .map_or(from_depth <= 19 && to_depth >= 17, |depth| {
            (from_depth..=to_depth).contains(&depth)
        })
}

/// True if any floor in `from_depth..=to_depth` can draw a Ring or Wand via
/// `random_using_defaults`, bypassing the seeded Ring/Wand decks.
#[must_use]
pub(crate) fn has_ring_wand_bypass(preview: &SeedPreview, from_depth: u8, to_depth: u8) -> bool {
    if !covers_regular_floors(preview, from_depth, to_depth) {
        return true;
    }
    for depth in from_depth..=to_depth {
        if depth % 5 != 0 && preview.budgets[usize::from(depth)].bypasses_ring_wand_deck {
            return true;
        }
    }
    false
}

/// Bounds on Artifact draws. The Imp and shop contribute only to the upper
/// bound. Even a Crystal Vault can choose Wand and Ring instead of Artifact.
#[must_use]
pub(crate) fn artifact_draw_bounds(
    preview: &SeedPreview,
    generator: &GeneratorState,
    from_depth: u8,
    to_depth: u8,
    include_imp: bool,
) -> (usize, usize) {
    if from_depth > to_depth {
        return (0, 0);
    }
    if !covers_regular_floors(preview, from_depth, to_depth) {
        return (0, usize::MAX);
    }
    let mut minimum = 0;
    let mut maximum = 0;
    let mut direct = usize::from(include_imp && imp_overlaps(preview, from_depth, to_depth));
    for depth in from_depth..=to_depth {
        if depth == 20 {
            direct += 1;
        } else if depth % 5 != 0 {
            let budget = &preview.budgets[usize::from(depth)];
            minimum += usize::from(budget.overall_min);
            maximum += usize::from(budget.overall_max);
            direct += usize::from(budget.direct_artifact_max);
        }
    }
    let (first, remaining, artifacts) = live_overall_counts(generator, GeneratorCategory::Artifact);
    let lower = forced_artifacts(minimum, first, remaining, artifacts);
    let upper = max_overall_category_draws(maximum, first, remaining, artifacts, 0, 1);
    (lower, upper + direct)
}

/// Put the single Artifact card last in every deck that has one. Finishing
/// the live deck consumes any remaining card, then every complete second
/// deck forces another draw. The first deck contains no Artifact.
fn forced_artifacts(draws: usize, first: bool, remaining: usize, artifacts: usize) -> usize {
    if draws < remaining {
        return 0;
    }
    let full_decks = (draws - remaining) / 35;
    artifacts
        + if first {
            full_decks.div_ceil(2)
        } else {
            full_decks / 2
        }
}

/// Exact upper bound on Wand deck draws over `from_depth..=to_depth`
/// (valid when `!has_ring_wand_bypass(preview, from_depth, to_depth)`).
#[must_use]
pub(crate) fn max_wand_draws_range(
    preview: &SeedPreview,
    generator: &GeneratorState,
    from_depth: u8,
    to_depth: u8,
    include_wandmaker: bool,
    include_imp: bool,
) -> usize {
    if from_depth > to_depth {
        return 0;
    }
    if !covers_regular_floors(preview, from_depth, to_depth) {
        return usize::MAX;
    }
    let overall_n = sum_overall_max(preview, from_depth, to_depth.min(preview.preview_depth));
    let (using_first, rem_total, rem_wand) =
        live_overall_counts(generator, GeneratorCategory::Wand);
    let mut total = max_overall_category_draws(overall_n, using_first, rem_total, rem_wand, 1, 1);

    for depth in from_depth..=to_depth {
        if depth == 20 {
            total += 1;
        } else if depth % 5 != 0 {
            total += usize::from(preview.budgets[usize::from(depth)].direct_wand_max);
        }
    }
    if include_wandmaker
        && preview
            .wandmaker
            .is_some_and(|(_, wm)| wm <= to_depth && (wm >= from_depth || from_depth <= 9))
    {
        // Repeated copies can be discarded before the second distinct wand.
        let dropped = dropped_usize(generator, GeneratorCategory::Wand);
        let cards = preview.wand_order.iter().skip(dropped);
        total += 2 + usize::from(super::quest_duplicates::max_retries(cards, total));
    }
    if include_imp && imp_overlaps(preview, from_depth, to_depth) {
        total += 1;
    }
    total
}

/// Upper bound on seeded Ring deck draws. Default rolls, including exhausted
/// Artifact drops, bypass that deck. When counting the Imp here, the caller
/// has already ruled out its special two-ring fallback.
#[must_use]
pub(crate) fn max_ring_draws_range(
    preview: &SeedPreview,
    generator: &GeneratorState,
    from_depth: u8,
    to_depth: u8,
    include_imp: bool,
) -> usize {
    if from_depth > to_depth {
        return 0;
    }
    if !covers_regular_floors(preview, from_depth, to_depth) {
        return usize::MAX;
    }
    let overall_n = sum_overall_max(preview, from_depth, to_depth.min(preview.preview_depth));
    let (using_first, rem_total, rem_ring) =
        live_overall_counts(generator, GeneratorCategory::Ring);
    let mut total = max_overall_category_draws(overall_n, using_first, rem_total, rem_ring, 1, 0);

    for depth in from_depth..=to_depth {
        if depth == 20 {
            total += 1;
        } else if depth % 5 != 0 {
            total += usize::from(preview.budgets[usize::from(depth)].direct_ring_max);
        }
    }
    if include_imp && imp_overlaps(preview, from_depth, to_depth) {
        // Option 1 is always a deck ring (Option 0 only falls back if artifact
        // deck exhausted, which the caller already ruled out).
        total += 1;
    }
    total
}

/// Whether `target` appears in `order[start..end_exclusive]` (`true` if truncated).
#[must_use]
pub(crate) fn item_in_deck_window(
    order: &[Option<ItemId>],
    target: ItemId,
    start: usize,
    end_exclusive: usize,
) -> bool {
    end_exclusive > order.len()
        || (start < end_exclusive && order[start..end_exclusive].contains(&Some(target)))
}

/// Copies of `target` in `order[start..end_exclusive]`, or `None` if truncated.
#[must_use]
pub(crate) fn count_in_deck_window(
    order: &[Option<ItemId>],
    target: ItemId,
    start: usize,
    end_exclusive: usize,
) -> Option<usize> {
    if end_exclusive > order.len() {
        return None;
    }
    let slice = order.get(start..end_exclusive).unwrap_or(&[]);
    Some(slice.iter().filter(|&&id| id == Some(target)).count())
}

#[must_use]
pub(crate) fn dropped_usize(generator: &GeneratorState, category: GeneratorCategory) -> usize {
    usize::try_from(generator.category(category).dropped.max(0)).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::forced_artifacts;

    #[test]
    fn forced_artifacts_respect_live_deck_and_next_toggle() {
        assert_eq!(forced_artifacts(6, false, 7, 1), 0);
        assert_eq!(forced_artifacts(7, false, 7, 1), 1);
        assert_eq!(forced_artifacts(7, false, 7, 0), 0);
        assert_eq!(forced_artifacts(34, true, 0, 0), 0);
        assert_eq!(forced_artifacts(35, true, 0, 0), 1);
        assert_eq!(forced_artifacts(39, false, 35, 1), 1);
        assert_eq!(forced_artifacts(39, true, 35, 0), 0);
        assert_eq!(forced_artifacts(77, false, 7, 1), 2);
    }
}
