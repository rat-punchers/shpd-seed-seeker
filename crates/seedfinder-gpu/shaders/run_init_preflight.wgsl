// Pure baseline WGSL 1.0 Stage-A Pass 1: `RunInit` + `SeedPreflight`
// (trinkets, artifact/ring/wand decks, feelings, Wandmaker/Blacksmith/Imp
// quest scheduling) with workgroup-aggregated atomic stream compaction.
// Requires `abi_types.wgsl`, `lcg48.wgsl`, `preflight_common.wgsl`, `preflight_rooms.wgsl`.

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
    var art_bit = array<u32, 13>(0u, 1u, 31u, 2u, 3u, 31u, 4u, 5u, 6u, 7u, 8u, 9u, 10u);
    var avail = 0x1FDBu;
    var sum = 11u;
    var rng = lcg_new_scrambled(art_seed);
    var got = 0u;
    for (var k = 0u; k < lim; k = k + 1u) {
        let u = lcg_next_bits24(&rng);
        rng = lcg_step(rng);
        let chosen = draw_unit_mask(&avail, 13u, rn24_u32(u * sum) >> 24u);
        sum = sum - 1u;
        got = got | (1u << art_bit[chosen]);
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
    var wand_bit = array<u32, 13>(0u, 3u, 4u, 1u, 6u, 8u, 7u, 2u, 5u, 10u, 12u, 9u, 11u);
    var w = array<u32, 13>(3u, 3u, 3u, 3u, 3u, 3u, 3u, 3u, 3u, 3u, 3u, 3u, 3u);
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
            acc = acc + w[i];
            if (q < acc) {
                chosen = i;
                w[i] = w[i] - 1u;
                break;
            }
        }
        sum = sum - 1u;
        let bit_off = select(chosen, wand_bit[chosen], is_wand);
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
        let want = byte_from_u32_8(params.query.floor_feeling_masks, depth);
        let ovr = feel_override && depth > 1u && feeling == 0u && (want & OVERRIDE_FEELINGS) != 0u;
        if (want != 0u && (want & (1u << feeling)) == 0u && !ovr) {
            return false;
        }
    }
    return true;
}

