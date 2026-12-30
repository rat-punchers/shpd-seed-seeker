// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashSet;

use shpd_seedfinder_core::auto_trinkets::{SeedRecipe, TrinketSearchMatch};
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::search::SearchError;
use shpd_seedfinder_session::filter_matching_recipes;

pub(super) fn verify(
    query: &SearchQuery,
    groups: Vec<(SearchQuery, Vec<SeedRecipe>)>,
    mut confirmed: Vec<SeedRecipe>,
) -> Result<Vec<TrinketSearchMatch>, SearchError> {
    let mut matches = Vec::new();
    for (source, recipes) in groups {
        matches.extend(filter_matching_recipes(query, &source, &recipes)?);
    }

    // A scan can rediscover a rejected seed with a different automatic
    // choice. Its cursor has passed that seed, so replay the confirmed
    // recipe under this query, leaving original survivors and sources alone.
    if !confirmed.is_empty() {
        let mut seen: HashSet<_> = matches.iter().map(|m| m.recipe.seed).collect();
        confirmed.retain(|recipe| seen.insert(recipe.seed));
        if !confirmed.is_empty() {
            matches.extend(filter_matching_recipes(query, query, &confirmed)?);
        }
    }
    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shpd_seedfinder_core::{
        auto_trinkets, catalog::ItemId, feasibility::QueryPlan, json_query,
        main_world::CanonicalMainWorldGenerator, seed::DungeonSeed,
    };

    fn fixture() -> (SearchQuery, SearchQuery, DungeonSeed) {
        let ring =
            json_query::decode(r#"{"max_depth":19,"requirements":[{"kind":"ring"}]}"#).unwrap();
        let grim = json_query::decode(r#"{"max_depth":19,"auto_apply_trinket":true,"requirements":[{"kind":"weapon","effect":"Grim"}]}"#).unwrap();
        let seed = DungeonSeed::from_code("SRU-YSU-QHS").unwrap();
        (ring, grim, seed)
    }

    #[test]
    fn resumed_grim_keeps_a_rediscovered_ring_seed_and_its_original_source() {
        let (ring, grim, seed) = fixture();
        let scan = |query: &SearchQuery| {
            auto_trinkets::search_batch(
                &CanonicalMainWorldGenerator,
                query,
                &QueryPlan::analyze(query),
                &[seed],
            )
            .pop()
            .unwrap()
            .unwrap()
            .recipe
        };
        let original = scan(&ring);
        let confirmed = scan(&grim);
        assert_eq!(original.trinket, None);
        assert_eq!(confirmed.trinket, Some(ItemId::ParchmentScrap));

        let saved = || vec![(ring.clone(), vec![original])];
        assert!(verify(&grim, saved(), vec![]).unwrap().is_empty());
        let resumed = verify(&grim, saved(), vec![confirmed]).unwrap();
        assert_eq!(resumed.len(), 1);
        assert_eq!(resumed[0].recipe, confirmed);

        // A verified survivor retains its original choice and appears once.
        let survived = verify(&ring, saved(), vec![confirmed]).unwrap();
        assert_eq!(survived.len(), 1);
        assert_eq!(survived[0].recipe, original);
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn cancelling_verification_preserves_the_confirmed_recipe_for_the_next_resume() {
        use crate::results_pane::{BaseRun, ResultsPane};
        use std::time::{Duration, Instant};

        adw::init().unwrap();
        let (ring, grim, seed) = fixture();
        let code = seed.to_code();
        let original = SeedRecipe {
            seed,
            trinket: None,
        };
        let confirmed = SeedRecipe {
            seed,
            trinket: Some(ItemId::ParchmentScrap),
        };
        let pane = ResultsPane::new(&adw::ToastOverlay::new());
        pane.load_imported(std::slice::from_ref(&code), &ring, &[original]);

        // Model the result and cursor after a helper confirmed the last seed.
        pane.recipes.borrow_mut().insert(code.clone(), confirmed);
        pane.base.replace(Some(BaseRun {
            query: grim.clone(),
            resume_from: seed.value() + 1,
            remaining: 0,
        }));
        pane.start_search(grim.clone());
        pane.cancel();
        assert!(!pane.is_running());
        assert_eq!(pane.seed_recipes(), [confirmed]);
        assert_eq!(pane.displayed_query().as_ref(), Some(&ring));

        pane.start_search(grim.clone());
        let deadline = Instant::now() + Duration::from_secs(5);
        while pane.is_running() {
            assert!(Instant::now() < deadline);
            gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(pane.seed_recipes(), [confirmed]);
        assert_eq!(pane.displayed_query().as_ref(), Some(&grim));
        assert_eq!(
            pane.base.borrow().as_ref().unwrap().resume_from,
            seed.value() + 1
        );
        let pool = pane.target.borrow();
        let pool = pool.as_ref().unwrap();
        assert_eq!(pool.recipes[&code], original);
        assert_eq!(pool.sources[&code], ring);
    }
}
