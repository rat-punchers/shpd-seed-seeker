//! Wire JSON envelopes, query compilation, selectivity gate, and validation
//! shared across `GpuScreen` and native unit tests.

use serde::Serialize;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::search::FloorGate as _;
use shpd_seedfinder_core::seed::TOTAL_SEEDS;

/// Fixed seed window measured during `GpuScreen.prepare` for the `lowGain` gate.
pub const PROBE_WINDOW_SEEDS: u32 = 32_768;
/// Maximum passing rate (`<= 3%`, Section 6.6 Speed #2) to accept GPU screening.
pub const MAX_SURVIVAL_PERCENT: u64 = 3;

/// Exact Section 6.4 `gpu_info` wire document.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct GpuInfoJson {
    pub state: &'static str,
    pub reason: Option<&'static str>,
    #[serde(rename = "deviceName")]
    pub device_name: Option<String>,
    pub backend: &'static str,
}

impl GpuInfoJson {
    #[must_use]
    pub fn ready(device_name: Option<String>) -> Self {
        Self {
            state: "ready",
            reason: None,
            device_name,
            backend: "webgpu",
        }
    }

    #[must_use]
    pub fn failed(reason: &'static str, device_name: Option<String>) -> Self {
        Self {
            state: "failed",
            reason: Some(reason),
            device_name,
            backend: "webgpu",
        }
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            r#"{"state":"failed","reason":"initFailed","deviceName":null,"backend":"webgpu"}"#
                .to_owned()
        })
    }
}

/// Exact Section 6.7 `GpuScreen.prepare` return document.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PrepareOutputJson {
    pub state: &'static str,
    pub reason: Option<&'static str>,
}

impl PrepareOutputJson {
    #[must_use]
    pub const fn active() -> Self {
        Self {
            state: "active",
            reason: None,
        }
    }

    #[must_use]
    pub const fn idle(reason: &'static str) -> Self {
        Self {
            state: "idle",
            reason: Some(reason),
        }
    }

    #[must_use]
    pub const fn failed(reason: &'static str) -> Self {
        Self {
            state: "failed",
            reason: Some(reason),
        }
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|_| r#"{"state":"failed","reason":"initFailed"}"#.to_owned())
    }
}

/// Process-lifetime cache key for per-query `lowGain` / `active` decisions.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct QueryCacheKey {
    compiled_bytes: [u8; 256],
    challenges: u32,
    gen_depth: u32,
    needs_vault: bool,
}

/// Compiled Stage-A preflight state for one browser search query.
#[derive(Clone, Copy, Debug)]
pub struct PreparedQuery {
    pub compiled: FlatPreflightQuery,
    pub challenges: u32,
    pub gen_depth: u32,
    pub needs_vault: bool,
}

impl PreparedQuery {
    #[must_use]
    pub fn cache_key(&self) -> QueryCacheKey {
        let mut compiled_bytes = [0_u8; 256];
        compiled_bytes.copy_from_slice(bytemuck::bytes_of(&self.compiled));
        QueryCacheKey {
            compiled_bytes,
            challenges: self.challenges,
            gen_depth: self.gen_depth,
            needs_vault: self.needs_vault,
        }
    }

    #[must_use]
    pub const fn batch_header(&self, start_seed: u64, count: u32) -> FlatSeedBatchHeader {
        FlatSeedBatchHeader {
            start_seed: U64LoHi::from_u64(start_seed),
            count,
            challenges: self.challenges,
            max_depth: self.gen_depth,
            flags: if self.needs_vault {
                FlatSeedBatchHeader::FLAG_GENERATE_VAULT
            } else {
                0
            },
            _pad: [0; 2],
        }
    }
}

/// Result of compiling a JSON query document for WebGPU Stage-A preflight.
#[derive(Clone, Debug)]
pub enum CompiledOutcome {
    /// Impossible query or query with no active Stage-A filters (`idle` / `noFilters`).
    IdleNoFilters,
    /// Eligible for self-check and selectivity probing.
    Eligible(Box<PreparedQuery>),
}

/// Decodes and compiles `query_json` into a Stage-A [`PreparedQuery`].
///
/// # Errors
/// Returns an error string when `query_json` is malformed or invalid.
pub fn compile_web_query(query_json: &str) -> Result<CompiledOutcome, String> {
    let query = json_query::decode(query_json)?;
    let plan = QueryPlan::analyze(&query);
    if plan.is_unsatisfiable() {
        return Ok(CompiledOutcome::IdleNoFilters);
    }
    let compiled = plan.compile_flat_preflight();
    if !compiled.has_active_filters() {
        return Ok(CompiledOutcome::IdleNoFilters);
    }
    Ok(CompiledOutcome::Eligible(Box::new(PreparedQuery {
        compiled,
        challenges: u32::from(query.challenges.bits()),
        gen_depth: u32::from(plan.generation_depth()),
        needs_vault: plan.wants_vault_treasure(),
    })))
}

/// Returns `true` when the measured survival rate is at most 3% (Section 6.6).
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
        CompiledOutcome, GpuInfoJson, PROBE_WINDOW_SEEDS, PrepareOutputJson, clamp_screen_count,
        compile_web_query, passes_gain_gate, validate_start_seed,
    };

    #[test]
    fn gpu_info_and_prepare_json_match_spec_schema() {
        let ready: Value =
            serde_json::from_str(&GpuInfoJson::ready(Some("Apple GPU".into())).to_json()).unwrap();
        assert_eq!(
            ready,
            json!({"state":"ready","reason":null,"deviceName":"Apple GPU","backend":"webgpu"})
        );
        let failed: Value =
            serde_json::from_str(&GpuInfoJson::failed("checkFailed", None).to_json()).unwrap();
        assert_eq!(
            failed,
            json!({"state":"failed","reason":"checkFailed","deviceName":null,"backend":"webgpu"})
        );
        assert_eq!(
            serde_json::from_str::<Value>(&PrepareOutputJson::active().to_json()).unwrap(),
            json!({"state": "active", "reason": null})
        );
        assert_eq!(
            serde_json::from_str::<Value>(&PrepareOutputJson::idle("lowGain").to_json()).unwrap(),
            json!({"state": "idle", "reason": "lowGain"})
        );
        assert_eq!(
            serde_json::from_str::<Value>(&PrepareOutputJson::failed("checkFailed").to_json())
                .unwrap(),
            json!({"state": "failed", "reason": "checkFailed"})
        );
    }

    #[test]
    fn impossible_and_non_filter_queries_report_idle_no_filters() {
        let impossible =
            r#"{"requirements":[{"kind":"ring","upgrade":4,"uncursed":true}],"max_depth":16}"#;
        assert!(matches!(
            compile_web_query(impossible).unwrap(),
            CompiledOutcome::IdleNoFilters
        ));
        let no_filters = r#"{"requirements":[{"item":"wand_fireblast","upgrade":{"at_least":3}}]}"#;
        assert!(matches!(
            compile_web_query(no_filters).unwrap(),
            CompiledOutcome::IdleNoFilters
        ));
        let eligible = r#"{"requirements":[{"item":"mimic_tooth"}]}"#;
        assert!(matches!(
            compile_web_query(eligible).unwrap(),
            CompiledOutcome::Eligible(_)
        ));
        assert!(compile_web_query("not json").is_err());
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
