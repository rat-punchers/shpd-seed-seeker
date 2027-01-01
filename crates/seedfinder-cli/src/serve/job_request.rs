//! Request parsing and retained-seed verification for native search jobs.

use std::collections::HashSet;
use std::num::NonZeroUsize;

use serde::Deserialize;
use serde_json::Value;
use shpd_seedfinder_core::auto_trinkets::SeedRecipe;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::probability::estimate_match_probability;
use shpd_seedfinder_core::query::SearchQuery;
use shpd_seedfinder_core::seed::{DungeonSeed, TOTAL_SEEDS};
use shpd_seedfinder_session::MAX_RESULTS;

use super::engine;

fn present_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartEnvelope {
    query: Value,
    #[serde(default)]
    workers: Option<usize>,
    #[serde(default)]
    resume_from: Option<u64>,
    #[serde(default)]
    scan_len: Option<u64>,
    #[serde(default)]
    retained: Vec<RetainedSeed>,
    #[serde(default, alias = "base_query")]
    base_query: Option<Value>,
    #[serde(default, deserialize_with = "present_value")]
    probability: Option<Value>,
    #[serde(default)]
    initial_tested: Option<u64>,
    #[serde(default)]
    initial_elapsed_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RetainedSeed {
    #[serde(default)]
    code: Option<String>,
    value: u64,
    #[serde(default, deserialize_with = "present_value")]
    selected_trinket: Option<Value>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StatusRequest {
    #[serde(default)]
    pub session_id: Option<u64>,
    #[serde(default)]
    pub after: Option<usize>,
}

impl StatusRequest {
    pub(super) fn parse(input: &str) -> Result<Self, String> {
        if input.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str(input).map_err(|e| format!("invalid status request: {e}"))
    }
}

pub(super) struct StartRequest {
    pub query: SearchQuery,
    pub workers: NonZeroUsize,
    pub resume: Option<(u64, u64)>,
    pub retained: Vec<SeedRecipe>,
    pub probability: Option<f64>,
    pub base_tested: u64,
    pub base_elapsed_ms: u64,
}

impl StartRequest {
    pub(super) fn parse(input: &str, max_workers: NonZeroUsize) -> Result<Self, String> {
        let parsed: Value =
            serde_json::from_str(input).map_err(|e| format!("invalid JSON: {e}"))?;
        if parsed
            .as_object()
            .is_some_and(|obj| obj.contains_key("query"))
        {
            let env: StartEnvelope = serde_json::from_value(parsed)
                .map_err(|e| format!("invalid start request: {e}"))?;
            let query = engine::decode_query_field(&env.query)?;
            let workers = match env.workers {
                None => max_workers,
                Some(0) => return Err("Worker count must be at least 1.".into()),
                Some(n) => NonZeroUsize::new(n).unwrap().min(max_workers),
            };
            let resume = match (env.resume_from, env.scan_len) {
                (Some(from), Some(len)) => {
                    if from >= TOTAL_SEEDS || len > TOTAL_SEEDS {
                        return Err("resume range exceeds seed space".into());
                    }
                    Some((from, len))
                }
                (None, None) => None,
                _ => return Err("resumeFrom and scanLen must be provided together.".into()),
            };
            let base = env
                .base_query
                .as_ref()
                .filter(|v| !v.is_null())
                .map(engine::decode_query_field)
                .transpose()?;
            let retained = verify_retained(&query, base.as_ref(), &env.retained)?;
            let probability = match env.probability {
                Some(Value::Null) => None,
                Some(v) => v.as_f64().filter(|p| p.is_finite()),
                None => query_probability(&query),
            };
            return Ok(Self {
                query,
                workers,
                resume,
                retained,
                probability,
                base_tested: env.initial_tested.unwrap_or(0),
                base_elapsed_ms: env.initial_elapsed_ms.unwrap_or(0),
            });
        }
        let query = json_query::decode(input)?;
        let probability = query_probability(&query);
        Ok(Self {
            query,
            workers: max_workers,
            resume: None,
            retained: Vec::new(),
            probability,
            base_tested: 0,
            base_elapsed_ms: 0,
        })
    }
}

fn query_probability(query: &SearchQuery) -> Option<f64> {
    let plan = QueryPlan::analyze(query);
    (!plan.is_unsatisfiable())
        .then(|| estimate_match_probability(query))
        .filter(|v| v.is_finite())
}

fn verify_retained(
    query: &SearchQuery,
    base: Option<&SearchQuery>,
    entries: &[RetainedSeed],
) -> Result<Vec<SeedRecipe>, String> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let has_trinkets = base.is_some() || entries.iter().any(|e| e.selected_trinket.is_some());
    let mut dedup = HashSet::with_capacity(entries.len());
    let mut seeds = Vec::with_capacity(entries.len());
    let mut trinkets = Vec::with_capacity(entries.len());
    for entry in entries {
        let seed = DungeonSeed::new(entry.value).map_err(|e| e.to_string())?;
        if let Some(code) = &entry.code
            && seed.to_code() != *code
        {
            return Err(format!("retained seed code {code:?} does not match value"));
        }
        if dedup.insert(seed.value()) {
            seeds.push(seed);
            if has_trinkets {
                trinkets.push(entry.selected_trinket.clone().unwrap_or(Value::Null));
            }
        }
    }
    let mut matched = engine::filter_recipes(
        query,
        &seeds,
        has_trinkets.then_some(trinkets.as_slice()),
        base,
    )?;
    matched.truncate(MAX_RESULTS);
    Ok(matched)
}
