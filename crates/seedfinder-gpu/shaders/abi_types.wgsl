// Pure baseline WGSL 1.0 std430 ABI mirrors of `shpd_seedfinder_core::flat_abi`
// and `flat_abi_jobs`, plus per-struct status/flag constants and `LutTables`.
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

// FlatBuilderGraph status_flags and builder_kind (#82 catch #2: 0 = OK)
const GRAPH_STATUS_OK: u32 = 0u;
const GRAPH_STATUS_BUILD_FAILED: u32 = 1u << 0u;
const GRAPH_STATUS_NEEDS_CPU_FALLBACK: u32 = 1u << 1u;
const BUILDER_KIND_LOOP: u32 = 0u;
const BUILDER_KIND_FIGURE_EIGHT: u32 = 1u;

// FlatGridBuilderJobOut status_flags (#82 catch #2: bit 0 = OK)
const GRID_STATUS_OK: u32 = 1u << 0u;
const GRID_STATUS_FALLBACK: u32 = 1u << 1u;

// FlatPatchJob params_status bits (#82 catch #2)
const PATCH_FLAG_FORCE_FILL: u32 = 1u << 8u;
const PATCH_FLAG_CHECK_CONNECTED: u32 = 1u << 9u;
const PATCH_FLAG_CLEAN_DIAGONALS: u32 = 1u << 10u;
const PATCH_FLAG_APPLY_CLEAR_MASK: u32 = 1u << 11u;
const PATCH_STATUS_OK: u32 = 1u << 16u;
const PATCH_STATUS_CONNECTED: u32 = 1u << 17u;
const PATCH_STATUS_FALLBACK: u32 = 1u << 18u;

// FlatMazeJob status_flags (#82 catch #2)
const MAZE_FLAG_PREINIT: u32 = 1u << 0u;
const MAZE_STATUS_OK: u32 = 1u << 16u;
const MAZE_STATUS_FALLBACK: u32 = 1u << 17u;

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

// Fixed-size room metadata inside FlatBuilderGraph (32 B).
struct FlatRoomMeta {
    bounds: array<i32, 4>,
    kind_cat_flags: u32,
    dims_packed: u32,
    dist_price_nb_conn: u32,
    aux_index: u32,
}

// Single-copy shared door edge record (16 B).
struct FlatDoor {
    x: i32,
    y: i32,
    rooms_packed: u32,
    _pad: u32,
}

// Regular-level builder graph handoff (3,888 B).
struct FlatBuilderGraph {
    rng_state: U64LoHi,
    depth: u32,
    room_count: u32,
    builder_kind: u32,
    curve_intensity: f32,
    curve_offset: f32,
    status_flags: u32,
    rooms: array<FlatRoomMeta, 48>,
    nb_mask: array<U64LoHi, 48>,
    conn_mask: array<U64LoHi, 48>,
    nb_list_u32: array<array<u32, 4>, 48>,
    conn_list_u32: array<array<u32, 4>, 48>,
    edge_header: array<u32, 4>,
}

// Complete per-floor flat scratchpad (9,408 B).
struct FlatFloorScratch {
    width: i32,
    height: i32,
    depth: u32,
    feeling: u32,
    entrance_cell: u32,
    exit_cell: u32,
    floor_flags: u32,
    _pad_hdr: u32,
    map_u32: array<u32, 1024>,
    empty_rows: array<U64LoHi, 64>,
    passable_rows: array<U64LoHi, 64>,
    solid_rows: array<U64LoHi, 64>,
    open_space_rows: array<U64LoHi, 64>,
    heap_rows: array<U64LoHi, 64>,
    mob_rows: array<U64LoHi, 64>,
    trap_rows: array<U64LoHi, 64>,
    destructive_trap_rows: array<U64LoHi, 64>,
    plant_rows: array<U64LoHi, 64>,
    entrance_los_17x17: array<u32, 20>,
    entrance_excl_17x17: array<u32, 20>,
    bridge_rects: array<array<i32, 4>, 8>,
    primary_heap_cells: array<u32, 16>,
    aux_meta: array<u32, 16>,
    patch_rows_scratch: array<U64LoHi, 32>,
}

// Compact world-item output record (16 B).
struct FlatWorldItem {
    item_upg_depth: u32,
    src_eff_flags_grp: u32,
    scenario_mask: U64LoHi,
}

// Complete searchable world output buffer (4,544 B).
struct FlatWorldOut {
    seed: U64LoHi,
    item_count: u32,
    status_flags: u32,
    feelings_packed: array<u32, 8>,
    floor_rooms: array<array<u32, 4>, 20>,
    quests_summary: array<u32, 4>,
    ring_gems: array<u32, 4>,
    initial_artifact_seed: U64LoHi,
    artifact_dropped_count: u32,
    _pad_hdr: u32,
    artifact_dropped: array<u32, 8>,
    items: array<FlatWorldItem, 256>,
}

// Stage-B Imp Vault GridBuilder job input (128 B).
struct FlatGridBuilderJobIn {
    rng_in: U64LoHi,
    room_count: u32,
    entrance_idx: u32,
    exit_idx: u32,
    max_width: i32,
    max_height: i32,
    flags: u32,
    room_kinds_packed: array<u32, 8>,
    room_dims_packed: array<u32, 16>,
}

// Stage-B Imp Vault GridBuilder job output (512 B).
struct FlatGridBuilderJobOut {
    rng_out: U64LoHi,
    status_flags: u32,
    placed_count: u32,
    occ_bitboard: U64LoHi,
    entry_xy: u32,
    failure_count: u32,
    bounds_packed: array<array<u32, 2>, 24>,
    conn_masks: array<u32, 24>,
    conn_list_u32: array<array<u32, 2>, 24>,
}

// Stage-B Patch::generate cellular-automata job descriptor (544 B).
struct FlatPatchJob {
    rng_in: U64LoHi,
    rng_out: U64LoHi,
    dims_packed: u32,
    fill: f32,
    fill_thresh_24bit: u32,
    params_status: u32,
    rows: array<U64LoHi, 64>,
}

// Stage-B Maze::getEmpty job descriptor (256 B).
struct FlatMazeJob {
    rng_in: U64LoHi,
    rng_out: U64LoHi,
    width: i32,
    height: i32,
    status_flags: u32,
    _pad: u32,
    cols: array<U64LoHi, 28>,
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
