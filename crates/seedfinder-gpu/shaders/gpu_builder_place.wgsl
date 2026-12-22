// Stage-B GPU Builder Placement & Branching: find_free_space, place_room,
// setup_rooms, expand_loop_tunnels, loop_center_g, rollback_branch, create_branches.

fn find_free_space(sx: i32, sy: i32, use_loop1: bool, max_sz: i32, rng: ptr<function, Lcg48>) -> vec4<i32> {
    var sp = vec4<i32>(sx - max_sz, sy - max_sz, sx + max_sz, sy + max_sz);
    if (sp.z <= sp.x || sp.w <= sp.y) { return sp; }
    let clen = select(g_act_len, g_l1_len, use_loop1);
    var keys: array<u32, 48>; var kept = 0u;
    for (var i = 0u; i < clen; i = i + 1u) {
        let rid = select(b12_get(&g_active, i), b12_get(&g_loop1, i), use_loop1);
        let b = wg_bounds[g_lid][rid];
        if (b.x < b.z && b.y < b.w && b.x < sp.z && b.z > sp.x && b.y < sp.w && b.w > sp.y) {
            if (sx > b.x && sx < b.z && sy > b.y && sy < b.w) { return vec4<i32>(sx, sy, sx, sy); }
            let dx = max(b.x - sx, 0) + max(sx - b.z, 0);
            let dy = max(b.y - sy, 0) + max(sy - b.w, 0);
            let dist = u32(dx * dx + dy * dy);
            if (dist >= 0x00400000u) { g_fb = true; return sp; }
            keys[kept] = (dist << 6u) | i; kept = kept + 1u;
        }
    }
    for (var i = 1u; i < kept; i = i + 1u) {
        let k = keys[i]; var j = i;
        while (j > 0u && keys[j - 1u] > k) { keys[j] = keys[j - 1u]; j = j - 1u; }
        keys[j] = k;
    }
    for (var i = 0u; i < kept; i = i + 1u) {
        let slot = keys[i] & 63u;
        let rid = select(b12_get(&g_active, slot), b12_get(&g_loop1, slot), use_loop1);
        let b = wg_bounds[g_lid][rid];
        if (sp.x >= b.z || sp.z <= b.x || sp.y >= b.w || sp.w <= b.y) { continue; }
        var wd = 0x7FFFFFFF;
        if (b.x >= sx) { wd = (sp.z - b.x) * (sp.w - sp.y + 1); }
        else if (b.z <= sx) { wd = (b.z - sp.x) * (sp.w - sp.y + 1); }
        var hd = 0x7FFFFFFF;
        if (b.y >= sy) { hd = (sp.w - b.y) * (sp.z - sp.x + 1); }
        else if (b.w <= sy) { hd = (b.w - sp.y) * (sp.z - sp.x + 1); }
        let red_w = wd < hd || (wd == hd && lcg_next_int_bound(rng, 2u) == 0u);
        if (red_w) {
            if (b.x >= sx && b.x < sp.z) { sp.z = b.x; }
            if (b.z <= sx && b.z > sp.x) { sp.x = b.z; }
        } else {
            if (b.y >= sy && b.y < sp.w) { sp.w = b.y; }
            if (b.w <= sy && b.w > sp.y) { sp.y = b.w; }
        }
        if (sp.x >= sp.z || sp.y >= sp.w) { break; }
    }
    return sp;
}

