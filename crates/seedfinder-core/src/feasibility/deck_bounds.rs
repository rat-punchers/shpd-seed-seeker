//! Exact upper bounds on Artifact, Wand, and Ring deck draws over a floor range.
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

fn live_overall_counts(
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
    match preview.imp {
        Some(imp) => (from_depth..=to_depth).contains(&imp.depth),
        None => from_depth <= 19 && to_depth >= 17,
    }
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

/// Exact upper bound on Artifact deck draws over `from_depth..=to_depth`
/// (including depth 20's Imp shop when `20` lies in the range).
#[must_use]
pub(crate) fn max_artifact_draws_range(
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
    let (using_first, rem_total, rem_art) =
        live_overall_counts(generator, GeneratorCategory::Artifact);
    let mut total = max_overall_category_draws(overall_n, using_first, rem_total, rem_art, 0, 1);

    for depth in from_depth..=to_depth {
        if depth == 20 {
            total += 1;
        } else if depth % 5 != 0 {
            total += usize::from(preview.budgets[usize::from(depth)].direct_artifact_max);
        }
    }
    if include_imp && imp_overlaps(preview, from_depth, to_depth) {
        total += 1;
    }
    total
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
            .is_some_and(|(_, wm_depth)| (from_depth..=to_depth).contains(&wm_depth))
    {
        // Wandmaker draws 2 distinct wands (at most 3 only if the 13-card deck
        // can reset between wand1 and wand2).
        let dropped = dropped_usize(generator, GeneratorCategory::Wand);
        total += if dropped.saturating_add(total) < 12 {
            2
        } else {
            3
        };
    }
    if include_imp && imp_overlaps(preview, from_depth, to_depth) {
        total += 1;
    }
    total
}

/// Exact upper bound on Ring deck draws over `from_depth..=to_depth`
/// (valid when `!has_ring_wand_bypass` and Artifact deck cannot exhaust).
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

/// Whether `target` appears in the seeded sequence `order[start..end]`.
/// Returns `true` conservatively if `end` exceeds the precomputed prefix.
#[must_use]
pub(crate) fn item_in_deck_window(
    order: &[Option<ItemId>],
    target: ItemId,
    start: usize,
    end_exclusive: usize,
) -> bool {
    if end_exclusive > order.len() {
        return true;
    }
    if start >= end_exclusive {
        return false;
    }
    order[start..end_exclusive].contains(&Some(target))
}

#[must_use]
pub(crate) fn dropped_usize(generator: &GeneratorState, category: GeneratorCategory) -> usize {
    usize::try_from(generator.category(category).dropped.max(0)).unwrap_or(usize::MAX)
}
