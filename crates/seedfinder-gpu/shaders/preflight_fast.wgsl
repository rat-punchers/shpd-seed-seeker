// Pure baseline WGSL 1.0 Stage-A Pass 1A: lightweight `RunInit` + fast
// preflight filters (trinkets, artifact/ring/wand decks, floor feelings) with
// workgroup-aggregated atomic stream compaction.
// Requires `abi_types.wgsl`, `lcg48.wgsl`, `preflight_common.wgsl`
// (no `preflight_rooms.wgsl`, zero thread-local private arrays).

@group(1) @binding(0) var<storage, read> params: PreflightParams;
@group(1) @binding(1) var<storage, read_write> out_buf: CompactionBuf;

var<workgroup> wg_flags: array<u32, 64>;
var<workgroup> wg_base: u32;

const OVERRIDE_FEELINGS: u32 = 0x4Fu; // None|Chasm|Water|Grass|Traps

fn mask_hit_u32(got: u32, want: u32, any_mode: bool) -> bool {
    if (want == 0u) {
        return true;
    }
    return select((got & want) == want, (got & want) != 0u, any_mode);
}

fn draw_unit_mask(avail: ptr<function, u32>, n_slots: u32, q: u32) -> u32 {
    var acc = 0u;
    for (var i = 0u; i < n_slots; i = i + 1u) {
        let bit = 1u << i;
        if (((*avail) & bit) != 0u) {
            acc = acc + 1u;
            if (q < acc) {
                *avail = (*avail) & (~bit);
                return i;
            }
        }
    }
    return 0u;
}

fn check_trinkets(trinket_seed: U64LoHi) -> bool {
    let offer_want = params.query.trinket_offer_mask;
    let trans_want = params.query.trinket_transmute_mask;
    if (offer_want == 0u && trans_want == 0u) { return true; }
    let any_mode = (params.query.flags & PREFLIGHT_FLAG_TRINKET_MODE_ANY) != 0u;
    let lim = select(4u, min(4u + params.query.trinket_transmute_limit, 17u), trans_want != 0u);
    var avail = 0x1FFFFu;
    var sum = 17u;
    var rng = lcg_new_scrambled(trinket_seed);
    var got = 0u;
    for (var k = 0u; k < lim; k = k + 1u) {
        let u = lcg_next_bits24(&rng);
        rng = lcg_step(rng);
        let chosen = draw_unit_mask(&avail, 17u, rn24_u32(u * sum) >> 24u);
        sum = sum - 1u;
        got = got | (1u << chosen);
        if (k == 3u) {
            if (!mask_hit_u32(got, offer_want, any_mode)) { return false; }
            if (trans_want == 0u) { return true; }
        }
    }
    return mask_hit_u32(got, trans_want, any_mode);
}

fn check_artifact_deck(art_seed: U64LoHi, limit: u32, want: u32) -> bool {
    if (want == 0u) { return true; }
    let lim = min(limit, 11u);
    if (lim == 0u) { return false; }
    // 13 deck slots; slots 2 (CloakOfShadows) and 5 (HolyTome) have weight 0.
    var avail = 0x1FDBu;
    var sum = 11u;
    var rng = lcg_new_scrambled(art_seed);
    var got = 0u;
    for (var k = 0u; k < lim; k = k + 1u) {
        let u = lcg_next_bits24(&rng);
        rng = lcg_step(rng);
        let chosen = draw_unit_mask(&avail, 13u, rn24_u32(u * sum) >> 24u);
        sum = sum - 1u;
        let art_bit = chosen - select(0u, 1u, chosen > 2u) - select(0u, 1u, chosen > 5u);
        got = got | (1u << art_bit);
        if ((got & want) == want) { return true; }
    }
    return (got & want) == want;
}

fn check_uniform3_deck(
    deck_seed: U64LoHi,
    n_slots: u32,
    limit: u32,
    want: u32,
    is_wand: bool,
) -> bool {
    if (want == 0u) {
        return true;
    }
    if (limit == 0u) {
        return false;
    }
    // 13 2-bit slot weights initialized to 3 (zero local array).
    var w = 0x03FFFFFFu;
    var sum = n_slots * 3u;
    var rng = lcg_new_scrambled(deck_seed);
    var got = 0u;
    for (var k = 0u; k < limit; k = k + 1u) {
        let u = lcg_next_bits24(&rng);
        rng = lcg_step(rng);
        let q = rn24_u32(u * sum) >> 24u;
        var acc = 0u;
        var chosen = 0u;
        for (var i = 0u; i < n_slots; i = i + 1u) {
            let shift = i * 2u;
            acc = acc + ((w >> shift) & 3u);
            if (q < acc) {
                chosen = i;
                w = w - (1u << shift);
                break;
            }
        }
        sum = sum - 1u;
        // Wand deck slot -> ItemId bit map: (0,3,4,1,6,8,7,2, 5,10,12,9,11).
        let wand_word = select(0x27861430u, 0x000B9CA5u, chosen >= 8u);
        let wand_off = (wand_word >> ((chosen & 7u) * 4u)) & 0xFu;
        let bit_off = select(chosen, wand_off, is_wand);
        got = got | (1u << bit_off);
        if ((got & want) == want) {
            return true;
        }
    }
    return (got & want) == want;
}