fn place_room(prev: u32, next_r: u32, angle_in: f32, use_loop1: bool, rng: ptr<function, Lcg48>) -> bool {
    let pb = wg_bounds[g_lid][prev]; let pc = room_center_f(pb);
    let ang = normalize_angle_360(angle_in);
    var fb = g_fb;
    var deg = ang;
    if (ang >= 270.0) { deg = ang - 360.0; } else if (ang >= 90.0) { deg = ang - 180.0; }
    let abs_deg = abs(deg);
    if (abs(abs_deg - 45.0) <= 1e-6) { g_fb = true; return false; }
    let steep = abs_deg < 45.0;
    var t_deg = deg;
    if (!steep) { t_deg = select(deg + 90.0, deg - 90.0, deg > 0.0); }
    var k_df = df64_tan_reduced(df64_mul(df64_from_f32(abs(t_deg)), DF64_DEG_TO_RAD));
    if (steep != (t_deg < 0.0)) { k_df = df64_neg(k_df); }
    var dir = DIR_LEFT; var sx = 0; var sy = 0;
    if (steep) {
        let top = ang < 90.0 || ang > 270.0;
        dir = select(DIR_BOTTOM, DIR_TOP, top); sy = select(pb.w, pb.y, top);
        let rx = df64_add(df64_from_f32(pc.x), df64_mul(df64_sub(df64_from_f32(f32(sy)), df64_from_f32(pc.y)), k_df));
        sx = clamp(df64_round_i32_guarded(rx, 1e-7, &fb), pb.x + 1, pb.z - 1);
    } else {
        let rt = ang < 180.0;
        dir = select(DIR_LEFT, DIR_RIGHT, rt); sx = select(pb.x, pb.z, rt);
        let ry = df64_add(df64_from_f32(pc.y), df64_mul(df64_sub(df64_from_f32(f32(sx)), df64_from_f32(pc.x)), k_df));
        sy = clamp(df64_round_i32_guarded(ry, 1e-7, &fb), pb.y + 1, pb.w - 1);
    }
    if (fb) { g_fb = true; return false; }
    let lim = r_limits(next_r);
    let sp = find_free_space(sx, sy, use_loop1, max(lim.y, lim.w), rng);
    if (g_fb) { return false; }
    if (!set_size_with_limit(next_r, sp.z - sp.x + 1, sp.w - sp.y + 1, rng)) { return false; }
    var nb = wg_bounds[g_lid][next_r]; let ws = nb.z - nb.x; let hs = nb.w - nb.y;
    if (steep) {
        let ty = select(f32(pb.w) + f32(hs) * 0.5, f32(pb.y) - f32(hs) * 0.5, dir == DIR_TOP);
        let tx = df64_add(df64_from_f32(pc.x), df64_mul(df64_sub(df64_from_f32(ty), df64_from_f32(pc.y)), k_df));
        if (!(abs(tx.x) < 1000.0)) { fb = true; }
        let x = df64_round_i32_guarded(df64_sub(tx, df64_from_f32(f32(ws) * 0.5)), max(abs(tx.x) * 2e-7, 1e-6), &fb);
        if (fb) { g_fb = true; return false; }
        let y = select(pb.w, pb.y - hs, dir == DIR_TOP);
        nb = vec4<i32>(x, y, x + ws, y + hs);
        var dx = 0;
        if (nb.z < pb.x + 2) { dx = pb.x + 2 - nb.z; } else if (nb.x > pb.z - 2) { dx = pb.z - 2 - nb.x; }
        nb.x = nb.x + dx; nb.z = nb.z + dx; dx = 0;
        if (nb.z > sp.z) { dx = sp.z - nb.z; } else if (nb.x < sp.x) { dx = sp.x - nb.x; }
        nb.x = nb.x + dx; nb.z = nb.z + dx;
    } else {
        let tx = select(f32(pb.x) - f32(ws) * 0.5, f32(pb.z) + f32(ws) * 0.5, dir == DIR_RIGHT);
        let ty = df64_add(df64_from_f32(pc.y), df64_mul(df64_sub(df64_from_f32(tx), df64_from_f32(pc.x)), k_df));
        if (!(abs(ty.x) < 1000.0)) { fb = true; }
        let y = df64_round_i32_guarded(df64_sub(ty, df64_from_f32(f32(hs) * 0.5)), max(abs(ty.x) * 2e-7, 1e-6), &fb);
        if (fb) { g_fb = true; return false; }
        let x = select(pb.x - ws, pb.z, dir == DIR_RIGHT);
        nb = vec4<i32>(x, y, x + ws, y + hs);
        var dy = 0;
        if (nb.w < pb.y + 2) { dy = pb.y + 2 - nb.w; } else if (nb.y > pb.w - 2) { dy = pb.w - 2 - nb.y; }
        nb.y = nb.y + dy; nb.w = nb.w + dy; dy = 0;
        if (nb.w > sp.w) { dy = sp.w - nb.w; } else if (nb.y < sp.y) { dy = sp.y - nb.y; }
        nb.y = nb.y + dy; nb.w = nb.w + dy;
    }
    wg_bounds[g_lid][next_r] = nb;
    return connect_rooms(next_r, prev, rng);
}

