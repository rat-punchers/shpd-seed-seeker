//! Fixed per-pipeline self-check reference queries.
//!
//! Each pipeline is checked once per process over 4,096 fixed seeds against
//! `eval_preflight_batch_cpu`, covering every filter family and both trinket
//! modes (`all` and `any`) with 10–50% survival rates, plus one larger batch
//! with > 4,095 survivors to verify the second staging readback copy.

use shpd_seedfinder_core::catalog::ItemId as I;
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery as Q, FlatSeedBatchHeader};
use shpd_seedfinder_gpu::{
    GpuPreflightPipeline, PIPE_FAST, PIPE_QUESTS_COMPACT, PIPE_QUESTS_DIRECT, PIPE_VAULT,
};

#[cfg(test)]
#[path = "self_check_tests.rs"]
mod tests;

/// Number of fixed seeds for standard per-pipeline self-checks.
pub const SELF_CHECK_SEEDS: u32 = 4_096;
/// Number of fixed seeds for the > 4,095-survivor second-readback check.
pub const TAIL_CHECK_SEEDS: u32 = 8_192;

/// Independent Stage-A shader pipeline check buckets.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PipelineCheck {
    Fast,
    TailReadback,
    QuestsDirect,
    QuestsCompact,
    Vault,
}

/// One deterministic GPU-vs-CPU parity reference case.
#[derive(Clone, Copy, Debug)]
pub struct SelfCheckCase {
    pub name: &'static str,
    pub header: FlatSeedBatchHeader,
    pub query: Q,
}

fn hdr(start: u64, count: u32, vault: bool) -> FlatSeedBatchHeader {
    FlatSeedBatchHeader::new(start, count, 0, 24, vault)
}

fn qf(flags: u32) -> Q {
    Q {
        flags,
        ..Q::default()
    }
}

fn slot(upg: u8, refill: u8, max_d: u8, sf: u8) -> u32 {
    u32::from_le_bytes([(upg & 0x0F) | ((refill & 0x0F) << 4), max_d, sf, 0])
}

fn item_mask(ids: &[I]) -> [u32; 4] {
    ids.iter().fold([0_u32; 4], |mut m, &id| {
        m[id as usize / 32] |= 1_u32 << (id as usize % 32);
        m
    })
}

fn feeling_mask(entries: &[(usize, u8)]) -> [u32; 8] {
    entries.iter().fold([0_u32; 8], |mut m, &(depth, bits)| {
        m[depth / 4] |= u32::from(bits) << ((depth % 4) * 8);
        m
    })
}

/// Returns the pipeline check buckets required before trusting `query`.
#[must_use]
pub fn required_checks(query: &Q) -> Vec<PipelineCheck> {
    let mask = GpuPreflightPipeline::required_pipeline_mask(query);
    let mut out = vec![PipelineCheck::TailReadback];
    for (pipe, check) in [
        (PIPE_FAST, PipelineCheck::Fast),
        (PIPE_QUESTS_DIRECT, PipelineCheck::QuestsDirect),
        (PIPE_QUESTS_COMPACT, PipelineCheck::QuestsCompact),
        (PIPE_VAULT, PipelineCheck::Vault),
    ] {
        if (mask & pipe) != 0 {
            out.push(check);
        }
    }
    out
}

/// Returns the fixed reference cases for one [`PipelineCheck`] bucket.
#[must_use]
pub fn cases_for(check: PipelineCheck) -> Vec<SelfCheckCase> {
    match check {
        PipelineCheck::Fast => fast_cases(),
        PipelineCheck::TailReadback => vec![tail_readback_case()],
        PipelineCheck::QuestsDirect => vec![quests_direct_case()],
        PipelineCheck::QuestsCompact => vec![quests_compact_case()],
        PipelineCheck::Vault => vec![vault_case()],
    }
}

/// Computes the authoritative ascending CPU survivor list for `case`.
#[must_use]
pub fn eval_case_cpu(case: &SelfCheckCase) -> Vec<u32> {
    let mut survivors = Vec::new();
    let _ = case.header.eval_preflight_cpu(&case.query, &mut survivors);
    survivors
}

