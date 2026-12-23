// Pure baseline WGSL 1.0 Stage-A Pass 3: packs complete depth-0 `FlatRunState`
// records for surviving seeds, bit-for-bit identical to `FlatRunState::from_parts`.
// Requires `abi_types.wgsl`, `lcg48.wgsl`, and `preflight_common.wgsl`.

@group(1) @binding(0) var<storage, read> params: PreflightParams;
@group(1) @binding(1) var<storage, read> in_buf: CompactionBufRead;
@group(1) @binding(2) var<storage, read_write> out_states: array<FlatRunState>;

// Draws the 3rd appearance permutation (`RingGems`) into 3 LE-packed `u32`s.
fn draw_ring_gems_packed(rng: ptr<function, Lcg48>) -> array<u32, 3> {
    skip_appearance_groups(rng, 2u);
    var avail = array<u32, 12>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u, 9u, 10u, 11u);
    var out = array<u32, 3>(0u, 0u, 0u);
    var rem = 12u;
    for (var i = 0u; i < 12u; i = i + 1u) {
        let pick = lcg_next_int_bound(rng, rem);
        let gem = avail[pick];
        out[i >> 2u] = out[i >> 2u] | (gem << ((i & 3u) * 8u));
        for (var m = pick; m + 1u < rem; m = m + 1u) {
            avail[m] = avail[m + 1u];
        }
        rem = rem - 1u;
    }
    return out;
}

// Mirrors `SpecialRoom.initForRun()`, returning 19 interleaved room IDs packed
// into 5 little-endian `u32` words.
fn init_special_rooms_packed(rng: ptr<function, Lcg48>) -> array<u32, 5> {
    var eq = array<u32, 9>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u);
    for (var len = 9u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let tmp = eq[len - 1u];
        eq[len - 1u] = eq[other];
        eq[other] = tmp;
    }
    var co = array<u32, 10>(9u, 10u, 11u, 12u, 13u, 14u, 15u, 16u, 17u, 18u);
    for (var len = 10u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let tmp = co[len - 1u];
        co[len - 1u] = co[other];
        co[other] = tmp;
    }
    var out = array<u32, 5>(co[0], 0u, 0u, 0u, 0u);
    for (var i = 0u; i < 9u; i = i + 1u) {
        let p0 = 1u + i * 2u;
        let p1 = p0 + 1u;
        out[p0 >> 2u] = out[p0 >> 2u] | (eq[i] << ((p0 & 3u) * 8u));
        out[p1 >> 2u] = out[p1 >> 2u] | (co[i + 1u] << ((p1 & 3u) * 8u));
    }
    return out;
}

// Mirrors the 5 region-secret draws in `SecretRoom.initForRun()` packed into 2 `u32`s.
fn init_region_secrets_packed(rng: ptr<function, Lcg48>) -> array<u32, 2> {
    var base_v = array<u32, 5>(2u, 2u, 2u, 2u, 3u);
    var extra_t = array<u32, 5>(0u, 0x400000u, 0x800000u, 0xC00000u, 0u);
    var out = array<u32, 2>(0u, 0u);
    for (var i = 0u; i < 5u; i = i + 1u) {
        let u = lcg_next_bits24(rng);
        let v = base_v[i] + select(0u, 1u, u < extra_t[i]);
        out[i >> 2u] = out[i >> 2u] | (v << ((i & 3u) * 8u));
    }
    return out;
}

// Mirrors `SecretRoom.initForRun()` list shuffle (`0..12`), packed into 3 `u32`s.
fn init_run_secrets_packed(rng: ptr<function, Lcg48>) -> array<u32, 3> {
    var sec = array<u32, 12>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u, 9u, 10u, 11u);
    for (var len = 12u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let tmp = sec[len - 1u];
        sec[len - 1u] = sec[other];
        sec[other] = tmp;
    }
    var out = array<u32, 3>(0u, 0u, 0u);
    for (var i = 0u; i < 12u; i = i + 1u) {
        out[i >> 2u] = out[i >> 2u] | (sec[i] << ((i & 3u) * 8u));
    }
    return out;
}