fn setup_rooms(rng: ptr<function, Lcg48>) -> bool {
    g_ent = NONE_U32; g_exit = NONE_U32; g_shop = NONE_U32;
    g_w_len = 0u; g_main_len = 0u; g_multi_len = 0u; g_single_len = 0u;
    for (var i = 0u; i < g_act_len; i = i + 1u) {
        let r = b12_get(&g_active, i);
        wg_bounds[g_lid][r] = vec4<i32>(0, 0, 0, 0);
        if (r_is_ent(r)) { g_ent = r; }
        else if (r_is_exit(r)) { g_exit = r; }
        else if (r_kind(r) == KIND_SHOP && flat_max_conn(r, 0u) == 1u) { g_shop = r; }
        else if (flat_max_conn(r, 0u) > 1u) { if (!bw_push(r)) { return false; } }
        else if (flat_max_conn(r, 0u) == 1u) { if (!b12_push(&g_single, &g_single_len, r)) { return false; } }
    }
    if (!weight_weighted_list()) { return false; }
    for (var len = g_w_len; len >= 2u; len = len - 1u) {
        let o = lcg_next_int_bound(rng, len); let a = bw_get(len - 1u);
        bw_set(len - 1u, bw_get(o)); bw_set(o, a);
    }
    var seen = vec2<u32>(0u, 0u);
    for (var i = 0u; i < g_w_len; i = i + 1u) {
        let id = bw_get(i);
        if (!u64_has(seen, id)) { seen = u64_or_bit(seen, id); if (!b12_push(&g_multi, &g_multi_len, id)) { return false; } }
    }
    for (var len = g_multi_len; len >= 2u; len = len - 1u) {
        let o = lcg_next_int_bound(rng, len); let a = b12_get(&g_multi, len - 1u);
        b12_set(&g_multi, len - 1u, b12_get(&g_multi, o)); b12_set(&g_multi, o, a);
    }
    *rng = lcg_step(*rng);
    var rem = i32(f32(g_multi_len) * 0.25) + 3;
    var taken = 0u;
    while (rem > 0 && taken < g_multi_len) {
        let r = b12_get(&g_multi, taken); taken = taken + 1u;
        rem = rem - i32(select(1u, r_size_factor(r), r_is_std(r)));
        if (!b12_push(&g_main, &g_main_len, r)) { return false; }
    }
    if (taken > 0u) {
        for (var i = taken; i < g_multi_len; i = i + 1u) { b12_set(&g_multi, i - taken, b12_get(&g_multi, i)); }
        g_multi_len = g_multi_len - taken;
    }
    return true;
}

fn push_loop_room(to_l1: bool, v: u32) -> bool {
    if (to_l1) { return b12_push(&g_loop1, &g_l1_len, v); }
    return b12_push(&g_loop2, &g_l2_len, v);
}

fn expand_loop_tunnels(
    dst_l1: bool, deck: ptr<function, vec3<f32>>, depth: u32, rng: ptr<function, Lcg48>,
) -> bool {
    let def = vec3<f32>(2.0, 2.0, 1.0);
    for (var i = 0u; i < g_cbr_len; i = i + 1u) {
        if (!push_loop_room(dst_l1, b12_get(&g_conn_br, i))) { return false; }
        let tc = selected_chance_3(deck, def, rng); dec_deck_3(deck, tc);
        for (var t = 0u; t < tc; t = t + 1u) {
            let tid = create_conn_room(depth, rng);
            if (g_fb || !push_loop_room(dst_l1, tid)) { return false; }
        }
    }
    return true;
}

fn loop_center_g(use_l1: bool) -> vec2<f32> {
    let len = select(g_l2_len, g_l1_len, use_l1);
    var cx = 0.0; var cy = 0.0;
    for (var i = 0u; i < len; i = i + 1u) {
        let rid = select(b12_get(&g_loop2, i), b12_get(&g_loop1, i), use_l1);
        let b = wg_bounds[g_lid][rid];
        cx = cx + f32(b.x + b.z) * 0.5;
        cy = cy + f32(b.y + b.w) * 0.5;
    }
    var fb = g_fb; var res = vec2<f32>(0.0, 0.0);
    for (var ax = 0u; ax < 2u; ax = ax + 1u) {
        let v = f32_div_guarded(select(cy, cx, ax == 0u), f32(len), &fb);
        if (ax == 0u) { res.x = v; } else { res.y = v; }
    }
    if (fb) { g_fb = true; }
    return res;
}

fn rollback_branch(failed_r: u32, s_act: u32, s_rcnt: u32, s_ecnt: u32, s_eov: bool) {
    for (var i = 0u; i <= g_cbr_len; i = i + 1u) {
        let r = select(b12_get(&g_conn_br, i - 1u), failed_r, i == 0u);
        clear_connections(r);
    }
    g_act_len = s_act; g_rcnt = s_rcnt; g_ecnt = s_ecnt; g_eov = s_eov; g_cbr_len = 0u;
}