fn fast_cases() -> Vec<SelfCheckCase> {
    // 1. Trinkets ALL mode (offer 1 trinket -> ~17.6%).
    let mut tr_all = qf(Q::FLAG_CHECK_TRINKETS);
    tr_all.trinket_offer_mask = 1 << 0;

    // 2. Trinkets ANY mode (any of 2 offered + any of 2 within 2 transmutes -> ~19%).
    let mut tr_any = qf(Q::FLAG_CHECK_TRINKETS | Q::FLAG_TRINKET_MODE_ANY);
    tr_any.trinket_offer_mask = (1 << 1) | (1 << 2);
    tr_any.trinket_transmute_mask = (1 << 5) | (1 << 6);
    tr_any.trinket_transmute_limit = 2;

    // 3. Early decks: artifact + ring + wand (~29%).
    let mut decks = qf(Q::FLAG_CHECK_DECKS);
    decks.artifact_req_mask = 1 << 0;
    decks.ring_req_mask = 1 << 0;
    decks.wand_req_mask = 1 << 0;
    decks.depth_bounds = [0, 7, 8, 9];

    // 4. Floor feelings strict (depth 2 in Chasm|Water|Grass|Dark -> ~35%).
    let mut feel = qf(Q::FLAG_CHECK_FEELINGS);
    feel.floor_feeling_masks = feeling_mask(&[(2, 0x1E)]);
    feel.depth_bounds[0] = 4;

    // 5. Floor feelings with trinket override across 4 depths (~35%).
    let mut feel_ovr = qf(Q::FLAG_CHECK_FEELINGS | Q::FLAG_FEELINGS_TRINKET_OVERRIDE);
    feel_ovr.floor_feeling_masks = feeling_mask(&[(2, 0x3A), (3, 0x3A), (4, 0x3A), (6, 0x3A)]);
    feel_ovr.depth_bounds[0] = 6;

    vec![
        SelfCheckCase {
            name: "fast_trinkets_all",
            header: hdr(1_000, SELF_CHECK_SEEDS, false),
            query: tr_all,
        },
        SelfCheckCase {
            name: "fast_trinkets_any",
            header: hdr(10_000, SELF_CHECK_SEEDS, false),
            query: tr_any,
        },
        SelfCheckCase {
            name: "fast_decks",
            header: hdr(20_000, SELF_CHECK_SEEDS, false),
            query: decks,
        },
        SelfCheckCase {
            name: "fast_feelings",
            header: hdr(30_000, SELF_CHECK_SEEDS, false),
            query: feel,
        },
        SelfCheckCase {
            name: "fast_feelings_override",
            header: hdr(40_000, SELF_CHECK_SEEDS, false),
            query: feel_ovr,
        },
    ]
}

fn tail_readback_case() -> SelfCheckCase {
    // 4 offered trinkets ANY mode -> ~57.9% of 8,192 (~4,740 > 4,095 survivors).
    let mut q = qf(Q::FLAG_CHECK_TRINKETS | Q::FLAG_TRINKET_MODE_ANY);
    q.trinket_offer_mask = 0x0F;
    SelfCheckCase {
        name: "tail_over_4095",
        header: hdr(50_000, TAIL_CHECK_SEEDS, false),
        query: q,
    }
}

fn quests_direct_case() -> SelfCheckCase {
    // Wandmaker variant 1 by depth 9 + Blacksmith by depth 13 (~22%).
    let mut q = qf(Q::FLAG_CHECK_WANDMAKER | Q::FLAG_CHECK_BLACKSMITH);
    q.quest_req_packed = 1 | (9 << 2) | (13 << 8);
    SelfCheckCase {
        name: "quests_direct",
        header: hdr(60_000, SELF_CHECK_SEEDS, false),
        query: q,
    }
}

fn quests_compact_case() -> SelfCheckCase {
    // Pass 1A (~58% ANY trinket) -> indirect -> Pass 1B compact (~33% Wandmaker) => ~19%.
    let mut q = qf(Q::FLAG_CHECK_TRINKETS | Q::FLAG_TRINKET_MODE_ANY | Q::FLAG_CHECK_WANDMAKER);
    q.trinket_offer_mask = 0x0F;
    q.quest_req_packed = 2 | (9 << 2);
    SelfCheckCase {
        name: "quests_compact",
        header: hdr(70_000, SELF_CHECK_SEEDS, false),
        query: q,
    }
}

fn vault_case() -> SelfCheckCase {
    // Pass 1B direct -> indirect -> Pass 2 Vault-24 superset (~20-40%).
    let mut q = qf(Q::FLAG_CHECK_VAULT_SUPERSET | Q::FLAG_TRINKET_SELECTED_KNOWN);
    q.trinket_selected_id = 1; // ParchmentScrap
    q.vault_slot_count = 1;
    q.vault_slot_masks[0] = item_mask(&[I::Greataxe, I::Glaive, I::PlateArmor]);
    q.vault_tier_min_upg[0] = slot(3, 0, 19, 1);
    q.vault_effect_mask[0] = 0x1_FFFF;
    SelfCheckCase {
        name: "vault_superset",
        header: hdr(80_000, SELF_CHECK_SEEDS, true),
        query: q,
    }
}
