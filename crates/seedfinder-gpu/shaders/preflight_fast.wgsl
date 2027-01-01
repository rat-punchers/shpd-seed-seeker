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

// 4-step branchless binary search for the 0-indexed `q`-th set bit in bits `0..16`.
fn select_bit_16(m: u32, q_in: u32) -> u32 {
    var rem = m;
    var q = q_in;
    var idx = 0u;
    var c = countOneBits(rem & 0xFFu);
    var take = q >= c;
    q = q - select(0u, c, take);
    idx = idx + select(0u, 8u, take);
    rem = select(rem, rem >> 8u, take);
    c = countOneBits(rem & 0xFu);
    take = q >= c;
    q = q - select(0u, c, take);
    idx = idx + select(0u, 4u, take);
    rem = select(rem, rem >> 4u, take);
    c = countOneBits(rem & 0x3u);
    take = q >= c;
    q = q - select(0u, c, take);
    idx = idx + select(0u, 2u, take);
    rem = select(rem, rem >> 2u, take);
    return idx + select(0u, 1u, q >= (rem & 1u));
}

// 5-step branchless binary search (16, 8, 4, 2, 1) over a 17-bit mask.
fn draw_unit_mask_17(avail: ptr<function, u32>, q_in: u32) -> u32 {
    let m = *avail;
    let c16 = countOneBits(m & 0xFFFFu);
    let idx = select(select_bit_16(m, q_in), 16u, q_in >= c16);
    *avail = m & (~(1u << idx));
    return idx;
}

