//! Deterministic seed-search primitives for Shattered Pixel Dungeon v3.3.x.
//!
//! The compatibility boundary is intentionally explicit: all random generation
//! must flow through [`rng`] so Java parity can be tested independently from
//! higher-level dungeon generation.

pub mod artifacts;
pub mod auto_trinkets;
pub mod batch;
mod bit_rows;
mod boss_floor;
pub mod builder;
#[cfg(target_arch = "aarch64")]
mod builder_neighbours_neon;
#[cfg(target_arch = "x86_64")]
mod builder_neighbours_x86;
mod builder_simd;
#[cfg(target_arch = "x86_64")]
mod builder_simd_avx2;
#[cfg(target_arch = "aarch64")]
mod builder_simd_neon;
#[cfg(target_arch = "x86_64")]
mod builder_simd_x86;
mod builder_soa;
mod builder_sort;
pub mod catalog;
pub mod caves_floor;
pub mod caves_mobs;
pub mod caves_rooms;
pub mod challenges;
pub mod city_boss_shop;
pub mod city_floor;
pub mod city_mobs;
pub mod city_rooms;
pub mod deep_link;
pub mod editor;
#[cfg(feature = "json-query")]
pub mod engine_info;
mod entrance_guard;
pub mod equipment;
pub mod feasibility;
pub mod flat_abi;
#[cfg(test)]
mod flat_abi_tests;
pub mod flat_engine;
pub mod flat_gpu_luts;
pub mod flat_preflight_compile;
#[cfg(test)]
mod flat_preflight_compile_tests;
pub mod flat_scratch;
pub mod flat_tables;
pub mod floor_filters;
pub mod generator;
pub mod geometry;
pub mod grid_builder;
pub mod halls_floor;
pub mod halls_mobs;
pub mod halls_rooms;
pub mod item_mappings;
pub mod java_math;
mod journal;
#[cfg(feature = "json-query")]
pub mod json_query;
pub mod level;
pub mod level_flags;
pub mod level_map;
pub mod level_prelude;
pub mod main_world;
mod maze;
mod maze_tail;
#[cfg(target_arch = "x86_64")]
mod maze_tail_avx2;
#[cfg(target_arch = "x86_64")]
mod maze_tail_avx512;
mod maze_tail_masks;
#[cfg(target_arch = "x86_64")]
mod maze_tail_x86;
pub mod mining_floor;
pub mod mobs;
pub mod model;
#[cfg(test)]
mod oracle_fixture_tests;
pub mod painter;
#[cfg(target_arch = "aarch64")]
mod patch_cluster_neon;
#[cfg(target_arch = "x86_64")]
mod patch_cluster_x86;
mod patch_connect;
#[cfg(target_arch = "aarch64")]
mod patch_connect_neon;
#[cfg(target_arch = "x86_64")]
mod patch_connect_x86;
mod patch_fill;
#[cfg(target_arch = "x86_64")]
mod patch_fill_avx2;
#[cfg(target_arch = "x86_64")]
mod patch_fill_x86;
#[cfg(target_arch = "x86_64")]
mod patch_simd;
pub mod prison_floor;
pub mod prison_mobs;
pub mod prison_rooms;
pub mod probability;
pub mod probability_tables;
pub mod query;
pub mod quest_rooms;
pub mod quests;
pub mod regular_items;
pub mod regular_level;
pub mod regular_placement;
#[cfg(feature = "json-query")]
pub mod report;
#[cfg(feature = "json-query")]
pub mod results_export;
pub mod rng;
pub mod room;
pub mod room_decks;
pub mod run;
#[cfg(feature = "json-query")]
mod scout_request;
pub mod search;
pub mod secret_rooms;
pub mod seed;
pub mod sewer_floor;
pub mod sewer_mob_placement;
pub mod sewer_rooms;
pub mod shop;
pub mod special_consumable;
pub mod special_equipment;
pub mod special_forced;
mod trap_pool;
pub mod trinkets;

#[cfg(test)]
mod vault_debug;
pub mod vault_floor;
pub mod vault_loot;
pub mod vault_mobs;
pub mod vault_paint;
pub mod vault_rooms;
pub mod vault_sentries;
pub mod wire;

/// Upstream generation line this engine targets.
pub const SHPD_VERSION: &str = "4.0.4";

/// Upstream source commit tagged `v4.0.4`. The matching official release
/// JAR and its SHA-256 digest are pinned separately in `tooling/oracle-4.0`.
pub const SHPD_COMMIT: &str = "2c0f83b57a248008c7db2c54f41c8f2a39c03475";
