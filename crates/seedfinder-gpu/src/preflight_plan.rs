//! Stage-A dispatch routing plan, std430 parameter struct, and bind-group
//! layouts shared across the preflight submodules.

use core::mem::size_of;

use bytemuck::{Pod, Zeroable};
use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};

/// Packed 304-byte std430 parameter struct matching `PreflightParams` in
/// `preflight_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct PreflightParams {
    pub(crate) header: FlatSeedBatchHeader,
    pub(crate) query: FlatPreflightQuery,
    pub(crate) pack_flags: u32,
    pub(crate) _pad: [u32; 3],
}

const _: () = assert!(size_of::<PreflightParams>() == 304);

/// Identifies which compaction output buffer holds the final surviving seeds
/// for a Stage-A dispatch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OutputSlot {
    Pass1,
    Quest,
    Vault,
}

/// Pass 1 execution strategy chosen from the active filter flags of a query.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Pass1Mode {
    /// Pass 1A only (`preflight_fast.wgsl` -> `pass1_out`).
    FastOnly,
    /// Pass 1B direct only (`preflight_quests.wgsl` direct -> `pass1_out`).
    QuestsDirect,
    /// Pass 1A (`pass1_out`) -> indirect Pass 1B compact (`quest_out`).
    FastThenQuests,
}

/// Stage-A pipeline bitmask flags identifying which shader pipelines a query
/// executes (used for per-pipeline warmup, crash markers, and self-checks).
pub const PIPE_FAST: u8 = 1 << 0;
pub const PIPE_QUESTS_DIRECT: u8 = 1 << 1;
pub const PIPE_QUESTS_COMPACT: u8 = 1 << 2;
pub const PIPE_VAULT: u8 = 1 << 3;

/// Returns the bitmask of Stage-A pipelines (`PIPE_*`) required to screen
/// `query`, or `0` if `query` is unsatisfiable or has no Stage-A filters.
#[must_use]
pub const fn required_pipeline_mask(query: &FlatPreflightQuery) -> u8 {
    if (query.flags & FlatPreflightQuery::FLAG_UNSATISFIABLE) != 0 || !query.has_active_filters() {
        return 0;
    }
    let plan = DispatchPlan::for_query(query);
    let mut mask = match plan.pass1 {
        Pass1Mode::FastOnly => PIPE_FAST,
        Pass1Mode::QuestsDirect => PIPE_QUESTS_DIRECT,
        Pass1Mode::FastThenQuests => PIPE_FAST | PIPE_QUESTS_COMPACT,
    };
    if plan.run_vault {
        mask |= PIPE_VAULT;
    }
    mask
}

/// Complete Stage-A dispatch plan derived from a [`FlatPreflightQuery`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DispatchPlan {
    pub(crate) pass1: Pass1Mode,
    pub(crate) run_vault: bool,
    pub(crate) final_slot: OutputSlot,
}

/// Returns `true` when `query` activates the Pass 2 Vault-24 superset filter.
pub(crate) const fn query_runs_vault(query: &FlatPreflightQuery) -> bool {
    (query.flags & FlatPreflightQuery::FLAG_CHECK_VAULT_SUPERSET) != 0
        && (query.flags & FlatPreflightQuery::FLAG_TRINKET_SELECTED_KNOWN) != 0
}

/// Returns `true` when `query` activates any Pass 1A fast filter (trinkets,
/// early artifact/ring/wand decks, or floor feelings).
pub(crate) const fn query_has_fast(query: &FlatPreflightQuery) -> bool {
    const FAST_MASK: u32 = FlatPreflightQuery::FLAG_CHECK_TRINKETS
        | FlatPreflightQuery::FLAG_CHECK_DECKS
        | FlatPreflightQuery::FLAG_CHECK_FEELINGS;
    (query.flags & FAST_MASK) != 0
}

/// Returns `true` when `query` requires Pass 1B room-deck / quest scheduling
/// (Wandmaker, Blacksmith, or an active Imp Vault-24 filter).
pub(crate) const fn query_has_quest(query: &FlatPreflightQuery) -> bool {
    const QUEST_MASK: u32 =
        FlatPreflightQuery::FLAG_CHECK_WANDMAKER | FlatPreflightQuery::FLAG_CHECK_BLACKSMITH;
    (query.flags & QUEST_MASK) != 0 || query_runs_vault(query)
}

impl DispatchPlan {
    /// Routes `query` to one of the 4 Stage-A execution modes while skipping
    /// unused shaders and intermediate buffers.
    pub(crate) const fn for_query(query: &FlatPreflightQuery) -> Self {
        let has_fast = query_has_fast(query);
        let has_quest = query_has_quest(query);
        let run_vault = query_runs_vault(query);
        match (has_fast, has_quest) {
            (_, false) => Self {
                pass1: Pass1Mode::FastOnly,
                run_vault: false,
                final_slot: OutputSlot::Pass1,
            },
            (false, true) => Self {
                pass1: Pass1Mode::QuestsDirect,
                run_vault,
                final_slot: if run_vault {
                    OutputSlot::Vault
                } else {
                    OutputSlot::Pass1
                },
            },
            (true, true) => Self {
                pass1: Pass1Mode::FastThenQuests,
                run_vault,
                final_slot: if run_vault {
                    OutputSlot::Vault
                } else {
                    OutputSlot::Quest
                },
            },
        }
    }
}

pub(crate) const fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) struct PreflightLayouts {
    pub(crate) pass1: wgpu::BindGroupLayout,
    pub(crate) quests_compact: wgpu::BindGroupLayout,
    pub(crate) indirect: wgpu::BindGroupLayout,
    pub(crate) pass2: wgpu::BindGroupLayout,
    pub(crate) pack: wgpu::BindGroupLayout,
}

impl PreflightLayouts {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let pass1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-pass1-bgl"),
            entries: &[storage_entry(0, true), storage_entry(1, false)],
        });
        let quests_compact = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-quests-compact-bgl"),
            entries: &[
                storage_entry(0, true),
                storage_entry(1, false),
                storage_entry(2, true),
            ],
        });
        let indirect = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-indirect-bgl"),
            entries: &[storage_entry(0, true), storage_entry(1, false)],
        });
        let pass2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-pass2-bgl"),
            entries: &[
                storage_entry(0, true),
                storage_entry(1, true),
                storage_entry(2, false),
            ],
        });
        let pack = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shpd-stage-a-pack-bgl"),
            entries: &[
                storage_entry(0, true),
                storage_entry(1, true),
                storage_entry(2, false),
            ],
        });
        Self {
            pass1,
            quests_compact,
            indirect,
            pass2,
            pack,
        }
    }
}
