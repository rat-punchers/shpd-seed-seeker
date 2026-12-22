// Stage-B GPU Imp Vault GridBuilder (`FlatGridBuilderJobIn` -> `FlatGridBuilderJobOut`).
// Pure baseline WGSL 1.0 (no subgroups). Workgroup RAM: 13 KiB + 12 KiB = 25 KiB <= 28 KiB.

@group(1) @binding(0) var<storage, read> jobs_in: array<FlatGridBuilderJobIn>;
@group(1) @binding(1) var<storage, read_write> jobs_out: array<FlatGridBuilderJobOut>;
@group(1) @binding(2) var<uniform> dispatch_info: vec4<u32>;

const VAULT_META: array<u32, 23> = array<u32, 23>(
    0x018u, 0x000u, 0x040u, 0x050u, 0x000u, 0x000u, 0x001u, 0x101u,
    0x000u, 0x000u, 0x000u, 0x231u, 0x000u, 0x062u, 0x002u, 0x062u,
    0x072u, 0x002u, 0x072u, 0x002u, 0x082u, 0x002u, 0x326u,
);
const GRID_DX: array<i32, 4> = array<i32, 4>(1, 0, -1, 0);
const GRID_DY: array<i32, 4> = array<i32, 4>(0, -1, 0, 1);
const EXTRA_CONN_THRESH: u32 = 9227469u; // exact `nextFloat() < 0.55f`

var<workgroup> wg_dense: array<array<u32, 52>, 64>;
var<workgroup> wg_bounds: array<array<vec2<u32>, 24>, 64>;

var<private> g_lid: u32;
var<private> g_ent_mask: u32;
var<private> g_overflow: bool;
var<private> g_kind: array<u32, 24>;
var<private> g_wide: array<u32, 24>;
var<private> g_nb_mask: array<u32, 24>;
var<private> g_nb_run_len: array<u32, 24>;
var<private> g_nb_runs: array<array<u32, 80>, 24>; // 160 RLE runs/room (> max 146)
var<private> g_conn_mask: array<u32, 24>;
var<private> g_conn_len: array<u32, 24>;
var<private> g_conn_list: array<array<u32, 4>, 24>;

