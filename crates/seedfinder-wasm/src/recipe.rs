//! Validate returned recipes before a distributed scan advances its checkpoint.

use shpd_seedfinder_core::{seed::DungeonSeed, trinkets};
use wasm_bindgen::prelude::*;

/// Check the canonical seed and any selected trinket without generating a world.
#[wasm_bindgen]
#[must_use]
pub fn valid_search_match(code: &str, value: f64, selected_trinket: Option<String>) -> bool {
    let Ok(value) = super::seed_bound(value, false) else {
        return false;
    };
    let Ok(seed) = DungeonSeed::new(value) else {
        return false;
    };
    code == seed.to_code()
        && selected_trinket.is_none_or(|id| trinkets::parse_offered(seed, &id).is_ok())
}

#[cfg(test)]
mod tests {
    use super::valid_search_match;

    #[test]
    fn only_canonical_seeds_and_offered_trinkets_are_valid() {
        let tooth = Some("mimic_tooth".to_owned());
        assert!(valid_search_match("AAA-AAA-AAA", 0., tooth.clone()));
        assert!(valid_search_match("AAA-AAA-AAH", 7., None));
        assert!(!valid_search_match("AAA-AAA-AAH", 7., tooth));
        assert!(!valid_search_match("AAA-AAA-AAH", 7.5, None));
        assert!(!valid_search_match("AAA-AAA-AAH", 8., None));
        assert!(!valid_search_match("aaa-aaa-aah", 7., None));
    }
}
