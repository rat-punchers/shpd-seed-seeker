//! Rust `size_of` / `offset_of!` reflection specs for all 13 Pod structs (plus `U64LoHi`).

use core::mem::{offset_of, size_of};

use shpd_seedfinder_core::flat_abi::{
    FlatBuilderGraph, FlatDoor, FlatFloorScratch, FlatGridBuilderJobIn, FlatGridBuilderJobOut,
    FlatMazeJob, FlatPatchJob, FlatPreflightQuery, FlatRoomMeta, FlatRunState, FlatSeedBatchHeader,
    FlatWorldItem, FlatWorldOut,
};

pub type StructSpec = (&'static str, usize, Vec<(&'static str, usize)>);

macro_rules! spec {
    ($ty:ty: $($field:ident),+ $(,)?) => {
        (
            stringify!($ty),
            size_of::<$ty>(),
            vec![$((stringify!($field), offset_of!($ty, $field))),+],
        )
    };
}

/// Returns `(wgsl_name, rust_size, [(field_name, rust_offset)])` for all 13 struct Pods.
pub fn all_struct_specs() -> Vec<StructSpec> {
    vec![
        spec!(FlatSeedBatchHeader: start_seed, count, challenges, max_depth, flags, _pad),
        spec!(
            FlatPreflightQuery: flags, max_depth, challenges, trinket_offer_mask,
            trinket_transmute_mask, trinket_selected_id, trinket_transmute_limit, ring_req_mask,
            artifact_req_mask, wand_req_mask, armor_req_mask, weapon_req_mask, scroll_req_mask,
            potion_req_mask, quest_req_packed, vault_item_mask, vault_tier_min_upg,
            vault_effect_mask, vault_slot_count, floor_req_count, depth_bounds, vault_slot_masks,
            floor_feeling_masks, reserved
        ),
        spec!(
            FlatRunState: dungeon_seed, depth_seed_lcg, challenges, run_flags, trinket_state,
            progress_state, limited_counts, limited_flags, shop_bag_hourglass, shop_bag_savings,
            _pad_drops_shop, run_specials, special_meta, region_secrets, run_secrets, ring_gems,
            _pad_rooms, ghost, wandmaker, blacksmith, imp, _pad_quests, gen_flags, _pad_gen,
            category_probs, cat_seeds, cat_dropped, deck_probs, artifact_dropped_per_depth
        ),
        spec!(
            FlatRoomMeta: bounds, kind_cat_flags, dims_packed, dist_price_nb_conn, aux_index
        ),
        spec!(FlatDoor: x, y, rooms_packed, _pad),
        spec!(
            FlatBuilderGraph: rng_state, depth, room_count, builder_kind, curve_intensity,
            curve_offset, status_flags, rooms, nb_mask, conn_mask, nb_list_u32, conn_list_u32,
            edge_header
        ),
        spec!(
            FlatFloorScratch: width, height, depth, feeling, entrance_cell, exit_cell, floor_flags,
            _pad_hdr, map_u32, empty_rows, passable_rows, solid_rows, open_space_rows, heap_rows,
            mob_rows, trap_rows, destructive_trap_rows, plant_rows, entrance_los_17x17,
            entrance_excl_17x17, bridge_rects, primary_heap_cells, aux_meta, patch_rows_scratch
        ),
        spec!(FlatWorldItem: item_upg_depth, src_eff_flags_grp, scenario_mask),
        spec!(
            FlatWorldOut: seed, item_count, status_flags, feelings_packed, floor_rooms,
            quests_summary, ring_gems, initial_artifact_seed, artifact_dropped_count, _pad_hdr,
            artifact_dropped, items
        ),
        spec!(
            FlatGridBuilderJobIn: rng_in, room_count, entrance_idx, exit_idx, max_width,
            max_height, flags, room_kinds_packed, room_dims_packed
        ),
        spec!(
            FlatGridBuilderJobOut: rng_out, status_flags, placed_count, occ_bitboard, entry_xy,
            failure_count, bounds_packed, conn_masks, conn_list_u32
        ),
        spec!(
            FlatPatchJob: rng_in, rng_out, dims_packed, fill, fill_thresh_24bit, params_status,
            rows
        ),
        spec!(FlatMazeJob: rng_in, rng_out, width, height, status_flags, _pad, cols),
    ]
}
