use super::finalize_sub_chunk;
use crate::{
    ranges::{Outcome, Ranges},
    scan::Report,
};
use shpd_seedfinder_core::{
    auto_trinkets::SeedRecipe, results_export::MAX_RESULTS, seed::DungeonSeed,
};
use std::time::Instant;

#[test]
fn finalize_sub_chunk_caps_overshoot_and_pulls_confirmed_to_without_invalid_progress() {
    let cursor = 100;
    let sub_len = u64::try_from(MAX_RESULTS + 64).unwrap();
    let confirmed_to = cursor + sub_len;
    // Include out-of-range seeds, duplicates, unsorted order, and > MAX_RESULTS valid matches.
    let mut recipes: Vec<SeedRecipe> = (cursor..cursor + u64::try_from(MAX_RESULTS + 12).unwrap())
        .rev()
        .map(|value| SeedRecipe {
            seed: DungeonSeed::new(value).unwrap(),
            trinket: None,
        })
        .collect();
    recipes.push(SeedRecipe {
        seed: DungeonSeed::new(cursor + 5).unwrap(),
        trinket: None,
    });
    recipes.push(SeedRecipe {
        seed: DungeonSeed::new(cursor - 1).unwrap(),
        trinket: None,
    });
    recipes.push(SeedRecipe {
        seed: DungeonSeed::new(confirmed_to).unwrap(),
        trinket: None,
    });

    let chunk = finalize_sub_chunk(cursor, confirmed_to, recipes, MAX_RESULTS);
    let expected_last = cursor + u64::try_from(MAX_RESULTS - 1).unwrap();
    assert_eq!(chunk.matches.len(), MAX_RESULTS);
    assert_eq!(chunk.matches.first().unwrap().value, cursor);
    assert_eq!(chunk.matches.last().unwrap().value, expected_last);
    assert_eq!(chunk.confirmed_to, expected_last + 1);

    // Ranges::commit must accept the capped report cleanly (never Outcome::Invalid)
    // and leave the remaining seeds starting at `expected_last + 1` unconfirmed.
    let now = Instant::now();
    let mut ranges = Ranges::new(cursor, sub_len);
    let lease = ranges.take("local", 0, sub_len, now).unwrap();
    let report = serde_json::to_value(Report::Progress {
        job: lease.job,
        from: cursor,
        to: chunk.confirmed_to,
        matches: chunk.matches,
    })
    .unwrap();

    match ranges.commit("local", &report, now, MAX_RESULTS, |_| true) {
        Outcome::Progress {
            lease: updated,
            tested,
            matches,
        } => {
            assert_eq!(matches.len(), MAX_RESULTS);
            assert_eq!(tested, u64::try_from(MAX_RESULTS).unwrap());
            assert_eq!(updated.cursor, expected_last + 1);
            assert_eq!(ranges.prefix(), u64::try_from(MAX_RESULTS).unwrap());
        }
        other => panic!("expected Outcome::Progress, got {other:?}"),
    }
}