fn compact_to_active_order() {
    let m = g_act_len;
    if (m != g_rcnt) { g_fb = true; return; }
    var identity = true;
    for (var i = 0u; i < m; i = i + 1u) { if (b12_get(&g_active, i) != i) { identity = false; break; } }
    if (identity) { return; }
    var remap: array<u32, 12>;
    for (var i = 0u; i < 12u; i = i + 1u) { remap[i] = 0xFFFFFFFFu; }
    for (var nw = 0u; nw < m; nw = nw + 1u) {
        let old = b12_get(&g_active, nw); let sh = (old & 3u) * 8u;
        remap[old >> 2u] = (remap[old >> 2u] & ~(0xFFu << sh)) | (nw << sh);
    }
    for (var r = 0u; r < m; r = r + 1u) {
        var nm = vec2<u32>(0u, 0u); var nl_w = array<u32, 4>(0u, 0u, 0u, 0u);
        let nl = r_nb_len(r);
        for (var k = 0u; k < nl; k = k + 1u) {
            let v = r_nb_at(r, k); let mp = (remap[v >> 2u] >> ((v & 3u) * 8u)) & 0xFFu;
            nm = u64_or_bit(nm, mp); nl_w[k >> 2u] = nl_w[k >> 2u] | (mp << ((k & 3u) * 8u));
        }
        graphs_out[g_gid].nb_mask[r] = nm; graphs_out[g_gid].nb_list_u32[r] = nl_w;
        var cm = vec2<u32>(0u, 0u); var cl_w = array<u32, 4>(0u, 0u, 0u, 0u);
        let cl = r_conn_len(r);
        for (var k = 0u; k < cl; k = k + 1u) {
            let v = r_conn_at(r, k); let mp = (remap[v >> 2u] >> ((v & 3u) * 8u)) & 0xFFu;
            cm = u64_or_bit(cm, mp); cl_w[k >> 2u] = cl_w[k >> 2u] | (mp << ((k & 3u) * 8u));
        }
        graphs_out[g_gid].conn_mask[r] = cm; graphs_out[g_gid].conn_list_u32[r] = cl_w;
    }
    var vis = vec2<u32>(0u, 0u);
    for (var st = 0u; st < m; st = st + 1u) {
        if (u64_has(vis, st)) { continue; }
        let first_src = b12_get(&g_active, st);
        if (first_src == st) { vis = u64_or_bit(vis, st); continue; }
        let tb = wg_bounds[g_lid][st]; let tr = graphs_out[g_gid].rooms[st];
        let tnm = graphs_out[g_gid].nb_mask[st]; let tcm = graphs_out[g_gid].conn_mask[st];
        let tnl = graphs_out[g_gid].nb_list_u32[st]; let tcl = graphs_out[g_gid].conn_list_u32[st];
        var cur = st;
        loop {
            vis = u64_or_bit(vis, cur);
            let src = b12_get(&g_active, cur);
            if (src == st) {
                wg_bounds[g_lid][cur] = tb; graphs_out[g_gid].rooms[cur] = tr;
                graphs_out[g_gid].nb_mask[cur] = tnm; graphs_out[g_gid].conn_mask[cur] = tcm;
                graphs_out[g_gid].nb_list_u32[cur] = tnl; graphs_out[g_gid].conn_list_u32[cur] = tcl;
                break;
            }
            wg_bounds[g_lid][cur] = wg_bounds[g_lid][src];
            graphs_out[g_gid].rooms[cur] = graphs_out[g_gid].rooms[src];
            graphs_out[g_gid].nb_mask[cur] = graphs_out[g_gid].nb_mask[src];
            graphs_out[g_gid].conn_mask[cur] = graphs_out[g_gid].conn_mask[src];
            graphs_out[g_gid].nb_list_u32[cur] = graphs_out[g_gid].nb_list_u32[src];
            graphs_out[g_gid].conn_list_u32[cur] = graphs_out[g_gid].conn_list_u32[src];
            cur = src;
        }
    }
}

fn reset_retry_state() {
    g_rcnt = g_base_rcnt; g_ecnt = 0u; g_eov = false; g_act_len = g_base_rcnt; g_ent_mask = vec2<u32>(0u, 0u);
    let z4 = array<u32, 4>(0u, 0u, 0u, 0u);
    for (var i = 0u; i < g_base_rcnt; i = i + 1u) {
        let m = graphs_in[g_gid].rooms[i];
        wg_bounds[g_lid][i] = vec4<i32>(0, 0, 0, 0);
        graphs_out[g_gid].rooms[i] = FlatRoomMeta(
            array<i32, 4>(0, 0, 0, 0), m.kind_cat_flags, m.dims_packed, m.dist_price_nb_conn & 0xFFFFu, 0u,
        );
        graphs_out[g_gid].nb_mask[i] = vec2<u32>(0u, 0u);
        graphs_out[g_gid].conn_mask[i] = vec2<u32>(0u, 0u);
        graphs_out[g_gid].nb_list_u32[i] = z4; graphs_out[g_gid].conn_list_u32[i] = z4;
        b12_set(&g_active, i, i);
        if (r_is_ent(i)) { g_ent_mask = u64_or_bit(g_ent_mask, i); }
    }
}
