//! Per-pipeline Stage-A GPU self-check suite verified against
//! `eval_preflight_batch_cpu` before trusting any GPU survivors.

use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::search::FloorGate as _;
use shpd_seedfinder_gpu::{PIPE_FAST, PIPE_QUESTS_COMPACT, PIPE_QUESTS_DIRECT, PIPE_VAULT};

use super::driver::{DriverError, LiveGpuHandle};

pub(super) const SELF_CHECK_BASE_SEED: u64 = 1_000_000;
pub(super) const SELF_CHECK_SEEDS: u32 = 4_096;
#[cfg(test)]
pub(super) const TAIL_READBACK_THRESHOLD: usize = 4_095;

#[derive(Clone, Debug)]
pub(super) struct SelfCheckCase {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) name: &'static str,
    pub(super) start_seed: u64,
    pub(super) count: u32,
    pub(super) max_depth: u8,
    pub(super) wants_vault: bool,
    pub(super) query: FlatPreflightQuery,
}

impl SelfCheckCase {
    pub(super) fn header(&self) -> FlatSeedBatchHeader {
        FlatSeedBatchHeader {
            start_seed: U64LoHi::from_u64(self.start_seed),
            count: self.count,
            max_depth: u32::from(self.max_depth),
            challenges: 0,
            flags: u32::from(self.wants_vault),
            ..FlatSeedBatchHeader::default()
        }
    }
}

#[derive(Debug)]
pub(super) enum SelfCheckError {
    Interrupted,
    Mismatch,
    Driver(DriverError),
}

fn compile_json_case(name: &'static str, count: u32, json: &str) -> SelfCheckCase {
    let query = json_query::decode(json).expect("built-in self-check query must be valid JSON");
    let plan = QueryPlan::analyze(&query);
    let flat = plan.compile_flat_preflight();
    SelfCheckCase {
        name,
        start_seed: SELF_CHECK_BASE_SEED,
        count,
        max_depth: plan.generation_depth(),
        wants_vault: plan.wants_vault_treasure(),
        query: flat,
    }
}

fn trinket_all_case() -> SelfCheckCase {
    // 1 required trinket in initial offers: 4/17 ≈ 23.5% survival.
    let mut q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 1 << 0,
        ..FlatPreflightQuery::default()
    };
    q.trinket_transmute_limit = 0;
    SelfCheckCase {
        name: "trinket_all",
        start_seed: SELF_CHECK_BASE_SEED,
        count: SELF_CHECK_SEEDS,
        max_depth: 2,
        wants_vault: false,
        query: q,
    }
}

fn trinket_any_case(name: &'static str, count: u32) -> SelfCheckCase {
    // Any of 2 trinkets in initial offers: ~42.6% survival (16,384 seeds -> ~6,980 > 4,095).
    let q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_TRINKETS | FlatPreflightQuery::FLAG_TRINKET_MODE_ANY,
        trinket_offer_mask: (1 << 0) | (1 << 1),
        ..FlatPreflightQuery::default()
    };
    SelfCheckCase {
        name,
        start_seed: SELF_CHECK_BASE_SEED,
        count,
        max_depth: 2,
        wants_vault: false,
        query: q,
    }
}

fn decks_case() -> SelfCheckCase {
    // Early ring deck check (2/12 ≈ 16.7% survival) + artifact deck (2/11 ≈ 18.2%)
    // tested individually via separate ring/artifact cases so each sits in 10..=50%.
    let mut q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_DECKS,
        ring_req_mask: 1 << 0,
        ..FlatPreflightQuery::default()
    };
    q.depth_bounds[2] = 2;
    SelfCheckCase {
        name: "decks_ring",
        start_seed: SELF_CHECK_BASE_SEED,
        count: SELF_CHECK_SEEDS,
        max_depth: 1,
        wants_vault: false,
        query: q,
    }
}

fn decks_artifact_wand_cases() -> [SelfCheckCase; 2] {
    let mut art = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_DECKS,
        artifact_req_mask: 1 << 0,
        ..FlatPreflightQuery::default()
    };
    art.depth_bounds[1] = 2;

    let mut wand = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_DECKS,
        wand_req_mask: 1 << 0,
        ..FlatPreflightQuery::default()
    };
    wand.depth_bounds[3] = 2;

    [
        SelfCheckCase {
            name: "decks_artifact",
            start_seed: SELF_CHECK_BASE_SEED,
            count: SELF_CHECK_SEEDS,
            max_depth: 1,
            wants_vault: false,
            query: art,
        },
        SelfCheckCase {
            name: "decks_wand",
            start_seed: SELF_CHECK_BASE_SEED,
            count: SELF_CHECK_SEEDS,
            max_depth: 1,
            wants_vault: false,
            query: wand,
        },
    ]
}

fn feelings_case() -> SelfCheckCase {
    // 4 of 7 non-normal feelings on depth 2 (~28% survival).
    let mut q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_FEELINGS,
        ..FlatPreflightQuery::default()
    };
    let subset_mask = (1_u32 << 1) | (1_u32 << 2) | (1_u32 << 3) | (1_u32 << 4);
    q.floor_feeling_masks[0] = subset_mask << (2 * 8);
    q.depth_bounds[0] = 2;
    SelfCheckCase {
        name: "feelings",
        start_seed: SELF_CHECK_BASE_SEED,
        count: SELF_CHECK_SEEDS,
        max_depth: 2,
        wants_vault: false,
        query: q,
    }
}

