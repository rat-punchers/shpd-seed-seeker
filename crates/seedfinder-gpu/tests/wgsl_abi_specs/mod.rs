//! Rust `size_of` / `offset_of!` reflection specs for the Pod structs shared with WGSL.

use core::mem::{offset_of, size_of};

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};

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

/// Returns `(wgsl_name, rust_size, [(field_name, rust_offset)])` for every shared struct.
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
    ]
}
