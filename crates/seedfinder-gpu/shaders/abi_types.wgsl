// Pure baseline WGSL 1.0 std430 ABI mirrors of the `shpd_seedfinder_core::flat_abi`
// structs Stage A uses, plus their flag constants and `LutTables`.
//
// Alignment rule (#82 catch #1): every Rust `[T; N]` is mirrored as `array<T, N>`
// (align 4, stride 4); `vec2<u32>` (align 8, size 8) is used ONLY for `U64LoHi`.

alias U64LoHi = vec2<u32>;

// FlatSeedBatchHeader flags
const BATCH_FLAG_GENERATE_VAULT: u32 = 1u << 0u;

// FlatPreflightQuery flags
const PREFLIGHT_FLAG_UNSATISFIABLE: u32 = 1u << 0u;
const PREFLIGHT_FLAG_CHECK_FEELINGS: u32 = 1u << 1u;
const PREFLIGHT_FLAG_CHECK_TRINKETS: u32 = 1u << 2u;
const PREFLIGHT_FLAG_CHECK_VAULT_SUPERSET: u32 = 1u << 3u;
const PREFLIGHT_FLAG_CHECK_WANDMAKER: u32 = 1u << 4u;
const PREFLIGHT_FLAG_CHECK_BLACKSMITH: u32 = 1u << 5u;
const PREFLIGHT_FLAG_CHECK_DECKS: u32 = 1u << 6u;
const PREFLIGHT_FLAG_FEELINGS_TRINKET_OVERRIDE: u32 = 1u << 7u;
const PREFLIGHT_FLAG_TRINKET_SELECTED_KNOWN: u32 = 1u << 8u;
const PREFLIGHT_FLAG_TRINKET_MODE_ANY: u32 = 1u << 9u;

// Batch header describing a contiguous seed range (32 B).
struct FlatSeedBatchHeader {
    start_seed: U64LoHi,
    count: u32,
    challenges: u32,
    max_depth: u32,
    flags: u32,
    _pad: array<u32, 2>,
}

// Pre-compiled query bitmasks for Stage-A preflight pruning (256 B).
struct FlatPreflightQuery {
    flags: u32,
    max_depth: u32,
    challenges: u32,
    trinket_offer_mask: u32,
    trinket_transmute_mask: u32,
    trinket_selected_id: u32,
    trinket_transmute_limit: u32,
    ring_req_mask: u32,
    artifact_req_mask: u32,
    wand_req_mask: u32,
    armor_req_mask: u32,
    weapon_req_mask: array<u32, 2>,
    scroll_req_mask: u32,
    potion_req_mask: u32,
    quest_req_packed: u32,
    vault_item_mask: array<u32, 4>,
    vault_tier_min_upg: array<u32, 4>,
    vault_effect_mask: array<u32, 2>,
    vault_slot_count: u32,
    floor_req_count: u32,
    depth_bounds: array<u32, 4>,
    vault_slot_masks: array<array<u32, 4>, 4>,
    floor_feeling_masks: array<u32, 8>,
    reserved: array<u32, 8>,
}

// Complete cross-floor persistent run state (1,312 B).
struct FlatRunState {
    dungeon_seed: U64LoHi,
    depth_seed_lcg: U64LoHi,
    challenges: u32,
    run_flags: u32,
    trinket_state: u32,
    progress_state: u32,
    limited_counts: u32,
    limited_flags: u32,
    shop_bag_hourglass: u32,
    shop_bag_savings: array<i32, 4>,
    _pad_drops_shop: u32,
    run_specials: array<u32, 5>,
    special_meta: u32,
    region_secrets: array<u32, 2>,
    run_secrets: array<u32, 3>,
    ring_gems: array<u32, 3>,
    _pad_rooms: array<u32, 2>,
    ghost: array<u32, 6>,
    wandmaker: array<u32, 6>,
    blacksmith: array<u32, 12>,
    imp: array<u32, 14>,
    _pad_quests: array<u32, 2>,
    gen_flags: u32,
    _pad_gen: array<u32, 3>,
    category_probs: array<f32, 24>,
    cat_seeds: array<U64LoHi, 20>,
    cat_dropped: array<u32, 20>,
    deck_probs: array<f32, 160>,
    artifact_dropped_per_depth: array<u32, 8>,
}

// Single-source-of-truth 16B-padded read-only LUT blob uploaded once via GpuLutBuffers (11,056 B).
struct LutTables {
    jump_pow2: array<array<u32, 4>, 48>,
    jump_32: array<array<u32, 4>, 32>,
    depth_pair_jump: array<array<u32, 4>, 64>,
    fast_rem31: array<array<u32, 4>, 65>,
    grid_dist_thresh_24bit: array<u32, 516>,
    high_grass_thresh_24bit: array<u32, 12>,
    df64_tan: array<array<f32, 2>, 66>,
    df64_atan: array<array<f32, 2>, 66>,
    terrain_flags: array<u32, 40>,
    standard_room_thresh_24bit: array<array<u32, 16>, 7>,
    standard_room_class_map: array<array<u32, 4>, 7>,
    connection_thresh_24bit: array<array<u32, 8>, 6>,
    entrance_exit_thresh_24bit: array<array<u32, 4>, 2>,
    tier_thresh_24bit: array<array<u32, 8>, 5>,
    room_count_thresh_24bit: array<array<u32, 4>, 6>,
    trap_tables_packed: array<u32, 76>,
    trap_thresh_24bit: array<u32, 76>,
    standard_min_w_packed: array<u32, 44>,
    endpoint_min_w_packed: array<u32, 44>,
    room_limits_packed: array<u32, 128>,
    room_flags: array<u32, 128>,
    default_category_probs: array<f32, 24>,
    first_category_probs: array<f32, 24>,
    second_category_probs: array<f32, 24>,
    primary_deck_probs: array<f32, 160>,
    potion_alt_probs: array<f32, 12>,
    potion_total_probs: array<f32, 12>,
    deck_offset: array<u32, 20>,
    deck_len: array<u32, 20>,
    cat_to_deck_slot: array<u32, 24>,
    deck_slot_to_cat: array<u32, 20>,
}

@group(0) @binding(0) var<storage, read> luts: LutTables;
