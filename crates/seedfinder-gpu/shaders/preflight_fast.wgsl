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
const RETRY_LIMIT: u32 = 0xFFFFFFF0u;
const RETRY_POSSIBLE: u32 = 0xFFFEFFF1u;

// Inline 48-bit LCG jump constants `(lo16, mid16, hi16)` for k = 2,3,5,7,71,92.
const JUMP_2_M: vec3<u32> = vec3<u32>(0x0A69u, 0xB460u, 0xBB20u);
const JUMP_2_A: vec3<u32> = vec3<u32>(0xE6BAu, 0x942Du, 0x0040u);
const JUMP_3_M: vec3<u32> = vec3<u32>(0xC4B5u, 0xBD0Au, 0xD498u);
const JUMP_3_A: vec3<u32> = vec3<u32>(0x593Du, 0x544Eu, 0x0AA8u);
const JUMP_5_M: vec3<u32> = vec3<u32>(0xC03Du, 0xFCF9u, 0x6E00u);
const JUMP_5_A: vec3<u32> = vec3<u32>(0xE2BFu, 0x92ACu, 0x5D56u);
const JUMP_7_M: vec3<u32> = vec3<u32>(0x3B05u, 0x7ED2u, 0x37BCu);
const JUMP_7_A: vec3<u32> = vec3<u32>(0x5D11u, 0xD192u, 0x17A0u);
const JUMP_71_M: vec3<u32> = vec3<u32>(0x4805u, 0x817Du, 0x76CEu);
const JUMP_71_A: vec3<u32> = vec3<u32>(0xA451u, 0x8C1Cu, 0x76D6u);
const JUMP_92_M: vec3<u32> = vec3<u32>(0x9771u, 0xB87Bu, 0xDA9Eu);
const JUMP_92_A: vec3<u32> = vec3<u32>(0xB29Cu, 0x4BFDu, 0x3165u);