fn check_trinkets(trinket_seed: U64LoHi) -> bool {
    let offer_want = params.query.trinket_offer_mask;
    let trans_want = params.query.trinket_transmute_mask;
    if (offer_want == 0u && trans_want == 0u) { return true; }
    let any_mode = (params.query.flags & PREFLIGHT_FLAG_TRINKET_MODE_ANY) != 0u;
    let lim = select(4u, min(4u + params.query.trinket_transmute_limit, 17u), trans_want != 0u);
    var rng = lcg_step(lcg_new_scrambled(trinket_seed));
    if (lim == 4u) {
        let d0 = (lcg_peek_bits24(rng) * 17u) >> 24u;
        rng = lcg_step_limbs(rng, LCG_JUMP2_M, LCG_JUMP2_A);
        let d1 = lcg_peek_bits24(rng) >> 20u;
        rng = lcg_step_limbs(rng, LCG_JUMP2_M, LCG_JUMP2_A);
        let d2 = (lcg_peek_bits24(rng) * 15u) >> 24u;
        rng = lcg_step_limbs(rng, LCG_JUMP2_M, LCG_JUMP2_A);
        let d3 = rn24_u32(lcg_peek_bits24(rng) * 14u) >> 24u;
        let c0 = d0;
        let c1 = d1 + select(0u, 1u, d1 >= d0);
        var c2 = d2 + select(0u, 1u, d2 >= d1);
        c2 = c2 + select(0u, 1u, c2 >= d0);
        var c3 = d3 + select(0u, 1u, d3 >= d2);
        c3 = c3 + select(0u, 1u, c3 >= d1);
        c3 = c3 + select(0u, 1u, c3 >= d0);
        let got = (1u << c0) | (1u << c1) | (1u << c2) | (1u << c3);
        return mask_hit_u32(got, offer_want, any_mode) && mask_hit_u32(got, trans_want, any_mode);
    }
    var avail = 0x1FFFFu;
    var sum = 17u;
    var got = 0u;
    for (var k = 0u; k < lim; k = k + 1u) {
        let u = lcg_peek_bits24(rng);
        let chosen = draw_unit_mask_17(&avail, rn24_u32(u * sum) >> 24u);
        sum = sum - 1u;
        got = got | (1u << chosen);
        if (k == 3u && !mask_hit_u32(got, offer_want, any_mode)) {
            return false;
        }
        if (k + 1u < lim) {
            rng = lcg_step_limbs(rng, LCG_JUMP2_M, LCG_JUMP2_A);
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
    var rng = lcg_step(lcg_new_scrambled(art_seed));
    var got = 0u;
    for (var k = 0u; k < lim; k = k + 1u) {
        let u = lcg_peek_bits24(rng);
        let chosen = select_bit_16(avail, rn24_u32(u * sum) >> 24u);
        avail = avail & (~(1u << chosen));
        sum = sum - 1u;
        let art_bit = chosen - select(0u, 1u, chosen > 2u) - select(0u, 1u, chosen > 5u);
        got = got | (1u << art_bit);
        if ((got & want) == want) { return true; }
        if (k + 1u < lim) {
            rng = lcg_step_limbs(rng, LCG_JUMP2_M, LCG_JUMP2_A);
        }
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
    if (want == 0u) { return true; }
    if (limit == 0u) { return false; }
    // 13 2-bit slot weights initialized to 3 (zero local array).
    var w = 0x03FFFFFFu;
    var sum = n_slots * 3u;
    var rng = lcg_step(lcg_new_scrambled(deck_seed));
    var got = 0u;
    for (var k = 0u; k < limit; k = k + 1u) {
        let u = lcg_peek_bits24(rng);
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
        if ((got & want) == want) { return true; }
        if (k + 1u < limit) {
            rng = lcg_step_limbs(rng, LCG_JUMP2_M, LCG_JUMP2_A);
        }
    }
    return (got & want) == want;
}

fn feel_start_from_masks() -> u32 {
    let m0 = params.query.floor_feeling_masks[0];
    let m1 = params.query.floor_feeling_masks[1];
    if (((m0 >> 8u) | (m1 & 0xFFu)) != 0u) {
        return 1u;
    }
    let m2 = params.query.floor_feeling_masks[2];
    let m3 = params.query.floor_feeling_masks[3];
    if (((m1 >> 16u) | (m2 & 0xFF00FFFFu) | (m3 & 0x00FFFFFFu)) != 0u) {
        return 6u;
    }
    if (params.query.floor_feeling_masks[4] != 0u) {
        return 16u;
    }
    return 21u;
}

fn check_feelings_only(seed: U64LoHi, feel_last: u32, feel_override: bool) -> bool {
    let start = feel_start_from_masks();
    let region = start / 5u;
    let lflags = select(0u, 1u, region >= 3u) | select(0u, 6u, region > 0u);
    var stream = depth_stream_new(seed);
    var lim = LimitedState(2u * region, 3u * region, region, 0u, lflags);
    for (var depth = start; depth <= feel_last; depth = depth + 1u) {
        if ((depth % 5u) == 0u) {
            continue;
        }
        var rng = lcg_new_scrambled(depth_stream_next(&stream, depth));
        limited_roll_for_floor(&lim, depth, &rng);
        let want = (params.query.floor_feeling_masks[depth >> 2u] >> ((depth & 3u) * 8u)) & 0xFFu;
        if (want != 0u) {
            let feeling = roll_feeling_u32(depth, &rng);
            let ovr = feel_override && depth > 1u && feeling == 0u && (want & OVERRIDE_FEELINGS) != 0u;
            if ((want & (1u << feeling)) == 0u && !ovr) {
                return false;
            }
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
    let feel_override = (qflags & PREFLIGHT_FLAG_FEELINGS_TRINKET_OVERRIDE) != 0u;
    let feel_first = (qflags & PREFLIGHT_FLAG_FEELINGS_FIRST) != 0u;

    if (feel_first && feel_last > 0u && !check_feelings_only(seed, feel_last, feel_override)) {
        return false;
    }

    if (check_tr || check_dk) {
        var init_rng = lcg_new_scrambled(u64_add_u32(seed, 1u));
        skip_to_trinket_seed(&init_rng);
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

    if (!feel_first && feel_last > 0u && !check_feelings_only(seed, feel_last, feel_override)) {
        return false;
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