@compute @workgroup_size(64)
fn pack_run_states(@builtin(global_invocation_id) gid3: vec3<u32>) {
    let slot = gid3.x;
    if (slot >= in_buf.count) {
        return;
    }
    let seed_idx = in_buf.items[slot] & 0x3FFFFFFFu;
    let seed = u64_add_u32(params.header.start_seed, seed_idx);

    var rng = lcg_new_scrambled(u64_add_u32(seed, 1u));
    let ring_gems = draw_ring_gems_packed(&rng);
    let run_sp = init_special_rooms_packed(&rng);
    let reg_sec = init_region_secrets_packed(&rng);
    let run_sec = init_run_secrets_packed(&rng);

    let using_first_deck = lcg_next_int_bound(&rng, 2u) == 0u;
    var gen_flags = select(0u, 1u, using_first_deck);
    var cat_seeds: array<U64LoHi, 20>;
    var potion_second = false;
    var scroll_second = false;
    for (var s = 0u; s < 19u; s = s + 1u) {
        if (s == 15u) {
            potion_second = lcg_next_int_bound(&rng, 2u) != 0u;
            if (potion_second) {
                gen_flags = gen_flags | (1u << 16u);
            }
        } else if (s == 17u) {
            scroll_second = lcg_next_int_bound(&rng, 2u) != 0u;
            if (scroll_second) {
                gen_flags = gen_flags | (1u << 18u);
            }
        }
        cat_seeds[s] = lcg_next_i64(&rng);
    }
    cat_seeds[19] = vec2<u32>(0u, 0u);

    let raw_chal = params.header.challenges & 0xFFFFu;
    let challenges = select(0u, raw_chal, raw_chal <= 511u);
    let gen_vault = params.header.flags & BATCH_FLAG_GENERATE_VAULT;
    let tr_known = (params.query.flags & PREFLIGHT_FLAG_TRINKET_SELECTED_KNOWN) != 0u;
    let tr_raw = params.query.trinket_selected_id;
    let trinket_id = select(0xFFu, 88u + tr_raw, tr_known && tr_raw < 17u);

    out_states[slot].dungeon_seed = seed;
    out_states[slot].depth_seed_lcg = lcg_to_u64(lcg_new_scrambled(seed));
    out_states[slot].challenges = challenges;
    out_states[slot].run_flags = gen_vault | (trinket_id << 8u);
    out_states[slot].trinket_state = 0u;
    out_states[slot].progress_state = 0u;
    out_states[slot].limited_counts = 0u;
    out_states[slot].limited_flags = 0u;
    out_states[slot].shop_bag_hourglass = 0x4000u;
    out_states[slot].shop_bag_savings = array<i32, 4>(1, 0, 1, 1);
    out_states[slot]._pad_drops_shop = 0u;
    out_states[slot].run_specials = run_sp;
    out_states[slot].special_meta = 0xFFFFFFFFu;
    out_states[slot].region_secrets = reg_sec;
    out_states[slot].run_secrets = run_sec;
    out_states[slot].ring_gems = ring_gems;
    out_states[slot]._pad_rooms = array<u32, 2>(0u, 0u);
    out_states[slot].ghost = array<u32, 6>(0u, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0x0000FFFFu, 0u);
    out_states[slot].wandmaker = array<u32, 6>(0u, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0u, 0u);
    out_states[slot].blacksmith = array<u32, 12>(
        128u, 0u, 0u, 0u, 0x0000FFFFu,
        0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu,
        0u, 0u, 0u,
    );
    out_states[slot].imp = array<u32, 14>(0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u);
    out_states[slot]._pad_quests = array<u32, 2>(0u, 0u);
    out_states[slot].gen_flags = gen_flags;
    out_states[slot]._pad_gen = array<u32, 3>(0u, 0u, 0u);

    for (var i = 0u; i < 24u; i = i + 1u) {
        out_states[slot].category_probs[i] = select(
            luts.second_category_probs[i],
            luts.first_category_probs[i],
            using_first_deck,
        );
    }
    for (var s = 0u; s < 20u; s = s + 1u) {
        out_states[slot].cat_seeds[s] = cat_seeds[s];
        out_states[slot].cat_dropped[s] = 0u;
    }
    for (var i = 0u; i < 160u; i = i + 1u) {
        out_states[slot].deck_probs[i] = luts.primary_deck_probs[i];
    }
    if (potion_second) {
        for (var k = 0u; k < 12u; k = k + 1u) {
            out_states[slot].deck_probs[107u + k] = luts.potion_alt_probs[k];
        }
    }
    if (scroll_second) {
        for (var k = 0u; k < 12u; k = k + 1u) {
            out_states[slot].deck_probs[131u + k] = luts.potion_alt_probs[k];
        }
    }
    out_states[slot].artifact_dropped_per_depth = array<u32, 8>(
        0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu,
        0xFFFFFFFFu, 0xFFFFFFFFu, 0x000000FFu, 0u,
    );
}