fn pack_i16(a: i32, b: i32) -> u32 { return u32(a & 0xFFFF) | (u32(b & 0xFFFF) << 16u); }
fn get_bounds(r: u32) -> vec4<i32> {
    let p = wg_bounds[g_lid][r];
    return vec4<i32>(bitcast<i32>(p.x << 16u) >> 16u, bitcast<i32>(p.x) >> 16u, bitcast<i32>(p.y << 16u) >> 16u, bitcast<i32>(p.y) >> 16u);
}
fn set_bounds(r: u32, b: vec4<i32>) { wg_bounds[g_lid][r] = vec2<u32>(pack_i16(b.x, b.y), pack_i16(b.z, b.w)); }
fn rect_inter(a: vec4<i32>, b: vec4<i32>) -> vec4<i32> { return vec4<i32>(max(a.x, b.x), max(a.y, b.y), min(a.z, b.z), min(a.w, b.w)); }
fn occ_row(occ: U64LoHi, by: u32) -> u32 { return (select(occ.x, occ.y, by >= 4u) >> ((by & 3u) * 8u)) & 0xFFu; }
fn occ_contains(occ: U64LoHi, x: i32, y: i32) -> bool { return (occ_row(occ, u32(y + 1)) & (1u << u32(x + 1))) != 0u; }
fn occ_set(occ: ptr<function, U64LoHi>, x: i32, y: i32) {
    let by = u32(y + 1); let bit = (1u << u32(x + 1)) << ((by & 3u) * 8u);
    if (by < 4u) { (*occ).x = (*occ).x | bit; } else { (*occ).y = (*occ).y | bit; }
}
fn u64_next_free_slot(mask: U64LoHi, h: u32) -> u32 {
    let inv = vec2<u32>(~mask.x, ~mask.y); var rot = inv;
    if (h == 32u) { rot = vec2<u32>(inv.y, inv.x); }
    else if (h > 0u && h < 32u) { rot = vec2<u32>((inv.x >> h) | (inv.y << (32u - h)), (inv.y >> h) | (inv.x << (32u - h))); }
    else if (h > 32u) { let k = h - 32u; rot = vec2<u32>((inv.y >> k) | (inv.x << (32u - k)), (inv.x >> k) | (inv.y << (32u - k))); }
    return (h + select(32u + countTrailingZeros(rot.y), countTrailingZeros(rot.x), rot.x != 0u)) & 63u;
}
fn u64_rank(mask: U64LoHi, slot: u32) -> u32 {
    if (slot == 0u) { return 0u; }
    if (slot < 32u) { return countOneBits(mask.x & ((1u << slot) - 1u)); }
    if (slot == 32u) { return countOneBits(mask.x); }
    return countOneBits(mask.x) + countOneBits(mask.y & ((1u << (slot - 32u)) - 1u));
}
fn grid_put(slot_mask: ptr<function, U64LoHi>, occ: ptr<function, U64LoHi>, size: ptr<function, u32>, x: i32, y: i32, room: u32) {
    let key = u32(x + 100 + 1000 * (y + 100));
    let slot = u64_next_free_slot(*slot_mask, (key * 0x9E3779B9u + umulhi_u32(key, 0x7F4A7C15u)) >> 26u);
    let rank = u64_rank(*slot_mask, slot); let len = *size;
    for (var i = len; i > rank; i = i - 1u) { wg_dense[g_lid][i] = wg_dense[g_lid][i - 1u]; }
    wg_dense[g_lid][rank] = u32(x & 0xFF) | (u32(y & 0xFF) << 8u) | (room << 16u);
    if (slot < 32u) { (*slot_mask).x = (*slot_mask).x | (1u << slot); } else { (*slot_mask).y = (*slot_mask).y | (1u << (slot - 32u)); }
    occ_set(occ, x, y); *size = len + 1u;
}
fn find_free_grid_space(sx: i32, sy: i32, occ: U64LoHi, cw: i32, ch: i32) -> vec4<i32> {
    var l = sx; var t = sy; var r = sx; var b = sy;
    let ml = sx - (cw - 1); let mt = sy - (ch - 1); let mr = sx + (cw - 1); let mb = sy + (ch - 1);
    loop {
        var exp = false;
        if (l > ml) { var ok = true; for (var y = t; y <= b; y = y + 1) { if (occ_contains(occ, l - 1, y)) { ok = false; break; } } if (ok) { l = l - 1; exp = true; } }
        if (t > mt && (occ_row(occ, u32(t)) & (((2u << u32(r - l)) - 1u) << u32(l + 1))) == 0u) { t = t - 1; exp = true; }
        if (r < mr) { var ok = true; for (var y = t; y <= b; y = y + 1) { if (occ_contains(occ, r + 1, y)) { ok = false; break; } } if (ok) { r = r + 1; exp = true; } }
        if (b < mb && (occ_row(occ, u32(b + 2)) & (((2u << u32(r - l)) - 1u) << u32(l + 1))) == 0u) { b = b + 1; exp = true; }
        if (!exp) { break; }
    }
    return vec4<i32>(l, t, r, b);
}
fn nb_push(room: u32, other: u32) {
    g_nb_mask[room] = g_nb_mask[room] | (1u << other); let len = g_nb_run_len[room];
    if (len > 0u) {
        let last = len - 1u; let sh = (last & 1u) * 16u;
        let word = g_nb_runs[room][last >> 1u]; let entry = (word >> sh) & 0xFFFFu; let cnt = entry >> 5u;
        if ((entry & 31u) == other && cnt < 2047u) {
            g_nb_runs[room][last >> 1u] = (word & ~(0xFFFFu << sh)) | ((other | ((cnt + 1u) << 5u)) << sh); return;
        }
    }
    if (len >= 160u) { g_overflow = true; return; }
    let sh = (len & 1u) * 16u;
    g_nb_runs[room][len >> 1u] = (g_nb_runs[room][len >> 1u] & ~(0xFFFFu << sh)) | ((other | 32u) << sh);
    g_nb_run_len[room] = len + 1u;
}
fn add_neighbour(a: u32, b: u32) -> bool {
    if ((g_nb_mask[a] & (1u << b)) != 0u) { return true; }
    let it = rect_inter(get_bounds(a), get_bounds(b)); let iw = it.z - it.x; let ih = it.w - it.y;
    if ((iw == 0 && ih >= 2) || (ih == 0 && iw >= 2)) { nb_push(a, b); nb_push(b, a); return true; }
    return false;
}
fn can_conn_pt(room: u32, px: i32, py: i32) -> bool {
    let b = get_bounds(room); let base = (px == b.x || px == b.z) != (py == b.y || py == b.w);
    let mode = (VAULT_META[g_kind[room]] >> 4u) & 15u;
    if (mode == 0u) { return base; }
    if (mode == 1u) { return (px > b.x + 1 && px < b.z - 1) || (py > b.y + 1 && py < b.w - 1); }
    let cx = (b.x + b.z) / 2; let cy = (b.y + b.w) / 2;
    if (mode == 2u) { return abs(px - cx) <= 5 || abs(py - cy) <= 5; }
    if (!base) { return false; }
    if (mode == 3u) { return select(py < b.y + 5 || py > b.w - 5, px < b.x + 5 || px > b.z - 5, g_wide[room] != 0u); }
    if (mode == 4u) { return abs(cx - px) <= 1 || abs(cy - py) <= 1; }
    if (mode == 5u) { return cx != px && cy != py; }
    if (mode == 6u) { return abs(cx - px) > 1 && abs(cy - py) > 1; }
    if (mode == 7u) { return abs(cx - px) <= 2 || abs(cy - py) <= 2; }
    return abs(cx - px) <= 3 || abs(cy - py) <= 3;
}
fn touches_ent(room: u32, hops: u32) -> bool {
    var f = 1u << room; if ((f & g_ent_mask) != 0u) { return true; }
    for (var h = 0u; h < hops; h = h + 1u) {
        var nf = 0u; var m = f;
        while (m != 0u) { let r = countTrailingZeros(m); m = m & (m - 1u); nf = nf | g_conn_mask[r]; }
        if ((nf & g_ent_mask) != 0u) { return true; }
        f = nf;
    }
    return false;
}
fn can_conn_dir(room: u32, dir: u32) -> bool {
    let max1 = (VAULT_META[g_kind[room]] & 2u) != 0u; let clen = g_conn_len[room];
    if (clen >= select(16u, 1u, max1)) { return false; }
    let rb = get_bounds(room); var tot = 0u;
    for (var i = 0u; i < clen; i = i + 1u) {
        let other = (g_conn_list[room][i >> 2u] >> ((i & 3u) * 8u)) & 0xFFu;
        let it = rect_inter(rb, get_bounds(other));
        var m = false;
        if (dir == 0u) { m = it.z == it.x && it.x == rb.x; } else if (dir == 1u) { m = it.w == it.y && it.y == rb.y; }
        else if (dir == 2u) { m = it.z == it.x && it.z == rb.z; } else { m = it.w == it.y && it.w == rb.w; }
        tot = tot + select(0u, 1u, m);
    }
    return tot < select(4u, 1u, max1);
}
fn can_conn_rooms(a: u32, b: u32) -> bool {
    let ma = VAULT_META[g_kind[a]]; let mb = VAULT_META[g_kind[b]]; let rm = (ma >> 8u) & 3u;
    if ((rm == 1u && (mb & 8u) != 0u) || (rm == 2u && touches_ent(b, 2u)) || (rm == 3u && touches_ent(b, 3u))) { return false; }
    if (((ma & 4u) != 0u && (mb & 8u) != 0u) || ((ma & 8u) != 0u && (mb & 4u) != 0u)) { return false; }
    let ba = get_bounds(a); let it = rect_inter(ba, get_bounds(b)); var found = false;
    for (var px = it.x; px <= it.z; px = px + 1) {
        for (var py = it.y; py <= it.w; py = py + 1) { if (can_conn_pt(a, px, py) && can_conn_pt(b, px, py)) { found = true; break; } }
        if (found) { break; }
    }
    if (!found) { return false; }
    if (it.z == it.x && it.x == ba.x) { return can_conn_dir(a, 0u) && can_conn_dir(b, 2u); }
    if (it.w == it.y && it.y == ba.y) { return can_conn_dir(a, 1u) && can_conn_dir(b, 3u); }
    if (it.z == it.x && it.z == ba.z) { return can_conn_dir(a, 2u) && can_conn_dir(b, 0u); }
    if (it.w == it.y && it.w == ba.w) { return can_conn_dir(a, 3u) && can_conn_dir(b, 1u); }
    return false;
}
fn conn_push(r: u32, other: u32) {
    let idx = g_conn_len[r];
    if (idx < 16u) { let sh = (idx & 3u) * 8u; g_conn_list[r][idx >> 2u] = (g_conn_list[r][idx >> 2u] & ~(0xFFu << sh)) | (other << sh); }
    g_conn_mask[r] = g_conn_mask[r] | (1u << other); g_conn_len[r] = idx + 1u;
}
fn connect_rooms(a: u32, b: u32) -> bool {
    let nb = ((g_nb_mask[a] & (1u << b)) != 0u) || add_neighbour(a, b);
    if (!nb || (g_conn_mask[a] & (1u << b)) != 0u || !can_conn_rooms(a, b) || !can_conn_rooms(b, a)) { return false; }
    conn_push(a, b); conn_push(b, a); return true;
}

