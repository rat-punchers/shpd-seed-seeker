// Pure baseline WGSL 1.0 Stage-A Pass 2: compact survivor Imp Vault 24-item
// superset preflight with workgroup-aggregated atomic stream compaction.
// Requires `abi_types.wgsl`, `lcg48.wgsl`, `preflight_common.wgsl`, `vault_preflight_loot.wgsl`.

@group(1) @binding(1) var<storage, read> in_buf: CompactionBufRead;
@group(1) @binding(2) var<storage, read_write> out_buf: CompactionBuf;

var<workgroup> wg_flags: array<u32, 64>;
var<workgroup> wg_base: u32;

fn eval_vault_superset(seed: U64LoHi, imp_depth: u32) -> bool {
    let num_slots = min(params.query.vault_slot_count, 4u);
    for (var s = 0u; s < num_slots; s = s + 1u) {
        let max_depth = (params.query.vault_tier_min_upg[s] >> 8u) & 0xFFu;
        if (max_depth != 0u && imp_depth > max_depth) {
            return false;
        }
    }
    if (num_slots == 0u) {
        return true;
    }

    let has_parchment = params.query.trinket_selected_id == 1u;
    var rng = lcg_new_scrambled(seed_for_depth(seed, imp_depth, 1u));
    var seen = vec4<u32>(0u, 0u, 0u, 0u);
    var matched = 0u;
    let all_mask = (1u << num_slots) - 1u;

    for (var tier = 0u; tier < 4u; tier = tier + 1u) {
        let first_wep_cat = max(tier, 1u) - 1u;
        // 0: first melee weapon
        var id0 = 0u;
        var cs0 = vec2<u32>(0u, 0u);
        loop {
            id0 = vault_draw_melee_id(&rng, first_wep_cat);
            cs0 = vault_roll_weapon_outer(&rng);
            if (!(tier > 1u && seen128_has(seen, id0))) {
                break;
            }
        }
        seen = seen128_with(seen, id0);
        let upg0 = select(tier + 1u, 0u, tier == 0u);
        let eff0 = vault_weapon_effect(cs0, tier, has_parchment, &rng);
        matched = matched | vault_match_item(num_slots, id0, upg0, 1u, eff0);

        // 1: second melee weapon
        var id1 = 0u;
        var cs1 = vec2<u32>(0u, 0u);
        loop {
            id1 = vault_draw_melee_id(&rng, tier);
            cs1 = vault_roll_weapon_outer(&rng);
            if (!(tier > 0u && seen128_has(seen, id1))) {
                break;
            }
        }
        seen = seen128_with(seen, id1);
        let eff1 = vault_weapon_effect(cs1, tier, has_parchment, &rng);
        matched = matched | vault_match_item(num_slots, id1, tier, 1u, eff1);

        // 2: thrown missile weapon
        var id2 = 0u;
        var cs2 = vec2<u32>(0u, 0u);
        loop {
            id2 = vault_draw_missile_id(&rng, tier);
            cs2 = vault_roll_weapon_outer(&rng);
            if (!seen128_has(seen, id2)) {
                break;
            }
        }
        seen = seen128_with(seen, id2);
        let eff2 = vault_weapon_effect(cs2, tier, has_parchment, &rng);
        matched = matched | vault_match_item(num_slots, id2, tier, 1u, eff2);

        // 3: tier armor (Leather..Plate = 47..=50)
        let id3 = 47u + tier;
        seen = seen128_with(seen, id3);
        var eff3 = 0xFFu;
        if (lcg_next_int_bound(&rng, 3u) < tier) {
            eff3 = vault_random_armor_glyph(&rng);
        }
        matched = matched | vault_match_item(num_slots, id3, tier, 2u, eff3);

        // 4: wand (exclude Transfusion=10, Corruption=11, Regrowth=12)
        var id4 = 0u;
        loop {
            let u = lcg_next_bits24(&rng);
            let idx = (rn24_u32(u * 39u) >> 24u) / 3u;
            vault_skip_roll_wand(&rng);
            id4 = vault_wand_id(idx);
            if (idx < 10u && !seen128_has(seen, id4)) {
                break;
            }
        }
        seen = seen128_with(seen, id4);
        matched = matched | vault_match_item(num_slots, id4, tier, 0u, 0xFFu);

        // 5: ring (exclude Force=5, Might=8, Wealth=11)
        var id5 = 0u;
        loop {
            let u = lcg_next_bits24(&rng);
            let idx = (rn24_u32(u * 36u) >> 24u) / 3u;
            vault_skip_roll_wand(&rng);
            id5 = 76u + idx;
            if (idx != 5u && idx != 8u && idx != 11u && !seen128_has(seen, id5)) {
                break;
            }
        }
        seen = seen128_with(seen, id5);
        matched = matched | vault_match_item(num_slots, id5, tier, 0u, 0xFFu);
    }

    if ((matched & all_mask) == all_mask) {
        return true;
    }

    for (var s = 0u; s < num_slots; s = s + 1u) {
        if ((matched & (1u << s)) == 0u) {
            let rm = (params.query.vault_tier_min_upg[s] >> 4u) & 0xFu;
            if (rm == 0u) {
                return false;
            }
        }
    }

    let refill_mask = vault_refillable_tier_mask(&rng);
    for (var s = 0u; s < num_slots; s = s + 1u) {
        if ((matched & (1u << s)) == 0u) {
            let rm = (params.query.vault_tier_min_upg[s] >> 4u) & 0xFu;
            if ((refill_mask & rm) == 0u) {
                return false;
            }
        }
    }
    return true;
}

@compute @workgroup_size(64)
fn vault_preflight(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
) {
    let gid = gid3.x;
    let lid = lid3.x;
    var ok = 0u;
    var seed_idx = 0u;
    if (gid < in_buf.count) {
        let word = in_buf.items[gid];
        seed_idx = word & 0x3FFFFFFFu;
        let imp_depth = 16u + (word >> 30u);
        let seed = u64_add_u32(params.header.start_seed, seed_idx);
        if (eval_vault_superset(seed, imp_depth)) {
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
        out_buf.items[wg_base + wg_flags[lid] - 1u] = seed_idx;
    }
}