// Evaluates one seed; returns `vec2(passed: 0/1, imp_depth: 0 or 17..=19)`.
fn eval_seed_preflight(seed: U64LoHi) -> vec2<u32> {
    let qflags = params.query.flags;
    if ((qflags & PREFLIGHT_FLAG_UNSATISFIABLE) != 0u) {
        return vec2<u32>(0u, 0u);
    }

    let check_tr = (qflags & PREFLIGHT_FLAG_CHECK_TRINKETS) != 0u;
    let check_dk = (qflags & PREFLIGHT_FLAG_CHECK_DECKS) != 0u;
    let check_fl = (qflags & PREFLIGHT_FLAG_CHECK_FEELINGS) != 0u;
    let wm_on = (qflags & PREFLIGHT_FLAG_CHECK_WANDMAKER) != 0u;
    let bs_on = (qflags & PREFLIGHT_FLAG_CHECK_BLACKSMITH) != 0u;
    let vault_on = (qflags & PREFLIGHT_FLAG_CHECK_VAULT_SUPERSET) != 0u;

    let feel_last = select(0u, min(params.query.depth_bounds[0], 24u), check_fl);
    let qpack = params.query.quest_req_packed;
    let wm_dl = clamp((qpack >> 2u) & 31u, 7u, 9u);
    let bs_dl = clamp((qpack >> 8u) & 31u, 12u, 14u);
    let wm_wanted = qpack & 3u;
    let quest_last = max(
        max(select(0u, wm_dl, wm_on), select(0u, bs_dl, bs_on)),
        select(0u, 19u, vault_on),
    );

    var pre_rooms_rng = vec3<u32>(0u, 0u, 0u);
    if (check_tr || check_dk) {
        var init_rng = lcg_new_scrambled(u64_add_u32(seed, 1u));
        skip_appearance_groups(&init_rng, 3u);
        pre_rooms_rng = init_rng;
        skip_shuffle_list(&init_rng, 9u);
        skip_shuffle_list(&init_rng, 10u);
        init_rng = lcg_advance_n(init_rng, 5u);
        skip_shuffle_list(&init_rng, 12u);
        init_rng = lcg_step(init_rng); // using_first_deck = int_bound(2)
        let trinket_seed = lcg_next_i64(&init_rng);
        if (check_tr && !check_trinkets(trinket_seed)) {
            return vec2<u32>(0u, 0u);
        }
        if (check_dk) {
            init_rng = lcg_advance_n(init_rng, 20u); // skip WepT1..5 + MisT1..5
            let wand_seed = lcg_next_i64(&init_rng);
            let ring_seed = lcg_next_i64(&init_rng);
            let art_seed = lcg_next_i64(&init_rng);
            if (!check_artifact_deck(art_seed, params.query.depth_bounds[1], params.query.artifact_req_mask)) {
                return vec2<u32>(0u, 0u);
            }
            if (!check_uniform3_deck(ring_seed, 12u, min(params.query.depth_bounds[2], 24u), params.query.ring_req_mask, false)) {
                return vec2<u32>(0u, 0u);
            }
            if (!check_uniform3_deck(wand_seed, 13u, min(params.query.depth_bounds[3], 26u), params.query.wand_req_mask, true)) {
                return vec2<u32>(0u, 0u);
            }
        }
    }

    if (feel_last > 0u) {
        let feel_override = (qflags & PREFLIGHT_FLAG_FEELINGS_TRINKET_OVERRIDE) != 0u;
        if (!check_feelings_only(seed, feel_last, feel_override)) {
            return vec2<u32>(0u, 0u);
        }
    }

    if (quest_last == 0u) {
        return vec2<u32>(1u, 0u);
    }

    var rooms_rng = pre_rooms_rng;
    if (!check_tr && !check_dk) {
        rooms_rng = lcg_new_scrambled(u64_add_u32(seed, 1u));
        skip_appearance_groups(&rooms_rng, 3u);
    }
    var run_specials = init_special_rooms(&rooms_rng);
    var reg_sec = init_region_secrets(&rooms_rng);

    var stream = depth_stream_new(seed);
    var lim = limited_new();
    var pit_depth = -1;
    var wm_hit = 0u;
    var bs_hit = false;
    var imp_depth = 0u;

    for (var depth = 1u; depth <= quest_last; depth = depth + 1u) {
        if ((depth % 5u) == 0u) {
            continue;
        }
        var rng = lcg_new_scrambled(depth_stream_next(&stream, depth));
        limited_roll_for_floor(&lim, depth, &rng);
        let feeling = roll_feeling_u32(depth, &rng);
        let skip_b = lcg_next_int_bound(&rng, 2u);
        rng = lcg_advance_n(rng, select(1u, 2u, skip_b == 0u));
        init_base_rooms_rng(&run_specials, &pit_depth, &reg_sec, &lim, depth, feeling, &rng);
        if (wm_on && depth >= 7u && depth <= 9u) {
            if (wm_hit == 0u && lcg_next_int_bound(&rng, 10u - depth) == 0u) {
                wm_hit = lcg_next_int_bound(&rng, 3u) + 1u;
            }
            if (wm_hit == 0u) {
                if (depth >= wm_dl) { return vec2<u32>(0u, 0u); }
            } else if (wm_wanted != 0u && wm_hit != wm_wanted) {
                return vec2<u32>(0u, 0u);
            }
        } else if (bs_on && depth >= 12u && depth <= 14u) {
            if (!bs_hit && lcg_next_int_bound(&rng, 15u - depth) == 0u) {
                bs_hit = true;
            }
            if (depth == bs_dl && !bs_hit) {
                return vec2<u32>(0u, 0u);
            }
        } else if (vault_on && depth >= 17u && depth <= 19u) {
            if (imp_depth == 0u && lcg_next_int_bound(&rng, 20u - depth) == 0u) {
                imp_depth = depth;
            }
        }
        if ((!wm_on || wm_hit != 0u) && (!bs_on || bs_hit) && (!vault_on || imp_depth != 0u)) {
            break;
        }
    }
    return vec2<u32>(1u, imp_depth);
}

@compute @workgroup_size(64)
fn run_init_preflight(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
) {
    let gid = gid3.x;
    let lid = lid3.x;
    var ok = 0u;
    var packed = gid;
    if (gid < params.header.count) {
        let res = eval_seed_preflight(u64_add_u32(params.header.start_seed, gid));
        ok = res.x;
        if ((params.pack_flags & 1u) != 0u && ok != 0u) {
            packed = gid | ((res.y - 16u) << 30u);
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
        out_buf.items[wg_base + wg_flags[lid] - 1u] = packed;
    }
}
