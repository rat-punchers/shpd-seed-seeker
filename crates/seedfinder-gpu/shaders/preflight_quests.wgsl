// Pure baseline WGSL 1.0 Stage-A Pass 1B: room-deck / secret-room simulation
// and Wandmaker / Blacksmith / Imp-depth scheduling, with two entry points:
// - `run_init_preflight_quests_direct`: scans `0..params.header.count` directly
//   into `out_buf` (bindings 0, 1 only — matches `layouts.pass1`).
// - `run_init_preflight_quests_compact`: reads compacted survivor offsets from
//   `in_buf` via indirect dispatch into `out_buf` (bindings 0, 1, 2).
// Requires `abi_types.wgsl`, `lcg48.wgsl`, `preflight_common.wgsl`, `preflight_rooms.wgsl`.

@group(1) @binding(0) var<storage, read> params: PreflightParams;
@group(1) @binding(1) var<storage, read_write> out_buf: CompactionBuf;
@group(1) @binding(2) var<storage, read> in_buf: CompactionBufRead;

var<workgroup> wg_flags: array<u32, 64>;
var<workgroup> wg_base: u32;

// Evaluates room-deck quest scheduling for one seed; returns
// `vec2(passed: 0/1, imp_depth: 0 or 17..=19)`.
fn eval_seed_quests(seed: U64LoHi) -> vec2<u32> {
    let qflags = params.query.flags;
    if ((qflags & PREFLIGHT_FLAG_UNSATISFIABLE) != 0u) {
        return vec2<u32>(0u, 0u);
    }

    let wm_on = (qflags & PREFLIGHT_FLAG_CHECK_WANDMAKER) != 0u;
    let bs_on = (qflags & PREFLIGHT_FLAG_CHECK_BLACKSMITH) != 0u;
    let vault_on = (qflags & PREFLIGHT_FLAG_CHECK_VAULT_SUPERSET) != 0u
        && (qflags & PREFLIGHT_FLAG_TRINKET_SELECTED_KNOWN) != 0u;

    let qpack = params.query.quest_req_packed;
    let wm_dl = clamp((qpack >> 2u) & 31u, 7u, 9u);
    let bs_dl = clamp((qpack >> 8u) & 31u, 12u, 14u);
    let wm_wanted = qpack & 3u;
    let quest_last = max(
        max(select(0u, wm_dl, wm_on), select(0u, bs_dl, bs_on)),
        select(0u, 19u, vault_on),
    );
    if (quest_last == 0u) {
        return vec2<u32>(1u, 0u);
    }

    var rooms_rng = lcg_new_scrambled(u64_add_u32(seed, 1u));
    skip_appearance_groups(&rooms_rng, 3u);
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

fn compact_workgroup(lid: u32, ok: u32, packed: u32) {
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

@compute @workgroup_size(64)
fn run_init_preflight_quests_direct(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
) {
    let gid = gid3.x;
    var ok = 0u;
    var packed = gid;
    if (gid < params.header.count) {
        let res = eval_seed_quests(u64_add_u32(params.header.start_seed, gid));
        ok = res.x;
        if ((params.pack_flags & 1u) != 0u && ok != 0u) {
            packed = gid | ((res.y - 16u) << 30u);
        }
    }
    compact_workgroup(lid3.x, ok, packed);
}

@compute @workgroup_size(64)
fn run_init_preflight_quests_compact(
    @builtin(global_invocation_id) gid3: vec3<u32>,
    @builtin(local_invocation_id) lid3: vec3<u32>,
) {
    let gid = gid3.x;
    var ok = 0u;
    var packed = 0u;
    if (gid < in_buf.count) {
        let seed_idx = in_buf.items[gid] & 0x3FFFFFFFu;
        let res = eval_seed_quests(u64_add_u32(params.header.start_seed, seed_idx));
        ok = res.x;
        packed = seed_idx;
        if ((params.pack_flags & 1u) != 0u && ok != 0u) {
            packed = seed_idx | ((res.y - 16u) << 30u);
        }
    }
    compact_workgroup(lid3.x, ok, packed);
}
