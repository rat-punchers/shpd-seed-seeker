//! Wire JSON envelopes, query compilation, selectivity gate, and validation
//! shared across `GpuScreen` and native unit tests.

use serde_json::json;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::search::FloorGate as _;
use shpd_seedfinder_core::seed::TOTAL_SEEDS;

/// Fixed seed window measured during `GpuScreen.prepare` for the `lowGain` gate.
pub const PROBE_WINDOW_SEEDS: u32 = 32_768;
/// Highest survival rate, in percent, at which GPU screening is worth using.
pub const MAX_SURVIVAL_PERCENT: u64 = 3;
/// Largest query JSON [`compile_web_query`] accepts.
pub const MAX_QUERY_BYTES: usize = 64 * 1024;
/// Most requirements a GPU-screened query may carry.
pub const MAX_REQUIREMENTS: usize = 64;

/// Returns the `gpu_info` document: `ready`, or `failed` when there is a `failure`.
#[must_use]
pub fn info_json(failure: Option<&str>, device_name: Option<&str>) -> String {
    json!({
        "state": if failure.is_some() { "failed" } else { "ready" },
        "reason": failure,
        "deviceName": device_name,
        "backend": "webgpu",
    })
    .to_string()
}

/// Returns the document `GpuScreen.prepare` resolves to.
#[must_use]
pub fn prepare_json(state: &str, reason: Option<&str>) -> String {
    json!({ "state": state, "reason": reason }).to_string()
}

/// Compiled Stage-A preflight state for one browser search query. Also the key
/// under which its `lowGain` / `active` decision is remembered.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PreparedQuery {
    pub compiled: FlatPreflightQuery,
    pub challenges: u32,
    pub gen_depth: u32,
    pub needs_vault: bool,
}

impl PreparedQuery {
    #[must_use]
    pub const fn batch_header(&self, start_seed: u64, count: u32) -> FlatSeedBatchHeader {
        FlatSeedBatchHeader::new(
            start_seed,
            count,
            self.challenges,
            self.gen_depth,
            self.needs_vault,
        )
    }
}

/// Decodes and compiles `query_json` into a Stage-A [`PreparedQuery`], or `None`
/// for an impossible query or one with no Stage-A filters (`idle` / `noFilters`).
///
/// # Errors
/// Returns an error string when `query_json` is malformed or invalid.
pub fn compile_web_query(query_json: &str) -> Result<Option<PreparedQuery>, String> {
    if query_json.len() > MAX_QUERY_BYTES {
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
    let plan = QueryPlan::analyze(&query);
    if plan.is_unsatisfiable() {
        return Ok(None);
    }
    let compiled = plan.compile_flat_preflight();
    if !compiled.has_active_filters() {
        return Ok(None);
    }
    Ok(Some(PreparedQuery {
        compiled,
        challenges: u32::from(query.challenges.bits()),
        gen_depth: u32::from(plan.generation_depth()),
        needs_vault: plan.wants_vault_treasure(),
    }))
}

/// Returns `true` when the measured survival rate is at most [`MAX_SURVIVAL_PERCENT`].
#[must_use]
pub const fn passes_gain_gate(survivors: usize, tested: u32) -> bool {
    if tested == 0 {
        return false;
    }
    (survivors as u64).saturating_mul(100) <= (tested as u64).saturating_mul(MAX_SURVIVAL_PERCENT)
}

/// Validates a JS `number` start seed against `0..TOTAL_SEEDS`.
///
/// # Errors
/// Returns an error message for non-finite, fractional, or out-of-range values.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn validate_start_seed(start_seed: f64) -> Result<u64, String> {
    let max_inclusive = (TOTAL_SEEDS - 1) as f64;
    if !start_seed.is_finite()
        || start_seed.fract() != 0.0
        || start_seed < 0.0
        || start_seed > max_inclusive
    {
        return Err(format!(
            "startSeed must be an integer in 0..{}",
            TOTAL_SEEDS - 1
        ));
    }
    Ok(start_seed as u64)
}

/// Clamps a requested screening window so `start_seed + count <= TOTAL_SEEDS`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn clamp_screen_count(start_seed: u64, count: u32) -> u32 {
    TOTAL_SEEDS.saturating_sub(start_seed).min(u64::from(count)) as u32
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use shpd_seedfinder_core::seed::TOTAL_SEEDS;

    use super::{
        PROBE_WINDOW_SEEDS, clamp_screen_count, compile_web_query, info_json, passes_gain_gate,
        prepare_json, validate_start_seed,
    };

    fn parse(document: &str) -> Value {
        serde_json::from_str(document).unwrap()
    }

    #[test]
    fn info_and_prepare_documents_have_the_expected_shape() {
        assert_eq!(
            parse(&info_json(None, Some("Apple GPU"))),
            json!({"state":"ready","reason":null,"deviceName":"Apple GPU","backend":"webgpu"})
        );
        assert_eq!(
            parse(&info_json(Some("checkFailed"), None)),
            json!({"state":"failed","reason":"checkFailed","deviceName":null,"backend":"webgpu"})
        );
        assert_eq!(
            parse(&prepare_json("active", None)),
            json!({"state": "active", "reason": null})
        );
        assert_eq!(
            parse(&prepare_json("idle", Some("lowGain"))),
            json!({"state": "idle", "reason": "lowGain"})
        );
    }

    #[test]
    fn impossible_and_non_filter_queries_have_nothing_to_screen() {
        let impossible =
            r#"{"requirements":[{"kind":"ring","upgrade":4,"uncursed":true}],"max_depth":16}"#;
        assert!(compile_web_query(impossible).unwrap().is_none());
        let no_filters = r#"{"requirements":[{"item":"wand_fireblast","upgrade":{"at_least":3}}]}"#;
        assert!(compile_web_query(no_filters).unwrap().is_none());
        let eligible = r#"{"requirements":[{"item":"mimic_tooth"}]}"#;
        assert!(compile_web_query(eligible).unwrap().is_some());
        assert!(compile_web_query("not json").is_err());

        let oversized = format!(
            r#"{{"requirements":[{{"item":"mimic_tooth"}}]{}}}"#,
            " ".repeat(super::MAX_QUERY_BYTES + 1)
        );
        assert!(compile_web_query(&oversized).is_err());
        let too_many = json!({
            "requirements": vec![json!({"kind": "ring"}); super::MAX_REQUIREMENTS + 1]
        })
        .to_string();
        assert!(compile_web_query(&too_many).is_err());
    }

    #[test]
    fn gain_gate_and_start_seed_validation() {
        assert!(passes_gain_gate(0, PROBE_WINDOW_SEEDS));
        assert!(passes_gain_gate(983, PROBE_WINDOW_SEEDS));
        assert!(!passes_gain_gate(984, PROBE_WINDOW_SEEDS));
        assert!(passes_gain_gate(3, 100));
        assert!(!passes_gain_gate(4, 100));
        assert!(!passes_gain_gate(0, 0));
        assert_eq!(validate_start_seed(0.0).unwrap(), 0);
        assert_eq!(validate_start_seed(123_456.0).unwrap(), 123_456);
        assert!(validate_start_seed(-1.0).is_err());
        assert!(validate_start_seed(1.5).is_err());
        assert!(validate_start_seed(f64::NAN).is_err());
        assert!(validate_start_seed(f64::INFINITY).is_err());
        assert_eq!(clamp_screen_count(0, 65_536), 65_536);
        assert_eq!(clamp_screen_count(TOTAL_SEEDS - 17, 65_536), 17);
        assert_eq!(clamp_screen_count(TOTAL_SEEDS, 65_536), 0);
    }
}
