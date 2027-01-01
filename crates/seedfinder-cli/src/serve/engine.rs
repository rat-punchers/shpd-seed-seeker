//! Stateless native engine HTTP endpoints matching `seedfinder-wasm` 1:1.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Deserialize;
use serde_json::{Value, json};
use shpd_seedfinder_core::auto_trinkets::{self, SeedRecipe, TrinketSearchMatch};
use shpd_seedfinder_core::catalog::item;
use shpd_seedfinder_core::deep_link;
use shpd_seedfinder_core::engine_info;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::level_map::assets as map_assets;
use shpd_seedfinder_core::main_world::CanonicalMainWorldGenerator;
use shpd_seedfinder_core::probability::estimate_match_probability;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::results_export;
use shpd_seedfinder_core::seed::{self, DungeonSeed};
use shpd_seedfinder_session::{
    LevelMapCallError, SeedReportCallError, available_workers, filter_matching_recipes,
    production_level_map_document, production_seed_report_document,
};

const MAX_FILTER_SEEDS: usize = 65_536;
const FLOOR_ODDS_DEPTHS: [u8; 5] = [4, 9, 14, 19, 24];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FilterSeedsRequest {
    query: Value,
    seeds: Vec<u64>,
    #[serde(default)]
    trinkets: Option<Vec<Value>>,
    #[serde(default, alias = "base_query")]
    base_query: Option<Value>,
}

pub(super) fn dispatch(action: &str, input: &str) -> Option<Result<Value, String>> {
    Some(match action {
        "engine-info" => Ok(engine_info::document()),
        "analyze-query" => Ok(analyze_query(input)),
        "floor-odds" => floor_odds(input),
        "seed-report" => seed_report(input),
        "level-map" => level_map(input),
        "filter-seeds" => filter_seeds(input),
        "parse-seed" => parse_seed(input),
        "encode-share-link" => encode_share_link(input),
        "decode-share-text" => decode_share_text(input),
        "encode-query" => results_export::encode_query_document(input).map(Value::String),
        "encode-results" => results_export::encode_document(input).map(Value::String),
        "decode-results" => decode_results(input),
        _ => return None,
    })
}

pub(super) fn level_map_asset(id: &str) -> Option<&'static [u8]> {
    map_assets::get(id).map(|asset| asset.png)
}

pub(super) fn decode_query_field(value: &Value) -> Result<SearchQuery, String> {
    match value {
        Value::String(text) => json_query::decode(text),
        Value::Object(_) => json_query::decode(&value.to_string()),
        _ => Err("Expected query JSON string or object.".to_owned()),
    }
}

pub(super) fn recipe_json(recipe: SeedRecipe) -> Value {
    json!({
        "code": recipe.seed.to_code(),
        "value": recipe.seed.value(),
        "selectedTrinket": recipe.trinket.map(|id| item(id).stable_id),
    })
}

fn analyze_query(input: &str) -> Value {
    let query = match json_query::decode(input) {
        Ok(query) => query,
        Err(error) => return json!({ "valid": false, "error": error }),
    };
    let (probability, impossible, notes) = analyze_decoded(&query);
    json!({
        "valid": true,
        "probability": probability,
        "impossible": impossible,
        "notes": notes,
    })
}

fn analyze_decoded(query: &SearchQuery) -> (Option<f64>, bool, Vec<String>) {
    let plan = QueryPlan::analyze(query);
    let impossible = plan.is_unsatisfiable();
    let probability = (!impossible)
        .then(|| estimate_match_probability(query))
        .filter(|v| v.is_finite());
    let notes = plan
        .unsatisfiable_reason()
        .map(str::to_owned)
        .into_iter()
        .collect();
    (probability, impossible, notes)
}

fn floor_odds(input: &str) -> Result<Value, String> {
    let query = json_query::decode(input)?;
    let mut results = Vec::with_capacity(FLOOR_ODDS_DEPTHS.len());
    for depth in FLOOR_ODDS_DEPTHS {
        let mut candidate = query.clone();
        candidate.max_depth = depth;
        if let Err(error) = candidate.validate() {
            results.push(json!({
                "depth": depth,
                "valid": false,
                "error": format!("invalid query: {error}"),
            }));
            continue;
        }
        let (probability, impossible, notes) = analyze_decoded(&candidate);
        results.push(json!({
            "depth": depth,
            "valid": true,
            "probability": probability,
            "impossible": impossible,
            "notes": notes,
        }));
    }
    Ok(Value::Array(results))
}

fn seed_report(input: &str) -> Result<Value, String> {
    if input.len() > json_query::MAX_QUERY_JSON_BYTES {
        return Err("request exceeds maximum supported size".to_owned());
    }
    let doc = production_seed_report_document(input.as_bytes()).map_err(|err| match err {
        SeedReportCallError::Request(msg) | SeedReportCallError::Generation(msg) => msg,
        SeedReportCallError::Panicked => "seed report generation panicked".to_owned(),
    })?;
    serde_json::from_str(&doc).map_err(|e| e.to_string())
}