@compute @workgroup_size(64, 1, 1)
fn gpu_grid_builder(@builtin(global_invocation_id) gid3: vec3<u32>, @builtin(local_invocation_id) lid3: vec3<u32>) {
    let gid = gid3.x;
    if (gid >= dispatch_info.x) { return; }
    g_lid = lid3.x; g_overflow = false; g_ent_mask = 0u;
    let job = jobs_in[gid];
    for (var i = 0u; i < 24u; i = i + 1u) {
        jobs_out[gid].bounds_packed[i] = array<u32, 2>(0u, 0u); jobs_out[gid].conn_masks[i] = 0u;
        jobs_out[gid].conn_list_u32[i] = array<u32, 2>(0xFFFFFFFFu, 0xFFFFFFFFu); wg_bounds[g_lid][i] = vec2<u32>(0u, 0u);
        g_nb_mask[i] = 0u; g_nb_run_len[i] = 0u; g_conn_mask[i] = 0u; g_conn_len[i] = 0u;
        g_conn_list[i] = array<u32, 4>(0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu);
    }
    jobs_out[gid].rng_out = job.rng_in; jobs_out[gid].status_flags = 0u; jobs_out[gid].placed_count = 0u;
    jobs_out[gid].occ_bitboard = vec2<u32>(0u, 0u); jobs_out[gid].entry_xy = 0u; jobs_out[gid].failure_count = 0u;
    let count = job.room_count;
    if (count == 0u || count > 24u) { jobs_out[gid].status_flags = GRID_STATUS_FALLBACK; return; }
    var first_ent = 0xFFFFFFFFu; var ent = 0xFFFFFFFFu; var exit_r = 0xFFFFFFFFu;
    for (var i = 0u; i < count; i = i + 1u) {
        let raw = (job.room_kinds_packed[i >> 2u] >> ((i & 3u) * 8u)) & 0xFFu; let k = raw & 0x7Fu;
        if (k > 22u) { jobs_out[gid].status_flags = GRID_STATUS_FALLBACK; return; }
        g_kind[i] = k; g_wide[i] = raw >> 7u;
        if (k == 0u) { if (first_ent == 0xFFFFFFFFu) { first_ent = i; } ent = i; g_ent_mask = g_ent_mask | (1u << i); }
        else if (k == 22u) { exit_r = i; }
    }
    if (first_ent == 0xFFFFFFFFu) { jobs_out[gid].status_flags = GRID_STATUS_FALLBACK; return; }
    var rng = lcg_advance_n(lcg_from_u64(job.rng_in), 4u); set_bounds(ent, vec4<i32>(0, 0, 10, 10));
    var max_w = 0; var max_h = 0; let tgt = f32(count) * 1.25;
    while (f32(max_w * max_h) < tgt) {
        if (max_w >= max_h && (max_w != max_h || lcg_next_int_bound(&rng, 2u) != 0u)) { max_h = max_h + 1; } else { max_w = max_w + 1; }
    }
    var multis: array<u32, 24>; var singles: array<u32, 24>; var m_len = 0u; var s_len = 0u;
    for (var i = 0u; i < count; i = i + 1u) {
        if ((VAULT_META[g_kind[i]] & 2u) != 0u) { singles[s_len] = i; s_len = s_len + 1u; } else { multis[m_len] = i; m_len = m_len + 1u; }
    }
    var to_place: array<u32, 24>; var tp_len = 0u; var mh = 0u; var sh = 0u;
    for (var k = 0u; k < 2u; k = k + 1u) {
        if (mh < m_len) { let id = multis[mh]; mh = mh + 1u; if (id != ent && id != exit_r) { to_place[tp_len] = id; tp_len = tp_len + 1u; } }
    }
    while (mh < m_len || sh < s_len) {
        for (var k = 0u; k < 3u; k = k + 1u) {
            if (mh < m_len) { let id = multis[mh]; mh = mh + 1u; if (id != ent && id != exit_r) { to_place[tp_len] = id; tp_len = tp_len + 1u; } }
        }
        if (sh < s_len) { let id = singles[sh]; sh = sh + 1u; if (id != ent && id != exit_r) { to_place[tp_len] = id; tp_len = tp_len + 1u; } }
    }
    let side = lcg_next_int_bound(&rng, 4u); var ex = 0; var ey = 0;
    if (side == 1u) { ex = i32(lcg_next_int_bound(&rng, u32(max_w))); ey = 0; }
    else if (side == 2u) { ex = max_w - 1; ey = i32(lcg_next_int_bound(&rng, u32(max_h))); }
    else if (side == 3u) { ex = i32(lcg_next_int_bound(&rng, u32(max_w))); ey = max_h - 1; }
    else { ex = 0; ey = i32(lcg_next_int_bound(&rng, u32(max_h))); }
    set_bounds(ent, vec4<i32>(ex * 10, ey * 10, ex * 10 + 10, ey * 10 + 10));
    if (exit_r != 0xFFFFFFFFu) { to_place[tp_len] = exit_r; tp_len = tp_len + 1u; }
    var placed_len = 1u; var placed_kind: array<u32, 23>;
    for (var i = 0u; i < 23u; i = i + 1u) { placed_kind[i] = 0u; }
    placed_kind[g_kind[ent]] = 1u << ent;
    var slot_mask = vec2<u32>(0u, 0u); var occ = vec2<u32>(0u, 0u); var gsize = 0u;
    grid_put(&slot_mask, &occ, &gsize, ex, ey, ent);
    var fails = 0u;
    while (tp_len > 0u) {
        let room = to_place[0]; tp_len = tp_len - 1u;
        for (var i = 0u; i < tp_len; i = i + 1u) { to_place[i] = to_place[i + 1u]; }
        let rk = g_kind[room]; let vm = VAULT_META[rk];
        let cw = select(1, 2, (vm & 4u) != 0u || ((vm & 1u) != 0u && g_wide[room] != 0u));
        let ch = select(1, 2, (vm & 4u) != 0u || ((vm & 1u) != 0u && g_wide[room] == 0u));
        rng = lcg_advance_n(rng, 4u); let rw = cw * 10; let rh = ch * 10; var tries = 0u;
        loop {
            g_nb_mask[room] = 0u; g_nb_run_len[room] = 0u; tries = tries + 1u;
            if (tries > 100u) {
                let ins = min(tp_len, 2u);
                for (var i = tp_len; i > ins; i = i - 1u) { to_place[i] = to_place[i - 1u]; }
                to_place[ins] = room; tp_len = tp_len + 1u; fails = fails + 1u;
                if (fails > 100u) { jobs_out[gid].rng_out = lcg_to_u64(rng); jobs_out[gid].failure_count = 101u; return; }
                break;
            }
            var nx = ex; var ny = ey; var nroom = ent;
            if (placed_len >= 3u) {
                let p = wg_dense[g_lid][lcg_next_int_bound(&rng, gsize)];
                nx = bitcast<i32>(p << 24u) >> 24u; ny = bitcast<i32>((p >> 8u) << 24u) >> 24u; nroom = p >> 16u;
            }
            let dx2 = max_w - 2 * nx; let dy2 = max_h - 2 * ny;
            let toward = lcg_next_bits24(&rng) < luts.grid_dist_thresh_24bit[u32(dx2 * dx2 + dy2 * dy2)];
            var x = nx; var y = ny;
            if (!toward && placed_len != 1u) { let d = lcg_next_int_bound(&rng, 4u) & 3u; x = nx + GRID_DX[d]; y = ny + GRID_DY[d]; }
            else if (abs(dx2) >= abs(dy2)) { x = nx + select(-1, 1, dx2 > 0); } else { y = ny + select(-1, 1, dy2 > 0); }
            var valid = !(u32(x) >= u32(max_h) || u32(y) >= u32(max_h) || occ_contains(occ, x, y));
            if (valid && (cw > 1 || ch > 1)) {
                var sp = find_free_grid_space(x, y, occ, cw, ch);
                if (cw * ch <= 2) { sp = vec4<i32>(max(sp.x, 0), max(sp.y, 0), min(sp.z, max_w - 1), min(sp.w, max_h - 1)); }
                let ew = sp.z - sp.x + 1 - cw; let eh = sp.w - sp.y + 1 - ch; valid = ew >= 0 && eh >= 0;
                if (valid) { x = sp.x + i32(lcg_next_int_bound(&rng, u32(ew + 1))); y = sp.y + i32(lcg_next_int_bound(&rng, u32(eh + 1))); }
            }
            if (valid) {
                let rb = vec4<i32>(x * 10, y * 10, x * 10 + rw, y * 10 + rh); set_bounds(room, rb);
                var sk = placed_kind[rk];
                while (sk != 0u) {
                    let o = countTrailingZeros(sk); sk = sk & (sk - 1u);
                    let it = rect_inter(rb, get_bounds(o)); if (it.z > it.x || it.w > it.y) { valid = false; break; }
                }
            }
            if (valid && connect_rooms(room, nroom)) {
                placed_len = placed_len + 1u; placed_kind[rk] = placed_kind[rk] | (1u << room);
                for (var i = 0; i < cw; i = i + 1) { for (var j = 0; j < ch; j = j + 1) { grid_put(&slot_mask, &occ, &gsize, x + i, y + j, room); } }
                break;
            }
        }
    }
    for (var a = 0u; a + 1u < count; a = a + 1u) { for (var b = a + 1u; b < count; b = b + 1u) { let _ok = add_neighbour(a, b); } }
    for (var r = 0u; r < count; r = r + 1u) {
        for (var k = 0u; k < g_nb_run_len[r]; k = k + 1u) {
            let e = (g_nb_runs[r][k >> 1u] >> ((k & 1u) * 16u)) & 0xFFFFu; let other = e & 31u; let rep = e >> 5u;
            for (var c = 0u; c < rep; c = c + 1u) {
                if ((g_conn_mask[other] & (1u << r)) == 0u && lcg_next_bits24(&rng) < EXTRA_CONN_THRESH) { let _ok = connect_rooms(r, other); }
            }
        }
    }
    var status = GRID_STATUS_OK; if (g_overflow) { status = status | GRID_STATUS_FALLBACK; }
    let eb = get_bounds(first_ent);
    jobs_out[gid].rng_out = lcg_to_u64(rng); jobs_out[gid].placed_count = count;
    jobs_out[gid].occ_bitboard = occ; jobs_out[gid].entry_xy = pack_i16(eb.x / 10, eb.y / 10);
    for (var i = 0u; i < count; i = i + 1u) {
        let bp = wg_bounds[g_lid][i]; jobs_out[gid].bounds_packed[i] = array<u32, 2>(bp.x, bp.y);
        let cl = g_conn_len[i]; if (cl > 8u) { status = status | GRID_STATUS_FALLBACK; }
        jobs_out[gid].conn_masks[i] = (g_conn_mask[i] & 0x00FFFFFFu) | (min(cl, 255u) << 24u);
        jobs_out[gid].conn_list_u32[i] = array<u32, 2>(g_conn_list[i][0], g_conn_list[i][1]);
    }
    jobs_out[gid].status_flags = status;
}
