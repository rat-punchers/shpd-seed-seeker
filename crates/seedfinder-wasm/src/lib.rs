//! Thin JSON and cooperative-search adapter for browser WebAssembly.

use serde::Serialize;
use serde_json::Value;
use shpd_seedfinder_core::auto_trinkets::{self, SeedRecipe};
use shpd_seedfinder_core::catalog::item;
use shpd_seedfinder_core::deep_link;
use shpd_seedfinder_core::engine_info::document as engine_info_document;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::main_world::{CanonicalMainWorldGenerator, ConfiguredMainWorldGenerator};
use shpd_seedfinder_core::probability::estimate_match_probability;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::results_export;
pub use shpd_seedfinder_core::results_export::MAX_RESULTS;
use shpd_seedfinder_core::seed::{self, DungeonSeed, TOTAL_SEEDS};
use wasm_bindgen::prelude::*;

mod recipe;
#[cfg(test)]
mod report_tests;
pub use recipe::valid_search_match;
#[cfg(test)]
mod screened_tests;
mod seed_report;
pub use seed_report::seed_report;

const SEARCH_BATCH_SIZE: u64 = 256;
pub(crate) const MAX_QUERY_JSON_BYTES: usize = 64 * 1024;
const MAX_REQUIREMENTS: usize = 64;
const MAX_FILTER_SEEDS: usize = 65_536;
const MAX_TRINKETS_JSON_BYTES: usize = 64 * 1024;

fn decode_bounded_query(query_json: &str) -> Result<SearchQuery, String> {
    if query_json.len() > MAX_QUERY_JSON_BYTES {
        return Err("query exceeds maximum supported size".to_owned());
    }
    let query = json_query::decode_unvalidated(query_json)?;
    if query.requirements.len() > MAX_REQUIREMENTS {
        return Err(format!(
            "query has too many requirements (limit {MAX_REQUIREMENTS})"
        ));
    }
    query
        .validate()
        .map_err(|error| format!("invalid query: {error}"))?;
    Ok(query)
}

#[derive(Serialize)]
struct SeedOutput {
    #[allow(clippy::option_option)] // Absent uses the query; null explicitly means No Trinket.
    #[serde(rename = "selectedTrinket", skip_serializing_if = "Option::is_none")]
    selected_trinket: Option<Option<&'static str>>,
    code: String,
    value: u64,
}

impl From<DungeonSeed> for SeedOutput {
    fn from(seed: DungeonSeed) -> Self {
        Self {
            selected_trinket: None,
            code: seed.to_code(),
            value: seed.value(),
        }
    }
}