fn level_map(input: &str) -> Result<Value, String> {
    if input.len() > json_query::MAX_QUERY_JSON_BYTES {
        return Err("request exceeds maximum supported size".to_owned());
    }
    let doc = production_level_map_document(input.as_bytes()).map_err(|err| match err {
        LevelMapCallError::Request(msg) | LevelMapCallError::Generation(msg) => msg,
        LevelMapCallError::Panicked => "level map generation panicked".to_owned(),
    })?;
    serde_json::from_str(&doc).map_err(|e| e.to_string())
}

fn filter_seeds(input: &str) -> Result<Value, String> {
    let request: FilterSeedsRequest =
        serde_json::from_str(input).map_err(|e| format!("invalid filter request: {e}"))?;
    if request.seeds.len() > MAX_FILTER_SEEDS {
        return Err(format!(
            "too many seeds to filter (limit {MAX_FILTER_SEEDS})"
        ));
    }
    let query = decode_query_field(&request.query)?;
    let base = request
        .base_query
        .as_ref()
        .filter(|v| !v.is_null())
        .map(decode_query_field)
        .transpose()?;
    let seeds = request
        .seeds
        .iter()
        .map(|&v| DungeonSeed::new(v).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let matched = filter_recipes(&query, &seeds, request.trinkets.as_deref(), base.as_ref())?;
    Ok(Value::Array(matched.into_iter().map(recipe_json).collect()))
}

pub(super) fn filter_recipes(
    query: &SearchQuery,
    seeds: &[DungeonSeed],
    trinkets: Option<&[Value]>,
    base: Option<&SearchQuery>,
) -> Result<Vec<SeedRecipe>, String> {
    let plan = QueryPlan::analyze(query);
    if plan.is_unsatisfiable() || seeds.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(choices) = trinkets {
        if choices.len() != seeds.len() {
            return Err("trinkets must contain one choice per seed".to_owned());
        }
        let recipes = seeds
            .iter()
            .zip(choices)
            .map(|(&seed, choice)| {
                results_export::decode_trinket(seed, choice)
                    .map(|trinket| SeedRecipe { seed, trinket })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(base) = base {
            return filter_matching_recipes(query, base, &recipes)
                .map(|m| m.into_iter().map(|entry| entry.recipe).collect())
                .map_err(|e| format!("filtering failed: {e:?}"));
        }
        let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
        if auto_trinkets::enabled(query) {
            return run_parallel(&recipes, |slice| {
                auto_trinkets::filter_batch(&generator, query, &plan, slice)
            });
        }
        return run_parallel(seeds, |slice| {
            auto_trinkets::search_batch(&generator, query, &plan, slice)
        });
    }
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    run_parallel(seeds, |slice| {
        auto_trinkets::search_batch(&generator, query, &plan, slice)
    })
}

fn run_parallel<T: Sync, F>(items: &[T], eval: F) -> Result<Vec<SeedRecipe>, String>
where
    F: Fn(&[T]) -> Vec<Option<TrinketSearchMatch>> + Sync,
{
    let workers = available_workers().min(items.len()).max(1);
    let slice_len = items.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(slice_len)
            .map(|slice| {
                let eval = &eval;
                scope.spawn(move || {
                    catch_unwind(AssertUnwindSafe(|| {
                        eval(slice)
                            .into_iter()
                            .flatten()
                            .map(|m| m.recipe)
                            .collect::<Vec<_>>()
                    }))
                })
            })
            .collect();
        let mut matched = Vec::new();
        for handle in handles {
            let batch = handle
                .join()
                .ok()
                .and_then(Result::ok)
                .ok_or_else(|| "seed filtering worker panicked".to_owned())?;
            matched.extend(batch);
        }
        Ok(matched)
    })
}

fn parse_seed(input: &str) -> Result<Value, String> {
    let doc = seed::parse_document(input.trim()).map_err(|e| e.to_string())?;
    serde_json::from_str(&doc).map_err(|e| e.to_string())
}

fn encode_share_link(input: &str) -> Result<Value, String> {
    let query = json_query::decode(input)?;
    deep_link::encode_link(&query).map(Value::String)
}

fn decode_share_text(input: &str) -> Result<Value, String> {
    if input.len() > json_query::MAX_QUERY_JSON_BYTES {
        return Err("share text exceeds maximum supported size".to_owned());
    }
    let query = deep_link::decode_text(input)?;
    Ok(Value::String(json_query::encode(&query).to_string()))
}

fn decode_results(input: &str) -> Result<Value, String> {
    let doc = results_export::decode_document(input)?;
    serde_json::from_str(&doc).map_err(|e| e.to_string())
}