fn mask_hit_u32(got: u32, want: u32, any_mode: bool) -> bool {
    if (want == 0u) { return true; }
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

// Two-stage 32-bit exact retry detector across all 43 non-power-of-two draws
// before `trinket_seed`. Stage 1 screens out 99.934% of seeds in 32-bit FMA;
// Stage 2 adds exact low-16 carry (wrapping u32 add = exact top 32 bits).
fn trinket_prefix_has_retry(r0: Lcg48) -> bool {
    let lo = r0.x;
    let hi = (r0.z << 16u) | r0.y;
    var largest = 0u;
    for (var i = 0u; i < 43u; i = i + 1u) {
        let e = luts.trinket_retry_jumps[i];
        largest = max(largest, hi * e[0] + lo * e[1] + e[2]);
    }
    if (largest < RETRY_POSSIBLE) { return false; }
    for (var i = 0u; i < 43u; i = i + 1u) {
        let e = luts.trinket_retry_jumps[i];
        let approx = hi * e[0] + lo * e[1] + e[2];
        if (approx >= RETRY_POSSIBLE) {
            let carry = (lo * (e[0] & 0xFFFFu) + e[3]) >> 16u;
            if ((approx + carry) >= RETRY_LIMIT) { return true; }
        }
    }
    return false;
}

// Exact replay of the 70-draw `RunInit` prefix when a bounded draw may retry.
fn advance_prefix_exact(r0: Lcg48) -> Lcg48 {
    var rng = r0;
    for (var g = 0u; g < 3u; g = g + 1u) {
        for (var rem = 12u; rem >= 1u; rem = rem - 1u) { let _v = lcg_next_int_bound(&rng, rem); }
    }
    for (var len = 9u; len >= 2u; len = len - 1u) { let _v = lcg_next_int_bound(&rng, len); }
    for (var len = 10u; len >= 2u; len = len - 1u) { let _v = lcg_next_int_bound(&rng, len); }
    rng = lcg_advance_n(rng, 5u);
    for (var len = 12u; len >= 2u; len = len - 1u) { let _v = lcg_next_int_bound(&rng, len); }
    return lcg_step(rng); // using_first_deck = int_bound(2)
}

fn check_trinkets(trinket_seed: U64LoHi) -> bool {
    let offer_want = params.query.trinket_offer_mask;
    let trans_want = params.query.trinket_transmute_mask;
    if (offer_want == 0u && trans_want == 0u) { return true; }
    let any_mode = (params.query.flags & PREFLIGHT_FLAG_TRINKET_MODE_ANY) != 0u;
    let s0 = lcg_new_scrambled(trinket_seed);
    let s1 = lcg_step(s0);
    let s3 = lcg_step_limbs(s0, JUMP_3_M, JUMP_3_A);
    let s5 = lcg_step_limbs(s0, JUMP_5_M, JUMP_5_A);
    let s7 = lcg_step_limbs(s0, JUMP_7_M, JUMP_7_A);
    let r0 = (lcg_peek_bits24(s1) * 17u) >> 24u;
    let r1 = lcg_peek_bits24(s3) >> 20u;
    let r2 = (lcg_peek_bits24(s5) * 15u) >> 24u;
    let p3 = lcg_peek_bits24(s7) * 14u;
    let r3 = (p3 + select(0u, 8u, p3 >= (8u << 24u))) >> 24u;
    let c0 = r0;
    let c1 = r1 + select(0u, 1u, r1 >= r0);
    let c2a = r2 + select(0u, 1u, r2 >= r1);
    let c2 = c2a + select(0u, 1u, c2a >= r0);
    let c3a = r3 + select(0u, 1u, r3 >= r2);
    let c3b = c3a + select(0u, 1u, c3a >= r1);
    let c3 = c3b + select(0u, 1u, c3b >= r0);
    var got = (1u << c0) | (1u << c1) | (1u << c2) | (1u << c3);
    if (!mask_hit_u32(got, offer_want, any_mode)) { return false; }
    if (trans_want == 0u || mask_hit_u32(got, trans_want, any_mode)) { return true; }
    let lim = min(4u + params.query.trinket_transmute_limit, 17u);
    var avail = 0x1FFFFu & (~got);
    var sum = 13u;
    var cur = s7;
    for (var k = 4u; k < lim; k = k + 1u) {
        cur = lcg_step_limbs(cur, JUMP_2_M, JUMP_2_A);
        let u = lcg_peek_bits24(cur);
        let chosen = draw_unit_mask(&avail, 17u, rn24_u32(u * sum) >> 24u);
        sum = sum - 1u;
        got = got | (1u << chosen);
        if (mask_hit_u32(got, trans_want, any_mode)) { return true; }
    }
    return false;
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

fn check_uniform3_deck(deck_seed: U64LoHi, n_slots: u32, limit: u32, want: u32, is_wand: bool) -> bool {
    if (want == 0u) { return true; }
    if (limit == 0u) { return false; }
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
        if ((got & want) == want) { return true; }
    }
    return (got & want) == want;
}

fn check_feelings_only(seed: U64LoHi, feel_last: u32, feel_override: bool) -> bool {
    var first = 0u;
    for (var d = 1u; d <= feel_last; d = d + 1u) {
        if ((d % 5u) == 0u) { continue; }
        let w = (params.query.floor_feeling_masks[d >> 2u] >> ((d & 3u) * 8u)) & 0xFFu;
        if (w != 0u) { first = d; break; }
    }
    if (first == 0u) { return true; }
    // Caves depends on Prison's enchantment-stone quota, so 6..=14 starts at 6.
    var start = 21u;
    if (first <= 4u) { start = 1u; }
    else if (first <= 14u) { start = 6u; }
    else if (first <= 19u) { start = 16u; }
    var stream = depth_stream_new(seed);
    var lim = limited_for_region(start / 5u);
    for (var depth = start; depth <= feel_last; depth = depth + 1u) {
        if ((depth % 5u) == 0u) { continue; }
        var rng = lcg_new_scrambled(depth_stream_next(&stream, depth));
        limited_roll_for_floor(&lim, depth, &rng);
        let want = (params.query.floor_feeling_masks[depth >> 2u] >> ((depth & 3u) * 8u)) & 0xFFu;
        if (want != 0u) {
            let feeling = roll_feeling_u32(depth, &rng);
            let ovr = feel_override && depth > 1u && feeling == 0u && (want & OVERRIDE_FEELINGS) != 0u;
            if ((want & (1u << feeling)) == 0u && !ovr) { return false; }
        }
    }
    return true;
}

fn eval_seed_fast(seed: U64LoHi) -> bool {
    let qflags = params.query.flags;
    if ((qflags & PREFLIGHT_FLAG_UNSATISFIABLE) != 0u) { return false; }
    let check_tr = (qflags & PREFLIGHT_FLAG_CHECK_TRINKETS) != 0u;
    let active_tr = check_tr
        && (params.query.trinket_offer_mask != 0u || params.query.trinket_transmute_mask != 0u);
    let check_dk = (qflags & PREFLIGHT_FLAG_CHECK_DECKS) != 0u;
    let check_fl = (qflags & PREFLIGHT_FLAG_CHECK_FEELINGS) != 0u;
    let feel_last = select(0u, min(params.query.depth_bounds[0], 24u), check_fl);

    if (active_tr || check_dk) {
        let r0 = lcg_new_scrambled(u64_add_u32(seed, 1u));
        let has_retry = trinket_prefix_has_retry(r0);
        var init_rng = r0;
        if (active_tr) {
            var trinket_seed = vec2<u32>(0u, 0u);
            if (!has_retry) {
                let r71 = lcg_step_limbs(r0, JUMP_71_M, JUMP_71_A);
                let hi = lcg_peek_bits32(r71);
                init_rng = lcg_step(r71);
                let lo = lcg_peek_bits32(init_rng);
                trinket_seed = vec2<u32>(lo, hi - select(0u, 1u, (lo & 0x80000000u) != 0u));
            } else {
                init_rng = advance_prefix_exact(r0);
                trinket_seed = lcg_next_i64(&init_rng);
            }
            if (!check_trinkets(trinket_seed)) { return false; }
            if (check_dk) { init_rng = lcg_advance_n(init_rng, 20u); }
        } else if (!has_retry) {
            init_rng = lcg_step_limbs(r0, JUMP_92_M, JUMP_92_A);
        } else {
            init_rng = lcg_advance_n(advance_prefix_exact(r0), 22u);
        }
        if (check_dk) {
            let wand_seed = lcg_next_i64(&init_rng);
            let ring_seed = lcg_next_i64(&init_rng);
            let art_seed = lcg_next_i64(&init_rng);
            if (!check_artifact_deck(art_seed, params.query.depth_bounds[1], params.query.artifact_req_mask)) { return false; }
            if (!check_uniform3_deck(ring_seed, 12u, min(params.query.depth_bounds[2], 24u), params.query.ring_req_mask, false)) { return false; }
            if (!check_uniform3_deck(wand_seed, 13u, min(params.query.depth_bounds[3], 26u), params.query.wand_req_mask, true)) { return false; }
        }
    }

    if (feel_last > 0u) {
        let feel_override = (qflags & PREFLIGHT_FLAG_FEELINGS_TRINKET_OVERRIDE) != 0u;
        if (!check_feelings_only(seed, feel_last, feel_override)) { return false; }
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
        if (eval_seed_fast(u64_add_u32(params.header.start_seed, gid))) { ok = 1u; }
    }
    wg_flags[lid] = ok;
    workgroupBarrier();
    for (var stride = 1u; stride < 64u; stride = stride << 1u) {
        var add = 0u;
        if (lid >= stride) { add = wg_flags[lid - stride]; }
        workgroupBarrier();
        wg_flags[lid] = wg_flags[lid] + add;
        workgroupBarrier();
    }
    if (lid == 63u) {
        let total = wg_flags[63u];
        if (total > 0u) { wg_base = atomicAdd(&out_buf.count, total); }
    }
    workgroupBarrier();
    if (ok != 0u) { out_buf.items[wg_base + wg_flags[lid] - 1u] = gid; }
}
