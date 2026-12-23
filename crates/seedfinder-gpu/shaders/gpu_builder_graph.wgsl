// Stage-B GPU Builder Graph: adjacency, connect_rooms, clear_connections,
// find_neighbours_all, add_extra_connections, build_distance_map (in-place in `graphs_out[g_gid]`).

fn set_nb_at(r: u32, i: u32, v: u32) {
    let sh = (i & 3u) * 8u;
    let w = graphs_out[g_gid].nb_list_u32[r][i >> 2u];
    graphs_out[g_gid].nb_list_u32[r][i >> 2u] = (w & ~(0xFFu << sh)) | ((v & 0xFFu) << sh);
}
fn set_conn_at(r: u32, i: u32, v: u32) {
    let sh = (i & 3u) * 8u;
    let w = graphs_out[g_gid].conn_list_u32[r][i >> 2u];
    graphs_out[g_gid].conn_list_u32[r][i >> 2u] = (w & ~(0xFFu << sh)) | ((v & 0xFFu) << sh);
}
fn set_nb_len(r: u32, n: u32) {
    let d = graphs_out[g_gid].rooms[r].dist_price_nb_conn;
    graphs_out[g_gid].rooms[r].dist_price_nb_conn = (d & 0xFF00FFFFu) | (n << 16u);
}
fn set_conn_len(r: u32, n: u32) {
    let d = graphs_out[g_gid].rooms[r].dist_price_nb_conn;
    graphs_out[g_gid].rooms[r].dist_price_nb_conn = (d & 0x00FFFFFFu) | (n << 24u);
}
fn flat_max_conn(r: u32, dir: u32) -> u32 {
    let fl = luts.room_flags[r_kind(r)];
    if ((fl & RF_MAX_CONN_ONE) != 0u) { return 1u; }
    if ((fl & RF_MAX_CONN_TWO) != 0u) { return 2u; }
    if ((fl & RF_BLACKSMITH_TOP) != 0u && dir == DIR_TOP) { return 1u; }
    return select(4u, 16u, dir == 0u);
}
fn rect_inter(a: vec4<i32>, b: vec4<i32>) -> vec4<i32> {
    return vec4<i32>(max(a.x, b.x), max(a.y, b.y), min(a.z, b.z), min(a.w, b.w));
}
fn pair_dirs(a: vec4<i32>, b: vec4<i32>) -> vec2<u32> {
    let it = rect_inter(a, b);
    if (it.z == it.x && it.x == a.x) { return vec2<u32>(DIR_LEFT, DIR_RIGHT); }
    if (it.w == it.y && it.y == a.y) { return vec2<u32>(DIR_TOP, DIR_BOTTOM); }
    if (it.z == it.x && it.z == a.z) { return vec2<u32>(DIR_RIGHT, DIR_LEFT); }
    if (it.w == it.y && it.w == a.w) { return vec2<u32>(DIR_BOTTOM, DIR_TOP); }
    return vec2<u32>(0u, 0u);
}
fn add_neighbour(a: u32, b: u32) -> bool {
    if (u64_has(graphs_out[g_gid].nb_mask[a], b)) { return true; }
    let it = rect_inter(wg_bounds[g_lid][a], wg_bounds[g_lid][b]);
    let iw = it.z - it.x; let ih = it.w - it.y;
    if (!((iw == 0 && ih >= 2) || (ih == 0 && iw >= 2))) { return false; }
    let la = r_nb_len(a); let lb = r_nb_len(b);
    if (la >= 16u || lb >= 16u) { g_fb = true; return false; }
    graphs_out[g_gid].nb_mask[a] = u64_or_bit(graphs_out[g_gid].nb_mask[a], b);
    graphs_out[g_gid].nb_mask[b] = u64_or_bit(graphs_out[g_gid].nb_mask[b], a);
    set_nb_at(a, la, b); set_nb_at(b, lb, a);
    set_nb_len(a, la + 1u); set_nb_len(b, lb + 1u);
    return true;
}
fn can_conn_dir(r: u32, dir: u32) -> bool {
    if ((luts.room_flags[r_kind(r)] & RF_IS_MASS_GRAVE) != 0u && dir != DIR_BOTTOM) { return false; }
    let tot = r_conn_len(r);
    if (tot >= flat_max_conn(r, 0u)) { return false; }
    if (dir == 0u) { return true; }
    let md = flat_max_conn(r, dir);
    return tot < md || r_dir_cnt(r, dir - 1u) < md;
}
fn pair_disallowed(a: u32, b: u32) -> bool {
    let fka = r_kind(a);
    let ent_a = r_is_ent(a); let ext_a = r_is_exit(a);
    let ent_b = r_is_ent(b); let ext_b = r_is_exit(b);
    if ((fka == KIND_RAT_KING && ent_b)
        || ((fka == KIND_BLACKSMITH || fka == KIND_DEMON_SPAWNER) && ext_b)
        || (ext_a && ent_b) || (ent_a && ext_b)) { return true; }
    if ((luts.room_flags[fka] & RF_IS_MASS_GRAVE) != 0u) {
        var f = u64_bit(b);
        if (((f.x & g_ent_mask.x) | (f.y & g_ent_mask.y)) != 0u) { return true; }
        for (var h = 0u; h < 3u; h = h + 1u) {
            var nf = vec2<u32>(0u, 0u);
            while ((f.x | f.y) != 0u) {
                let u = u64_tz(f); f = u64_clr_bit(f, u);
                nf = nf | graphs_out[g_gid].conn_mask[u];
            }
            if (((nf.x & g_ent_mask.x) | (nf.y & g_ent_mask.y)) != 0u) { return true; }
            f = nf;
        }
    }
    return false;
}
fn rect_room_center(b: vec4<i32>, rng: ptr<function, Lcg48>) -> vec2<i32> {
    var xj = 0; if ((b.z - b.x) % 2 == 1) { xj = i32(lcg_next_int_bound(rng, 2u)); }
    var yj = 0; if ((b.w - b.y) % 2 == 1) { yj = i32(lcg_next_int_bound(rng, 2u)); }
    return vec2<i32>((b.x + b.z) / 2 + xj, (b.y + b.w) / 2 + yj);
}
fn is_ordinary_pt(r: u32) -> bool {
    let fk = r_kind(r);
    return ((luts.room_flags[fk] & RF_ORDINARY_CONN_PT) != 0u) || (fk == KIND_SEWER_PIPE && r_role(r) != 0u);
}
fn can_conn_pt_kind(r: u32, b: vec4<i32>, px: i32, py: i32, rng: ptr<function, Lcg48>) -> bool {
    let fk = r_kind(r);
    if (fk == KIND_RITUAL_SITE && py == b.y && (px == b.x + 3 || px == b.x + 6)) { return false; }
    if (fk == KIND_MASS_GRAVE) { return abs(px - rect_room_center(b, rng).x) <= 2; }
    if (fk == KIND_BLACKSMITH && ((py == b.y && px != b.x + 1 && px != b.z - 1) || py == b.y + 1)) { return false; }
    let on_v = px == b.x || px == b.z; let on_h = py == b.y || py == b.w;
    if (on_v == on_h) { return false; }
    if ((fk == KIND_SEWER_PIPE && r_role(r) == 0u) || fk == KIND_SECRET_WELL) {
        return (px > b.x + 1 && px < b.z - 1) || (py > b.y + 1 && py < b.w - 1);
    }
    if (fk == KIND_SENTRY) {
        if ((b.z - b.x + 1) % 2 == 1 && px == rect_room_center(b, rng).x) { return false; }
        if ((b.w - b.y + 1) % 2 == 1 && py == rect_room_center(b, rng).y) { return false; }
        return true;
    }
    if (fk == KIND_CRYSTAL_PATH) {
        let cx = f32(b.z) - f32(b.z - b.x) * 0.5; let cy = f32(b.w) - f32(b.w - b.y) * 0.5;
        return abs(f32(px) - cx) < 1.0 || abs(f32(py) - cy) < 1.0;
    }
    return true;
}
fn pair_has_conn_pt(a: u32, b: u32, rng: ptr<function, Lcg48>) -> bool {
    let ba = wg_bounds[g_lid][a]; let bb = wg_bounds[g_lid][b]; let it = rect_inter(ba, bb);
    if (is_ordinary_pt(a) && is_ordinary_pt(b) && ba.z > ba.x && ba.w > ba.y && bb.z > bb.x && bb.w > bb.y) {
        let iw = it.z - it.x; let ih = it.w - it.y;
        return (iw == 0 && ih >= 2) || (ih == 0 && iw >= 2);
    }
    for (var px = it.x; px <= it.z; px = px + 1) {
        for (var py = it.y; py <= it.w; py = py + 1) {
            var both = true;
            for (var s = 0u; s < 2u; s = s + 1u) {
                let rr = select(b, a, s == 0u);
                let rb = select(bb, ba, s == 0u);
                if (!can_conn_pt_kind(rr, rb, px, py, rng)) { both = false; break; }
            }
            if (both) { return true; }
        }
    }
    return false;
}
fn connect_rooms(a: u32, b: u32, rng: ptr<function, Lcg48>) -> bool {
    let uses_rng = ((luts.room_flags[r_kind(a)] | luts.room_flags[r_kind(b)]) & RF_CONN_PT_RNG) != 0u;
    if (!u64_has(graphs_out[g_gid].nb_mask[a], b) && !add_neighbour(a, b)) { return false; }
    if (u64_has(graphs_out[g_gid].conn_mask[a], b)) { return false; }
    let ds = pair_dirs(wg_bounds[g_lid][a], wg_bounds[g_lid][b]);
    if (ds.x == 0u && !uses_rng) { return false; }
    var ok = true;
    for (var p = 0u; p < 2u; p = p + 1u) {
        let x = select(b, a, p == 0u);
        let y = select(a, b, p == 0u);
        let d = select(ds.yx, ds, p == 0u);
        if (pair_disallowed(x, y)) { ok = false; break; }
        if ((uses_rng || p == 0u) && !pair_has_conn_pt(x, y, rng)) { ok = false; break; }
        if (d.x == 0u || !can_conn_dir(x, d.x) || !can_conn_dir(y, d.y)) { ok = false; break; }
    }
    if (!ok) { return false; }
    let la = r_conn_len(a); let lb = r_conn_len(b);
    if (la >= 16u || lb >= 16u) { g_fb = true; return false; }
    graphs_out[g_gid].conn_mask[a] = u64_or_bit(graphs_out[g_gid].conn_mask[a], b);
    graphs_out[g_gid].conn_mask[b] = u64_or_bit(graphs_out[g_gid].conn_mask[b], a);
    set_conn_at(a, la, b); set_conn_at(b, lb, a);
    set_conn_len(a, la + 1u); set_conn_len(b, lb + 1u);
    graphs_out[g_gid].rooms[a].aux_index = graphs_out[g_gid].rooms[a].aux_index + (1u << ((ds.x - 1u) * 4u));
    graphs_out[g_gid].rooms[b].aux_index = graphs_out[g_gid].rooms[b].aux_index + (1u << ((ds.y - 1u) * 4u));
    if (g_ecnt < 128u) { g_ecnt = g_ecnt + 1u; } else { g_eov = true; }
    return true;
}
fn clear_connections(room: u32) {
    let nl = r_nb_len(room);
    for (var i = 0u; i < nl; i = i + 1u) {
        let nb = r_nb_at(room, i);
        graphs_out[g_gid].nb_mask[nb] = u64_clr_bit(graphs_out[g_gid].nb_mask[nb], room);
        let onl = r_nb_len(nb); var w = 0u;
        for (var k = 0u; k < onl; k = k + 1u) { let v = r_nb_at(nb, k); if (v != room) { set_nb_at(nb, w, v); w = w + 1u; } }
        for (var k = w; k < onl; k = k + 1u) { set_nb_at(nb, k, 0u); }
        set_nb_len(nb, w);
    }
    let z4 = array<u32, 4>(0u, 0u, 0u, 0u);
    graphs_out[g_gid].nb_mask[room] = vec2<u32>(0u, 0u); graphs_out[g_gid].nb_list_u32[room] = z4;
    let cl = r_conn_len(room);
    for (var i = 0u; i < cl; i = i + 1u) {
        let peer = r_conn_at(room, i);
        graphs_out[g_gid].conn_mask[peer] = u64_clr_bit(graphs_out[g_gid].conn_mask[peer], room);
        let ocl = r_conn_len(peer); var w = 0u;
        for (var k = 0u; k < ocl; k = k + 1u) { let v = r_conn_at(peer, k); if (v != room) { set_conn_at(peer, w, v); w = w + 1u; } }
        for (var k = w; k < ocl; k = k + 1u) { set_conn_at(peer, k, 0u); }
        var dcnt = 0u; let bp = wg_bounds[g_lid][peer];
        for (var k = 0u; k < w; k = k + 1u) {
            let ds = pair_dirs(bp, wg_bounds[g_lid][r_conn_at(peer, k)]);
            if (ds.x != 0u) { dcnt = dcnt + (1u << ((ds.x - 1u) * 4u)); }
        }
        set_conn_len(peer, w); graphs_out[g_gid].rooms[peer].aux_index = dcnt;
    }
    graphs_out[g_gid].conn_mask[room] = vec2<u32>(0u, 0u); graphs_out[g_gid].conn_list_u32[room] = z4;
    set_nb_len(room, 0u); set_conn_len(room, 0u); graphs_out[g_gid].rooms[room].aux_index = 0u;
}
fn find_neighbours_all() -> bool {
    for (var i = 0u; i + 1u < g_act_len; i = i + 1u) {
        let a = b12_get(&g_active, i); let ba = wg_bounds[g_lid][a];
        for (var j = i + 1u; j < g_act_len; j = j + 1u) {
            let b = b12_get(&g_active, j); let bb = wg_bounds[g_lid][b];
            if (ba.x <= bb.z && bb.x <= ba.z && ba.y <= bb.w && bb.y <= ba.w) {
                let il = max(ba.x, bb.x); let ir = min(ba.z, bb.z);
                let it = max(ba.y, bb.y); let ib = min(ba.w, bb.w);
                if ((il == ir && ib - it >= 2) || (it == ib && ir - il >= 2)) {
                    let _ok = add_neighbour(a, b);
                    if (g_fb) { return false; }
                }
            }
        }
    }
    return true;
}
fn add_extra_connections(rng: ptr<function, Lcg48>) -> bool {
    for (var i = 0u; i < g_act_len; i = i + 1u) {
        let r = b12_get(&g_active, i); let nl = r_nb_len(r);
        for (var ni = 0u; ni < nl; ni = ni + 1u) {
            let nb = r_nb_at(r, ni);
            if (!u64_has(graphs_out[g_gid].conn_mask[nb], r) && lcg_next_bits24(rng) < EXTRA_CONN_30) {
                let _ok = connect_rooms(r, nb, rng);
                if (g_fb) { return false; }
            }
        }
    }
    return true;
}
fn build_distance_map(focus: u32) {
    if (focus >= g_rcnt) { return; }
    var dist: array<i32, 48>;
    for (var i = 0u; i < 48u; i = i + 1u) { dist[i] = 0x7FFFFFFF; }
    var q: array<u32, 64>; var head = 0u; var tail = 1u;
    q[0] = focus; var inq = u64_bit(focus); dist[focus] = 0;
    while (head != tail) {
        let r = q[head & 63u]; head = head + 1u; inq = u64_clr_bit(inq, r);
        let d = dist[r]; let pr = i32((graphs_out[g_gid].rooms[r].dist_price_nb_conn >> 8u) & 0xFFu);
        let cl = r_conn_len(r);
        for (var i = 0u; i < cl; i = i + 1u) {
            let e = r_conn_at(r, i); let cand = d + pr;
            if (dist[e] > cand) {
                dist[e] = cand;
                if (!u64_has(inq, e)) { q[tail & 63u] = e; tail = tail + 1u; inq = u64_or_bit(inq, e); }
            }
        }
    }
    for (var i = 0u; i < g_rcnt; i = i + 1u) {
        let cur = graphs_out[g_gid].rooms[i].dist_price_nb_conn;
        graphs_out[g_gid].rooms[i].dist_price_nb_conn = (cur & 0xFFFFFF00u) | u32(clamp(dist[i], 0, 255));
    }
}