fn check_feelings_only(seed: U64LoHi, feel_last: u32, feel_override: bool) -> bool {
    var stream = depth_stream_new(seed);
    var lim = limited_new();
    for (var depth = 1u; depth <= feel_last; depth = depth + 1u) {
        if ((depth % 5u) == 0u) {
            continue;
        }
        var rng = lcg_new_scrambled(depth_stream_next(&stream, depth));
        limited_roll_for_floor(&lim, depth, &rng);
        let feeling = roll_feeling_u32(depth, &rng);
        let want = (params.query.floor_feeling_masks[depth >> 2u] >> ((depth & 3u) * 8u)) & 0xFFu;
        let ovr = feel_override && depth > 1u && feeling == 0u && (want & OVERRIDE_FEELINGS) != 0u;
        if (want != 0u && (want & (1u << feeling)) == 0u && !ovr) {
            return false;
        }
    }
    return true;
}

fn eval_seed_fast(seed: U64LoHi) -> bool {
    let qflags = params.query.flags;
    if ((qflags & PREFLIGHT_FLAG_UNSATISFIABLE) != 0u) {
        return false;
    }

    let check_tr = (qflags & PREFLIGHT_FLAG_CHECK_TRINKETS) != 0u;
    let check_dk = (qflags & PREFLIGHT_FLAG_CHECK_DECKS) != 0u;
    let check_fl = (qflags & PREFLIGHT_FLAG_CHECK_FEELINGS) != 0u;
    let feel_last = select(0u, min(params.query.depth_bounds[0], 24u), check_fl);

    if (check_tr || check_dk) {
        var init_rng = lcg_new_scrambled(u64_add_u32(seed, 1u));
        skip_appearance_groups(&init_rng, 3u);
        skip_shuffle_list(&init_rng, 9u);
        skip_shuffle_list(&init_rng, 10u);
        init_rng = lcg_advance_n(init_rng, 5u);
        skip_shuffle_list(&init_rng, 12u);
        init_rng = lcg_step(init_rng); // using_first_deck = int_bound(2)
        let trinket_seed = lcg_next_i64(&init_rng);
        if (check_tr && !check_trinkets(trinket_seed)) {
            return false;
        }
        if (check_dk) {
            init_rng = lcg_advance_n(init_rng, 20u); // skip WepT1..5 + MisT1..5
            let wand_seed = lcg_next_i64(&init_rng);
            let ring_seed = lcg_next_i64(&init_rng);
            let art_seed = lcg_next_i64(&init_rng);
            if (!check_artifact_deck(art_seed, params.query.depth_bounds[1], params.query.artifact_req_mask)) {
                return false;
            }
            if (!check_uniform3_deck(ring_seed, 12u, min(params.query.depth_bounds[2], 24u), params.query.ring_req_mask, false)) {
                return false;
            }
            if (!check_uniform3_deck(wand_seed, 13u, min(params.query.depth_bounds[3], 26u), params.query.wand_req_mask, true)) {
                return false;
            }
        }
    }

    if (feel_last > 0u) {
        let feel_override = (qflags & PREFLIGHT_FLAG_FEELINGS_TRINKET_OVERRIDE) != 0u;
        if (!check_feelings_only(seed, feel_last, feel_override)) {
            return false;
        }
    }
    return true;
}

@compute @workgroup_size(64)
fn run_init_preflight_fast(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
) {
    let gid = gid3.x;
    let lid = lid3.x;
    var ok = 0u;
    if (gid < params.header.count) {
        if (eval_seed_fast(u64_add_u32(params.header.start_seed, gid))) {
            ok = 1u;
        }
    }
    wg_flags[lid] = ok;
    workgroupBarrier();
    for (var stride = 1u; stride < 64u; stride = stride << 1u) {
        var add = 0u;
        if (lid >= stride) {
            add = wg_flags[lid - stride];
        }
        workgroupBarrier();
        wg_flags[lid] = wg_flags[lid] + add;
        workgroupBarrier();
    }
    if (lid == 63u) {
        let total = wg_flags[63u];
        if (total > 0u) {
            wg_base = atomicAdd(&out_buf.count, total);
        }
    }
    workgroupBarrier();
    if (ok != 0u) {
        out_buf.items[wg_base + wg_flags[lid] - 1u] = gid;
    }
}