impl From<SeedRecipe> for SeedOutput {
    fn from(recipe: SeedRecipe) -> Self {
        Self {
            selected_trinket: Some(recipe.trinket.map(|id| item(id).stable_id)),
            ..recipe.seed.into()
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum AnalysisOutput {
    Invalid {
        valid: bool,
        error: String,
    },
    Valid {
        valid: bool,
        probability: Option<f64>,
        impossible: bool,
        notes: Vec<String>,
    },
}

#[derive(Serialize)]
struct AdvanceOutput {
    state: &'static str,
    tested: u64,
    matches: Vec<SeedOutput>,
}

/// Returns the pinned engine version, the browser-session limits, and the
/// engine constants every frontend must agree on — the query bounds, the
/// empty boss floors, the quest windows, the challenge list and the search
/// start stride — as JSON. The document is `engine_info::document`, shared
/// with the C and Android bridges.
#[wasm_bindgen]
#[must_use]
pub fn engine_info() -> String {
    engine_info_document().to_string()
}

/// Detects and groups partial seed codes or daily dates as you type. The
/// masker is `seed::format_input`, shared with every other frontend.
#[wasm_bindgen]
#[must_use]
pub fn format_seed_code(input: &str) -> String {
    seed::format_input(input)
}

/// Parses a seed code or UTC daily date with the shared core and returns JSON.
///
/// # Errors
///
/// Returns a JavaScript error when the input is not a valid code or daily date.
#[wasm_bindgen]
pub fn parse_seed_code(input: &str) -> Result<String, JsError> {
    parse_seed_code_impl(input).map_err(|error| JsError::new(&error))
}

/// Encodes a canonical query document as a full shareable web link.
///
/// # Errors
///
/// Returns a JavaScript error for malformed documents and invalid queries.
#[wasm_bindgen]
pub fn encode_share_link(query_json: &str) -> Result<String, JsError> {
    encode_share_link_impl(query_json).map_err(|error| JsError::new(&error))
}

/// Decodes share-link text — a full link, custom-scheme link, or bare code —
/// into the canonical query JSON document.
///
/// # Errors
///
/// Returns a JavaScript error when the text carries no valid share code.
#[wasm_bindgen]
pub fn decode_share_text(text: &str) -> Result<String, JsError> {
    decode_share_text_impl(text).map_err(|error| JsError::new(&error))
}

/// Encodes a results file from `{"query": <canonical query document>,
/// "seeds": ["AAA-AAA-AAA", ...], "app_version": "..."}`, returning the file's
/// JSON text. The codec is `crates/seedfinder-core/src/results_export.rs`,
/// specified in `docs/results-export-format.md`.
///
/// # Errors
///
/// Returns a JavaScript error for a malformed request, an invalid query, or a
/// seed code that is not in the canonical `XXX-XXX-XXX` form.
#[wasm_bindgen]
pub fn encode_results_file(request_json: &str) -> Result<String, JsError> {
    results_export::encode_document(request_json).map_err(|error| JsError::new(&error))
}

/// Rewrites a canonical JSON query document as the pretty-printed document a
/// "Copy search" action puts on the clipboard; [`decode_results_file`] reads
/// it back with `"bare_query": true`.
///
/// # Errors
///
/// Returns a JavaScript error for an invalid query.
#[wasm_bindgen]
pub fn encode_query_document(query_json: &str) -> Result<String, JsError> {
    results_export::encode_query_document(query_json).map_err(|error| JsError::new(&error))
}

/// Decodes results-file text into `{"query": <canonical query document>,
/// "seeds": [...], "dropped": <number>, "bare_query": <bool>, "app_version":
/// ..., "shpd_version": ...}`. The seeds are already deduplicated and capped
/// at the shared result limit, so every platform restores the identical list,
/// `dropped` counts the exported entries that step removed, and `bare_query`
/// marks a pasted query document, which carries no seeds.
///
/// # Errors
///
/// Returns a JavaScript error for input above the 2 MiB import cap, for files
/// that are not results files, and for an invalid query or seed code.
#[wasm_bindgen]
pub fn decode_results_file(contents: &str) -> Result<String, JsError> {
    results_export::decode_document(contents).map_err(|error| JsError::new(&error))
}

/// Decodes and analyzes a query without throwing or panicking on bad input.
#[wasm_bindgen]
#[must_use]
pub fn analyze_query(query_json: &str) -> String {
    let query = match decode_bounded_query(query_json) {
        Ok(query) => query,
        Err(error) => {
            return to_json(&AnalysisOutput::Invalid {
                valid: false,
                error,
            });
        }
    };
    let plan = QueryPlan::analyze(&query);
    let impossible = plan.is_unsatisfiable();
    let probability = (!impossible)
        .then(|| estimate_match_probability(&query))
        .filter(|value| value.is_finite());
    let notes = plan
        .unsatisfiable_reason()
        .map(str::to_owned)
        .into_iter()
        .collect();
    to_json(&AnalysisOutput::Valid {
        valid: true,
        probability,
        impossible,
        notes,
    })
}

/// Returns the shared, versioned map JSON document for one regular floor.
///
/// # Errors
/// Rejects malformed requests, unsupported floors and invalid trinket offers.
#[wasm_bindgen]
pub fn level_map(request_json: &str) -> Result<String, JsError> {
    level_map_impl(request_json).map_err(|error| JsError::new(&error))
}

fn level_map_impl(request_json: &str) -> Result<String, String> {
    if request_json.len() > MAX_QUERY_JSON_BYTES {
        return Err("request exceeds maximum supported size".to_owned());
    }
    shpd_seedfinder_core::level_map::json::decode_request(request_json)?
        .generate_document()
        .map_err(|error| error.to_string())
}

/// Returns a map texture as PNG bytes (a `Uint8Array` in JavaScript).
///
/// # Errors
/// Rejects IDs outside the embedded map asset manifest.
#[wasm_bindgen]
pub fn level_map_asset(asset_id: &str) -> Result<Vec<u8>, JsError> {
    shpd_seedfinder_core::level_map::assets::get(asset_id)
        .map(|asset| asset.png.to_vec())
        .ok_or_else(|| JsError::new("unknown level map asset"))
}

/// Re-verifies specific seeds against a full query using the same
/// authoritative matcher as the search path, returning the matching seeds as
/// a JSON array of `{code, value, selectedTrinket}` in input order. Optional
/// `trinkets_json` carries an array of saved IDs or nulls, parallel to the seeds.
/// Automatic queries replay those choices; explicit requirements resolve their
/// own selection rules. With `base_query_json`, changed automatic queries
/// reapply the original automatic choice before testing, including choices
/// previously removed as unnecessary.
/// This backs the filter-and-resume flow.
///
/// # Errors
///
/// Returns a JavaScript error for an invalid query or seed value.
#[wasm_bindgen]
#[allow(clippy::needless_pass_by_value)] // wasm-bindgen requires an owned Vec.
pub fn filter_seeds(
    query_json: &str,
    seed_values: Vec<f64>,
    trinkets_json: Option<String>,
    base_query_json: Option<String>,
) -> Result<String, JsError> {
    filter_recipes_impl(
        query_json,
        &seed_values,
        trinkets_json.as_deref(),
        base_query_json.as_deref(),
    )
    .map_err(|error| JsError::new(&error))
}

/// Cooperative, single-threaded browser search state.
#[wasm_bindgen]
pub struct SearchSession {
    query: SearchQuery,
    plan: QueryPlan,
    generator: ConfiguredMainWorldGenerator,
    cursor: u64,
    end_seed_exclusive: u64,
    tested: u64,
    accepted: usize,
    completed: bool,
}

#[wasm_bindgen]
impl SearchSession {
    /// Creates a validated cooperative search over a half-open numeric range.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error for an invalid query, fractional or
    /// non-finite bounds, or a range outside the core seed space.
    #[wasm_bindgen(constructor)]
    pub fn new(
        query_json: &str,
        start_seed: f64,
        end_seed_exclusive: f64,
    ) -> Result<SearchSession, JsError> {
        Self::new_impl(query_json, start_seed, end_seed_exclusive)
            .map_err(|error| JsError::new(&error))
    }

    /// Tests at most `max_seeds` more seeds and returns only newly found matches.
    #[must_use]
    pub fn advance(&mut self, max_seeds: u32) -> String {
        let mut matches = Vec::new();
        let mut remaining =
            u64::from(max_seeds).min(self.end_seed_exclusive.saturating_sub(self.cursor));

        while remaining > 0 && !self.completed {
            let batch_len = remaining.min(SEARCH_BATCH_SIZE);
            let batch_end = self.cursor + batch_len;
            let seeds = (self.cursor..batch_end)
                .filter_map(|value| DungeonSeed::new(value).ok())
                .collect::<Vec<_>>();
            let results =
                auto_trinkets::search_batch(&self.generator, &self.query, &self.plan, &seeds);
            for result in results {
                self.cursor += 1;
                self.tested += 1;
                if let Some(result) = result {
                    matches.push(result.recipe.into());
                    self.accepted += 1;
                    if self.accepted == MAX_RESULTS {
                        self.completed = true;
                        break;
                    }
                }
            }
            remaining = remaining.saturating_sub(batch_len);
            if self.cursor == self.end_seed_exclusive {
                self.completed = true;
            }
        }

        self.advance_output(matches)
    }

    /// Evaluates only GPU-screened `offsets` (ascending, relative to the
    /// current cursor, strictly below `count`), then advances the cursor by
    /// `count` (or stops early at the exact seed where `MAX_RESULTS` caps out).
    #[must_use]
    pub fn advance_screened(&mut self, offsets: &[u32], count: u32) -> String {
        let mut matches = Vec::new();
        if !self.completed {
            let base = self.cursor;
            let window = u64::from(count).min(self.end_seed_exclusive.saturating_sub(base));
            let batch_cap = usize::try_from(SEARCH_BATCH_SIZE).unwrap_or(256);
            let mut stopped_at: Option<u64> = None;
            let mut seeds = Vec::with_capacity(batch_cap.min(offsets.len()));
            let mut batch_offsets = Vec::with_capacity(batch_cap.min(offsets.len()));
            let mut idx = 0_usize;
            let mut prev: Option<u64> = None;

            while idx < offsets.len() && stopped_at.is_none() {
                seeds.clear();
                batch_offsets.clear();
                while idx < offsets.len() && seeds.len() < batch_cap {
                    let off = u64::from(offsets[idx]);
                    idx += 1;
                    if off >= window || prev == Some(off) {
                        continue;
                    }
                    prev = Some(off);
                    if let Ok(seed) = DungeonSeed::new(base + off) {
                        seeds.push(seed);
                        batch_offsets.push(off);
                    }
                }
                if seeds.is_empty() {
                    break;
                }
                let results =
                    auto_trinkets::search_batch(&self.generator, &self.query, &self.plan, &seeds);
                for (off, result) in batch_offsets.iter().copied().zip(results) {
                    if let Some(result) = result {
                        matches.push(result.recipe.into());
                        self.accepted += 1;
                        if self.accepted == MAX_RESULTS {
                            self.completed = true;
                            stopped_at = Some(off + 1);
                            break;
                        }
                    }
                }
            }

            let advanced = stopped_at.unwrap_or(window);
            self.cursor = base + advanced;
            self.tested += advanced;
            if self.cursor == self.end_seed_exclusive {
                self.completed = true;
            }
        }

        self.advance_output(matches)
    }
}

impl SearchSession {
    fn advance_output(&self, matches: Vec<SeedOutput>) -> String {
        to_json(&AdvanceOutput {
            state: if self.completed {
                "completed"
            } else {
                "running"
            },
            tested: self.tested,
            matches,
        })
    }

    pub(crate) fn new_impl(
        query_json: &str,
        start_seed: f64,
        end_seed_exclusive: f64,
    ) -> Result<Self, String> {
        let query = decode_bounded_query(query_json)?;
        let start_seed = seed_bound(start_seed, false)?;
        let end_seed_exclusive = seed_bound(end_seed_exclusive, true)?;
        if start_seed >= end_seed_exclusive {
            return Err("start_seed must be less than end_seed_exclusive".to_owned());
        }
        let plan = QueryPlan::analyze(&query);
        let completed = plan.is_unsatisfiable();
        Ok(Self {
            generator: CanonicalMainWorldGenerator::with_challenges(query.challenges),
            query,
            plan,
            cursor: if completed {
                end_seed_exclusive
            } else {
                start_seed
            },
            end_seed_exclusive,
            tested: 0,
            accepted: 0,
            completed,
        })
    }
}

#[cfg(test)]
fn filter_seeds_impl(query_json: &str, seed_values: &[f64]) -> Result<String, String> {
    filter_recipes_impl(query_json, seed_values, None, None)
}

fn filter_recipes_impl(
    query_json: &str,
    seed_values: &[f64],
    trinkets_json: Option<&str>,
    base_query_json: Option<&str>,
) -> Result<String, String> {
    if seed_values.len() > MAX_FILTER_SEEDS {
        return Err(format!(
            "too many seeds to filter (limit {MAX_FILTER_SEEDS})"
        ));
    }
    if trinkets_json.is_some_and(|json| json.len() > MAX_TRINKETS_JSON_BYTES) {
        return Err("trinkets list exceeds maximum supported size".to_owned());
    }
    let query = decode_bounded_query(query_json)?;
    let base = base_query_json.map(decode_bounded_query).transpose()?;
    let seeds = seed_values
        .iter()
        .map(|&value| {
            seed_bound(value, false)
                .and_then(|value| DungeonSeed::new(value).map_err(|error| error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let plan = QueryPlan::analyze(&query);
    if plan.is_unsatisfiable() {
        return Ok(to_json::<Vec<SeedOutput>>(&Vec::new()));
    }
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let results = if let Some(choices) = trinkets_json {
        let values: Vec<Value> = serde_json::from_str(choices).map_err(|e| e.to_string())?;
        if values.len() != seeds.len() {
            return Err("trinkets must contain one choice per seed".to_owned());
        }
        let recipes = seeds
            .iter()
            .zip(&values)
            .map(|(&seed, value)| {
                results_export::decode_trinket(seed, value)
                    .map(|trinket| SeedRecipe { seed, trinket })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(base) = base {
            auto_trinkets::refine_batch(&generator, &query, &plan, &base, &recipes)
        } else if auto_trinkets::enabled(&query) {
            auto_trinkets::filter_batch(&generator, &query, &plan, &recipes)
        } else {
            // Legacy callers without a source query cannot restore stripped
            // choices. Explicit selections still override their saved recipe.
            auto_trinkets::search_batch(&generator, &query, &plan, &seeds)
        }
    } else {
        auto_trinkets::search_batch(&generator, &query, &plan, &seeds)
    };
    let matches: Vec<_> = results
        .into_iter()
        .flatten()
        .map(|result| SeedOutput::from(result.recipe))
        .collect();
    Ok(to_json(&matches))
}

fn encode_share_link_impl(query_json: &str) -> Result<String, String> {
    let query = decode_bounded_query(query_json)?;
    deep_link::encode_link(&query)
}

fn decode_share_text_impl(text: &str) -> Result<String, String> {
    let query = deep_link::decode_text(text)?;
    Ok(json_query::encode(&query).to_string())
}

fn parse_seed_code_impl(input: &str) -> Result<String, String> {
    seed::parse_document(input).map_err(|error| error.to_string())
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn seed_bound(value: f64, allow_total: bool) -> Result<u64, String> {
    // Every permitted value is below 2^53 and therefore exactly representable.
    let upper = if allow_total {
        TOTAL_SEEDS as f64
    } else {
        (TOTAL_SEEDS - 1) as f64
    };
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > upper {
        return Err(if allow_total {
            format!("seed bound must be an integer in 0..={TOTAL_SEEDS}")
        } else {
            format!("seed bound must be an integer in 0..{}", TOTAL_SEEDS - 1)
        });
    }
    Ok(value as u64)
}

fn to_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| r#"{"error":"JSON serialization failed"}"#.to_owned())
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use serde::Deserialize;
    use serde_json::{Value, json};
    use shpd_seedfinder_core::catalog::item_by_stable_id;
    use shpd_seedfinder_core::json_query;
    use shpd_seedfinder_core::main_world::CanonicalMainWorldGenerator;
    use shpd_seedfinder_core::search::{SearchOptions, SearchProgress, search_parallel};
    use shpd_seedfinder_core::seed::DungeonSeed;

    use super::{
        MAX_RESULTS, SearchSession, analyze_query, decode_share_text_impl, encode_share_link_impl,
        engine_info, engine_info_document, filter_seeds_impl, format_seed_code,
        parse_seed_code_impl,
    };

    #[test]
    #[allow(clippy::cast_precision_loss)] // Dungeon seeds are below 2^53.
    fn filtering_reapplies_the_original_trinket() {
        let base = r#"{"auto_apply_trinket":true,"max_depth":19,"requirements":[{"item":"runic_blade","upgrade":1,"effect":"Grim"}]}"#;
        let query = r#"{"auto_apply_trinket":true,"max_depth":19,"requirements":[{"item":"runic_blade","upgrade":1,"effect":"Grim"},{"item":"whip","effect":"Venomous"}]}"#;
        let seed = DungeonSeed::from_code("EYY-RUL-LQG").unwrap();
        let result: Value = serde_json::from_str(
            &super::filter_recipes_impl(query, &[seed.value() as f64], Some("[null]"), Some(base))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(result[0]["code"], seed.to_code());
        assert_eq!(result[0]["selectedTrinket"], "parchment_scrap");
    }

    #[test]
    #[allow(clippy::cast_precision_loss)] // Dungeon seeds are below 2^53.
    fn refinement_obeys_current_trinket_requirements() {
        // The same reported worlds exercise both Web entry paths: recipes
        // with their source query and legacy recipes without one.
        let fixture: Value = serde_json::from_str(include_str!(
            "../../seedfinder-core/tests/fixtures/refinement-trinket-override.json"
        ))
        .unwrap();
        let recipes = fixture["recipes"].as_array().unwrap();
        let seeds: Vec<_> = recipes
            .iter()
            .map(|r| {
                DungeonSeed::from_code(r["seed"].as_str().unwrap())
                    .unwrap()
                    .value() as f64
            })
            .collect();
        let choices =
            Value::Array(recipes.iter().map(|r| r["trinket"].clone()).collect()).to_string();
        let no_choices = Value::Array(vec![Value::Null; seeds.len()]).to_string();
        let base = fixture["base_query"].to_string();
        let mut query = fixture["base_query"].clone();
        query["requirements"].as_array_mut().unwrap().extend(
            fixture["added_requirements"]
                .as_array()
                .unwrap()
                .iter()
                .cloned(),
        );
        for source in [Some(base.as_str()), None] {
            for selected in [true, false] {
                query["requirements"]
                    .as_array_mut()
                    .unwrap()
                    .last_mut()
                    .unwrap()["select_trinket"] = selected.into();
                let result =
                    super::filter_recipes_impl(&query.to_string(), &seeds, Some(&choices), source)
                        .unwrap();
                assert_eq!(result, "[]", "selected={selected}, source={source:?}");
            }
            let explicit = r#"{"auto_apply_trinket":true,"max_depth":24,"requirements":[{"item":"wondrous_resin","select_trinket":true}]}"#;
            for saved in [choices.as_str(), no_choices.as_str()] {
                let result: Value = serde_json::from_str(
                    &super::filter_recipes_impl(explicit, &seeds, Some(saved), source).unwrap(),
                )
                .unwrap();
                let matches = result.as_array().unwrap();
                assert_eq!(matches.len(), seeds.len());
                assert!(
                    matches
                        .iter()
                        .all(|r| r["selectedTrinket"] == "wondrous_resin")
                );
            }
            let mut disabled = query.clone();
            disabled["requirements"].as_array_mut().unwrap().pop();
            disabled["auto_apply_trinket"] = false.into();
            assert_eq!(
                super::filter_recipes_impl(&disabled.to_string(), &seeds, Some(&choices), source)
                    .unwrap(),
                "[]"
            );
        }
    }

    #[test]
    fn map_bridge_uses_shared_document_and_report_selection() {
        let request = r#"{"seed":"AAA-AAA-AAA","depth":4,"query":{"requirements":[{"item":"mimic_tooth","select_trinket":true}]}}"#;
        let map: Value = serde_json::from_str(&super::level_map_impl(request).unwrap()).unwrap();
        let mut report_request: Value = serde_json::from_str(request).unwrap();
        report_request.as_object_mut().unwrap().remove("depth");
        let report: Value = serde_json::from_str(
            &shpd_seedfinder_core::report::document(&report_request.to_string()).unwrap(),
        )
        .unwrap();
        assert_eq!(map["selectedTrinket"], "mimic_tooth");
        assert_eq!(map["selectedTrinket"], report["trinkets"]["selected"]);
        let shared = shpd_seedfinder_core::level_map::json::decode_request(request)
            .unwrap()
            .generate_document()
            .unwrap();
        assert_eq!(super::level_map_impl(request).unwrap(), shared);
        for depth in [13, 19] {
            let request = json!({"seed":"AAA-AAA-AAA","depth":depth,"branch":1}).to_string();
            let map: Value =
                serde_json::from_str(&super::level_map_impl(&request).unwrap()).unwrap();
            assert_eq!(map["branch"], 1);
            assert_eq!(map["depth"], depth);
        }
        assert!(super::level_map_impl(r#"{"seed":"AAA-AAA-AAA","depth":20}"#).is_err());
        assert_eq!(
            super::level_map_asset("water0.png").unwrap(),
            shpd_seedfinder_core::level_map::assets::get("water0.png")
                .unwrap()
                .png
        );
    }

    #[test]
    fn selected_search_filters_using_postbrew_loot() {
        // These seeds gain a +1 Hand Axe in a golden mimic by floor 6 with
        // Mimic Tooth. Searching the unselected profile loses the first pin.
        let chosen = r#"{"requirements":[{"item":"mimic_tooth","select_trinket":true},{"item":"hand_axe","upgrade":{"exact":1},"source":"golden_mimic","max_depth":6}],"max_depth":24}"#;
        let first = 686.0;
        let second = 2951.0;
        let candidates = [first, second, 0.0, 5.0];
        let kept: Value =
            serde_json::from_str(&filter_seeds_impl(chosen, &candidates).unwrap()).unwrap();
        assert_eq!(
            kept.as_array()
                .unwrap()
                .iter()
                .map(|s| s["value"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![686, 2951]
        );
        let unselected = chosen.replace(",\"select_trinket\":true", "");
        let other: Value =
            serde_json::from_str(&filter_seeds_impl(&unselected, &[first]).unwrap()).unwrap();
        assert!(other.as_array().unwrap().is_empty());
        let mut session = SearchSession::new_impl(chosen, first, first + 1.0).unwrap();
        let batch: Value = serde_json::from_str(&session.advance(1)).unwrap();
        assert_eq!(
            batch["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["value"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![686]
        );
        let mut session = SearchSession::new_impl(chosen, second, second + 1.0).unwrap();
        let batch: Value = serde_json::from_str(&session.advance(1)).unwrap();
        assert_eq!(
            batch["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["value"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![2951]
        );
    }

    #[test]
    fn share_links_round_trip_the_canonical_document() {
        let document = r#"{"requirements":[{"item":"wand_fireblast","upgrade":{"at_least":3}}]}"#;
        let link = encode_share_link_impl(document).unwrap();
        assert_eq!(link, "https://shpd-seed-seeker.pages.dev/#q=QAMtCYAA");
        // Decoding returns the canonical document, which spells out the kind.
        let canonical = r#"{"requirements":[{"item":"wand_fireblast","kind":"wand","upgrade":{"at_least":3}}]}"#;
        assert_eq!(decode_share_text_impl(&link).unwrap(), canonical);
        assert_eq!(decode_share_text_impl("QAMtCYAA").unwrap(), canonical);
        assert!(encode_share_link_impl(r#"{"requirements":[]}"#).is_err());
        assert!(decode_share_text_impl("https://example.com/").is_err());
    }

    #[test]
    fn engine_info_serializes_the_shared_document_with_the_browser_cap() {
        let info: Value = serde_json::from_str(&engine_info()).unwrap();
        assert_eq!(info, engine_info_document());
    }

    #[test]
    fn interactive_seed_formatting_handles_partial_and_garbage_input() {
        assert_eq!(format_seed_code("a"), "A");
        assert_eq!(format_seed_code("abcD"), "ABC-D");
        assert_eq!(format_seed_code("abc-def-ghi"), "ABC-DEF-GHI");
        assert_eq!(format_seed_code(" a1!b@c#d$e%f^g&h*i extra"), "ABC-DEF-GHI");
        assert_eq!(format_seed_code("20260925"), "2026-09-25");
        assert_eq!(format_seed_code("åa😀b"), "AB");
    }

    #[test]
    fn seed_parsing_accepts_core_forms_and_rejects_invalid_codes() {
        let parsed: Value =
            serde_json::from_str(&parse_seed_code_impl("aaa-aaa-aab").unwrap()).unwrap();
        assert_eq!(parsed, json!({"code":"AAA-AAA-AAB","value":1}));
        assert!(parse_seed_code_impl("aaaaaaaaa").is_err());
        assert!(parse_seed_code_impl("AAA-AAA-AA0").is_err());
    }

    #[test]
    fn query_analysis_covers_valid_invalid_and_impossible_inputs() {
        let valid: Value = serde_json::from_str(&analyze_query(
            r#"{"requirements":[{"item":"wand_fireblast","upgrade":{"at_least":2}}]}"#,
        ))
        .unwrap();
        assert_eq!(valid["valid"], true);
        assert_eq!(valid["impossible"], false);
        assert!(valid["probability"].as_f64().is_some());

        let invalid: Value = serde_json::from_str(&analyze_query("not json")).unwrap();
        assert_eq!(invalid["valid"], false);
        assert!(invalid["error"].as_str().unwrap().contains("invalid JSON"));

        // A +4 ring exists only in the Imp's vault (floors 17-19), so a
        // search that stops before it can never match. (An uncursed +4 ring
        // is possible since 4.0.0: vault prizes are never cursed.)
        let impossible: Value = serde_json::from_str(&analyze_query(
            r#"{"requirements":[{"kind":"ring","upgrade":4,"uncursed":true}],"max_depth":16}"#,
        ))
        .unwrap();
        assert_eq!(impossible["valid"], true);
        assert_eq!(impossible["impossible"], true);
        assert!(impossible["probability"].is_null());
        assert!(!impossible["notes"].as_array().unwrap().is_empty());
    }

    #[test]
    fn wasm_entrypoints_reject_oversized_json_and_excessive_requirements() {
        let oversized = format!(
            r#"{{"requirements":[{{"kind":"ring"}}]{}}}"#,
            " ".repeat(super::MAX_QUERY_JSON_BYTES + 1)
        );
        let analysis: Value = serde_json::from_str(&analyze_query(&oversized)).unwrap();
        assert_eq!(analysis["valid"], false);
        assert!(
            analysis["error"]
                .as_str()
                .unwrap()
                .contains("maximum supported size")
        );
        assert!(filter_seeds_impl(&oversized, &[0.0]).is_err());
        assert!(
            super::filter_recipes_impl(
                r#"{"requirements":[{"kind":"ring"}]}"#,
                &[0.0],
                None,
                Some(&oversized),
            )
            .is_err()
        );
        assert!(SearchSession::new_impl(&oversized, 0.0, 1.0).is_err());

        let too_many = json!({
            "requirements": vec![json!({"kind": "ring"}); super::MAX_REQUIREMENTS + 1]
        })
        .to_string();
        let analysis: Value = serde_json::from_str(&analyze_query(&too_many)).unwrap();
        assert_eq!(analysis["valid"], false);
        assert!(
            analysis["error"]
                .as_str()
                .unwrap()
                .contains("too many requirements")
        );
        assert!(filter_seeds_impl(&too_many, &[0.0]).is_err());
        assert!(
            super::filter_recipes_impl(
                r#"{"requirements":[{"kind":"ring"}]}"#,
                &[0.0],
                None,
                Some(&too_many),
            )
            .is_err()
        );
        assert!(SearchSession::new_impl(&too_many, 0.0, 1.0).is_err());

        // seed_report, level_map, filter_seeds, results codecs, and share-text bounds:
        let oversized_report = format!(
            r#"{{"seed":"AAA-AAA-AAA"{}}}"#,
            " ".repeat(super::MAX_QUERY_JSON_BYTES + 1)
        );
        assert!(super::seed_report::seed_report_impl(&oversized_report).is_err());
        assert!(super::level_map_impl(&oversized_report).is_err());
        let many_reqs_report = json!({
            "seed": "AAA-AAA-AAA",
            "query": {"requirements": vec![json!({"kind": "ring"}); super::MAX_REQUIREMENTS + 1]}
        })
        .to_string();
        assert!(super::seed_report::seed_report_impl(&many_reqs_report).is_err());
        let many_reqs_map = json!({
            "seed": "AAA-AAA-AAA",
            "depth": 1,
            "query": {"requirements": vec![json!({"kind": "ring"}); super::MAX_REQUIREMENTS + 1]}
        })
        .to_string();
        assert!(super::level_map_impl(&many_reqs_map).is_err());
        let too_many_filter_seeds = vec![0.0_f64; super::MAX_FILTER_SEEDS + 1];
        assert!(
            filter_seeds_impl(
                r#"{"requirements":[{"kind":"ring"}]}"#,
                &too_many_filter_seeds
            )
            .is_err()
        );
        let oversized_trinkets = " ".repeat(super::MAX_TRINKETS_JSON_BYTES + 1);
        assert!(
            super::filter_recipes_impl(
                r#"{"requirements":[{"kind":"ring"}]}"#,
                &[0.0],
                Some(&oversized_trinkets),
                None,
            )
            .is_err()
        );
        let oversized_share = "A".repeat(shpd_seedfinder_core::deep_link::MAX_SHARE_TEXT_BYTES + 1);
        assert!(decode_share_text_impl(&oversized_share).is_err());
    }

    #[derive(Deserialize)]
    struct AndroidCatalog {
        entries: Vec<AndroidEntry>,
    }

    #[derive(Deserialize)]
    struct AndroidEntry {
        id: String,
        sprite: u16,
        #[serde(default)]
        class: Option<String>,
    }

    #[test]
    fn android_catalog_agrees_with_the_core_catalog() {
        use shpd_seedfinder_core::catalog::WeaponCategory;

        let catalog: AndroidCatalog = serde_json::from_str(include_str!(
            "../../../android/app/src/main/assets/third_party/shattered-pixel-dungeon/catalog-v4.0.4.json"
        ))
        .unwrap();
        // Every frontend draws an item from the core catalog's sprite cell.
        for entry in &catalog.entries {
            let definition = item_by_stable_id(&entry.id).unwrap();
            assert_eq!(entry.sprite, definition.sprite_index, "{}", entry.id);
        }

        // The asset's melee/thrown classes mirror the core catalog exactly.
        for entry in &catalog.entries {
            let expected =
                item_by_stable_id(&entry.id)
                    .unwrap()
                    .weapon_category()
                    .map(|category| match category {
                        WeaponCategory::Melee => "melee",
                        WeaponCategory::Thrown => "thrown",
                    });
            assert_eq!(entry.class.as_deref(), expected, "{}", entry.id);
        }

        // The frontends keep tipped darts out of their item pickers by the
        // `_dart` id suffix, so the suffix must name exactly the core's
        // tipped-dart set.
        for entry in &catalog.entries {
            assert_eq!(
                entry.id.ends_with("_dart"),
                item_by_stable_id(&entry.id).unwrap().id.is_tipped_dart(),
                "{}",
                entry.id
            );
        }
    }

    #[test]
    fn artifact_shared_catalog_agrees_with_engine_wire_metadata() {
        let entries: Value =
            serde_json::from_str(include_str!("../../../android/app/src/main/assets/third_party/shattered-pixel-dungeon/catalog-v4.0.4.json"))
                .unwrap();
        let entries: Vec<_> = entries["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["type"] == "artifact")
            .collect();
        assert_eq!(entries.len(), 11);
        for entry in entries {
            let definition =
                shpd_seedfinder_core::catalog::item_by_stable_id(entry["id"].as_str().unwrap())
                    .unwrap();
            assert_eq!(
                definition.kind,
                shpd_seedfinder_core::catalog::ItemKind::Artifact
            );
            assert_eq!(
                entry["type"],
                shpd_seedfinder_core::catalog::kind_name(definition.kind)
            );
            assert_eq!(entry["name"], definition.name);
            assert_eq!(entry["sprite"], definition.sprite_index);
        }
    }

    #[test]
    fn filtering_seeds_agrees_with_the_search_matcher() {
        // Find a couple of matches in a small range first, then check that
        // filtering keeps exactly those seeds among a mixed candidate list.
        let query_json =
            r#"{"requirements":[{"kind":"ring","upgrade":{"at_least":1}}],"max_depth":6}"#;
        let query = json_query::decode(query_json).unwrap();
        let matches = search_parallel(
            &CanonicalMainWorldGenerator,
            &query,
            SearchOptions {
                start_seed: 0,
                // An upgraded ring matches every few seeds, so this small
                // range still mixes kept and dropped candidates while staying
                // affordable in an unoptimised test build.
                end_seed_exclusive: 200,
                workers: NonZeroUsize::MIN,
                chunk_size: NonZeroUsize::new(64).unwrap(),
                max_results: NonZeroUsize::new(MAX_RESULTS).unwrap(),
            },
            &SearchProgress::default(),
        )
        .unwrap()
        .worlds
        .into_iter()
        .map(|world| world.seed.value())
        .collect::<Vec<_>>();
        assert!(!matches.is_empty());

        #[allow(clippy::cast_precision_loss)]
        let candidates = (0..200_u64).map(|seed| seed as f64).collect::<Vec<_>>();
        let output: Value =
            serde_json::from_str(&filter_seeds_impl(query_json, &candidates).unwrap()).unwrap();
        let kept = output
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["value"].as_u64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(kept, matches);

        assert!(filter_seeds_impl("not json", &[0.0]).is_err());
        assert!(filter_seeds_impl(query_json, &[-1.0]).is_err());
        assert_eq!(filter_seeds_impl(query_json, &[]).unwrap(), "[]");
    }

    #[test]
    fn cooperative_search_matches_one_worker_parallel_search() {
        let query_json = r#"{
            "max_depth": 9,
            "requirements":[{
                "item":"wand_fireblast",
                "upgrade":{"exact":3},
                "source":"wandmaker_reward"
            }]
        }"#;
        let query = json_query::decode(query_json).unwrap();
        let parallel = search_parallel(
            &CanonicalMainWorldGenerator,
            &query,
            SearchOptions {
                start_seed: 0,
                // Seeds 104, 164, 224 and 289 award this wand, so the range
                // holds several matches while the two sides still cut their
                // chunks at different, non-aligned boundaries. Anything much
                // larger turns an unoptimised test build into minutes of CI.
                end_seed_exclusive: 300,
                workers: NonZeroUsize::MIN,
                chunk_size: NonZeroUsize::new(137).unwrap(),
                max_results: NonZeroUsize::new(MAX_RESULTS).unwrap(),
            },
            &SearchProgress::default(),
        )
        .unwrap()
        .worlds
        .into_iter()
        .map(|world| world.seed.value())
        .collect::<Vec<_>>();
        assert!(!parallel.is_empty());

        let mut session = SearchSession::new_impl(query_json, 0.0, 300.0).unwrap();
        let mut cooperative = Vec::new();
        loop {
            let output: Value = serde_json::from_str(&session.advance(113)).unwrap();
            cooperative.extend(
                output["matches"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|seed| seed["value"].as_u64().unwrap()),
            );
            if output["state"] == "completed" {
                break;
            }
        }
        assert_eq!(cooperative, parallel);
    }
}