fn wandmaker_case(name: &'static str, count: u32) -> SelfCheckCase {
    // Wandmaker CorpseDust (variant 1) by floor 9: ~33.3% survival.
    let q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_WANDMAKER,
        quest_req_packed: 1 | (9 << 2),
        ..FlatPreflightQuery::default()
    };
    SelfCheckCase {
        name,
        start_seed: SELF_CHECK_BASE_SEED,
        count,
        max_depth: 9,
        wants_vault: false,
        query: q,
    }
}

fn blacksmith_case() -> SelfCheckCase {
    // Blacksmith on floor 12 (out of 12..=14): ~33.3% survival.
    let q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_BLACKSMITH,
        quest_req_packed: 12 << 8,
        ..FlatPreflightQuery::default()
    };
    SelfCheckCase {
        name: "blacksmith",
        start_seed: SELF_CHECK_BASE_SEED,
        count: SELF_CHECK_SEEDS,
        max_depth: 12,
        wants_vault: false,
        query: q,
    }
}

fn compact_case(name: &'static str, count: u32) -> SelfCheckCase {
    // Pass 1A trinket_any (~42.6%) + Pass 1B wandmaker CorpseDust (~33.3%) ≈ 14.2%.
    let q = FlatPreflightQuery {
        flags: FlatPreflightQuery::FLAG_CHECK_TRINKETS
            | FlatPreflightQuery::FLAG_TRINKET_MODE_ANY
            | FlatPreflightQuery::FLAG_CHECK_WANDMAKER,
        trinket_offer_mask: (1 << 0) | (1 << 1),
        quest_req_packed: 1 | (9 << 2),
        ..FlatPreflightQuery::default()
    };
    SelfCheckCase {
        name,
        start_seed: SELF_CHECK_BASE_SEED,
        count,
        max_depth: 9,
        wants_vault: false,
        query: q,
    }
}

fn vault_case() -> SelfCheckCase {
    // Vault-24 superset requirement (ring_haste >= +2 in vault_treasure):
    // verifies Pass 2 Vault-24 loot generation & superset matcher in the 10..=50% survival band.
    compile_json_case(
        "vault_superset",
        SELF_CHECK_SEEDS,
        r#"{"requirements":[{"item":"ring_haste","upgrade":{"at_least":2},"source":"vault_treasure"}]}"#,
    )
}

/// Returns the fixed self-check cases for a single pipeline bit (`PIPE_*`).
pub(super) fn cases_for_pipeline(pipe_bit: u8) -> Vec<SelfCheckCase> {
    match pipe_bit {
        PIPE_FAST => {
            let [art, wand] = decks_artifact_wand_cases();
            vec![
                trinket_all_case(),
                trinket_any_case("trinket_any", SELF_CHECK_SEEDS),
                decks_case(),
                art,
                wand,
                feelings_case(),
                trinket_any_case("fast_tail_over_4095", 16_384),
            ]
        }
        PIPE_QUESTS_DIRECT => vec![
            wandmaker_case("wandmaker", SELF_CHECK_SEEDS),
            blacksmith_case(),
            wandmaker_case("quests_direct_tail_over_4095", 16_384),
        ],
        PIPE_QUESTS_COMPACT => vec![
            compact_case("quests_compact", SELF_CHECK_SEEDS),
            compact_case("quests_compact_tail_over_4095", 32_768),
        ],
        PIPE_VAULT => vec![vault_case()],
        _ => Vec::new(),
    }
}

/// Runs the self-check suite for all unchecked pipeline bits in `mask`,
/// comparing every GPU survivor list bit-for-bit against `eval_preflight_batch_cpu`.
pub(super) fn run_pipeline_self_check(
    live: &mut dyn LiveGpuHandle,
    mask: u8,
    should_abort: &dyn Fn() -> bool,
) -> Result<(), SelfCheckError> {
    for bit in [
        PIPE_FAST,
        PIPE_QUESTS_DIRECT,
        PIPE_QUESTS_COMPACT,
        PIPE_VAULT,
    ] {
        if (mask & bit) == 0 {
            continue;
        }
        for case in cases_for_pipeline(bit) {
            if should_abort() {
                return Err(SelfCheckError::Interrupted);
            }
            live.warmup(&case.query).map_err(SelfCheckError::Driver)?;
            let header = case.header();
            let mut gpu = live
                .screen_batch(&header, &case.query)
                .map_err(SelfCheckError::Driver)?;
            if should_abort() {
                return Err(SelfCheckError::Interrupted);
            }
            gpu.sort_unstable();
            let mut cpu = Vec::new();
            let _ = header.eval_preflight_cpu(&case.query, &mut cpu);
            if gpu != cpu {
                return Err(SelfCheckError::Mismatch);
            }
        }
    }
    Ok(())
}
