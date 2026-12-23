// Stage-B GPU Builder Core: bindings, constants, workgroup/private state, math & sizing helpers.
// Pure baseline WGSL 1.0 (no subgroups). Workgroup RAM: 32 * 48 * 16 B = 24 KiB <= 28 KiB.
// Per-room graph tables live in per-thread `graphs_out[g_gid]` (zero register spill).

@group(1) @binding(0) var<storage, read> graphs_in: array<FlatBuilderGraph>;
@group(1) @binding(1) var<storage, read_write> graphs_out: array<FlatBuilderGraph>;
@group(1) @binding(2) var<uniform> dispatch_info: vec4<u32>;

const KIND_SEWER_PIPE: u32 = 0u;
const KIND_CIRCLE_BASIN: u32 = 4u;
const KIND_LIBRARY_RING: u32 = 17u;
const CONNECTION_KIND_BASE: u32 = 44u;
const KIND_MAZE: u32 = 50u;
const KIND_SENTRY: u32 = 55u;
const KIND_CRYSTAL_PATH: u32 = 69u;
const KIND_SHOP: u32 = 72u;
const KIND_DEMON_SPAWNER: u32 = 73u;
const KIND_SECRET_WELL: u32 = 78u;
const KIND_RAT_KING: u32 = 87u;
const KIND_MASS_GRAVE: u32 = 88u;
const KIND_RITUAL_SITE: u32 = 89u;
const KIND_BLACKSMITH: u32 = 91u;

const RF_IS_CONN: u32 = 1u << 1u;
const RF_IS_SECRET: u32 = 1u << 3u;
const RF_HAS_SIZE_CAT: u32 = 1u << 5u;
const RF_MAX_CONN_ONE: u32 = 1u << 6u;
const RF_MAX_CONN_TWO: u32 = 1u << 7u;
const RF_BLACKSMITH_TOP: u32 = 1u << 8u;
const RF_ORDINARY_CONN_PT: u32 = 1u << 9u;
const RF_CONN_PT_RNG: u32 = 1u << 10u;
const RF_IS_MASS_GRAVE: u32 = 1u << 11u;

const DIR_LEFT: u32 = 1u;
const DIR_TOP: u32 = 2u;
const DIR_RIGHT: u32 = 3u;
const DIR_BOTTOM: u32 = 4u;
const NONE_U32: u32 = 0xFFFFFFFFu;
const EXTRA_CONN_30: u32 = 5033165u;
const ANGLE_SCALE_24: f32 = 0x1.68p-16f;

var<workgroup> wg_bounds: array<array<vec4<i32>, 48>, 32>;

var<private> g_gid: u32;
var<private> g_lid: u32;
var<private> g_rcnt: u32;
var<private> g_base_rcnt: u32;
var<private> g_ecnt: u32;
var<private> g_eov: bool;
var<private> g_fb: bool;
var<private> g_ent_mask: U64LoHi;
var<private> g_ent: u32;
var<private> g_exit: u32;
var<private> g_shop: u32;

var<private> g_weighted: array<u32, 64>; // 256 u8 slots (sets g_fb if exceeded)
var<private> g_w_len: u32;
var<private> g_active: array<u32, 12>;
var<private> g_act_len: u32;
var<private> g_loop1: array<u32, 12>;
var<private> g_l1_len: u32;
var<private> g_loop2: array<u32, 12>;
var<private> g_l2_len: u32;
var<private> g_main: array<u32, 12>;
var<private> g_main_len: u32;
var<private> g_multi: array<u32, 12>;
var<private> g_multi_len: u32;
var<private> g_single: array<u32, 12>;
var<private> g_single_len: u32;
var<private> g_conn_br: array<u32, 12>;
var<private> g_cbr_len: u32;

fn u64_bit(i: u32) -> U64LoHi {
    if (i < 32u) { return vec2<u32>(1u << i, 0u); }
    return vec2<u32>(0u, 1u << (i - 32u));
}
fn u64_has(m: U64LoHi, i: u32) -> bool { return ((select(m.x, m.y, i >= 32u) >> (i & 31u)) & 1u) != 0u; }
fn u64_or_bit(m: U64LoHi, i: u32) -> U64LoHi { return m | u64_bit(i); }
fn u64_clr_bit(m: U64LoHi, i: u32) -> U64LoHi { let b = u64_bit(i); return vec2<u32>(m.x & ~b.x, m.y & ~b.y); }
fn u64_tz(m: U64LoHi) -> u32 { return select(32u + countTrailingZeros(m.y), countTrailingZeros(m.x), m.x != 0u); }

fn b12_get(a: ptr<private, array<u32, 12>>, i: u32) -> u32 { return ((*a)[i >> 2u] >> ((i & 3u) * 8u)) & 0xFFu; }
fn b12_set(a: ptr<private, array<u32, 12>>, i: u32, v: u32) {
    let sh = (i & 3u) * 8u; (*a)[i >> 2u] = ((*a)[i >> 2u] & ~(0xFFu << sh)) | ((v & 0xFFu) << sh);
}
fn b12_push(a: ptr<private, array<u32, 12>>, len: ptr<private, u32>, v: u32) -> bool {
    let l = *len; if (l >= 48u) { g_fb = true; return false; }
    b12_set(a, l, v); *len = l + 1u; return true;
}
fn b12_insert(a: ptr<private, array<u32, 12>>, len: ptr<private, u32>, idx: u32, v: u32) -> bool {
    let l = *len; if (l >= 48u) { g_fb = true; return false; }
    for (var i = l; i > idx; i = i - 1u) { b12_set(a, i, b12_get(a, i - 1u)); }
    b12_set(a, idx, v); *len = l + 1u; return true;
}
fn b12_remove_at(a: ptr<private, array<u32, 12>>, len: ptr<private, u32>, idx: u32) -> u32 {
    let l = *len; let v = b12_get(a, idx);
    for (var j = idx; j + 1u < l; j = j + 1u) { b12_set(a, j, b12_get(a, j + 1u)); }
    *len = l - 1u; return v;
}
fn b12_remove_first(a: ptr<private, array<u32, 12>>, len: ptr<private, u32>, v: u32) {
    let l = *len;
    for (var i = 0u; i < l; i = i + 1u) { if (b12_get(a, i) == v) { let _u = b12_remove_at(a, len, i); return; } }
}

fn bw_get(i: u32) -> u32 { return (g_weighted[i >> 2u] >> ((i & 3u) * 8u)) & 0xFFu; }
fn bw_set(i: u32, v: u32) {
    let sh = (i & 3u) * 8u; g_weighted[i >> 2u] = (g_weighted[i >> 2u] & ~(0xFFu << sh)) | ((v & 0xFFu) << sh);
}
fn bw_push(v: u32) -> bool {
    if (g_w_len >= 256u) { g_fb = true; return false; }
    bw_set(g_w_len, v); g_w_len = g_w_len + 1u; return true;
}
fn bw_remove_first(v: u32) {
    for (var i = 0u; i < g_w_len; i = i + 1u) {
        if (bw_get(i) == v) {
            for (var j = i; j + 1u < g_w_len; j = j + 1u) { bw_set(j, bw_get(j + 1u)); }
            g_w_len = g_w_len - 1u; return;
        }
    }
}

fn r_kcf(r: u32) -> u32 { return graphs_out[g_gid].rooms[r].kind_cat_flags; }
fn r_kind(r: u32) -> u32 { return r_kcf(r) & 0xFFu; }
fn r_role(r: u32) -> u32 { return (r_kcf(r) >> 8u) & 3u; }
fn r_cat(r: u32) -> u32 { return (r_kcf(r) >> 10u) & 3u; }
fn r_is_ent(r: u32) -> bool { return r_role(r) == 1u; }
fn r_is_exit(r: u32) -> bool { return r_role(r) == 2u; }
fn r_is_std(r: u32) -> bool { return (luts.room_flags[r_kind(r)] & RF_HAS_SIZE_CAT) != 0u; }
fn r_is_secret(r: u32) -> bool { return (luts.room_flags[r_kind(r)] & RF_IS_SECRET) != 0u; }
fn r_is_conn(r: u32) -> bool { return (luts.room_flags[r_kind(r)] & RF_IS_CONN) != 0u; }
fn r_size_factor(r: u32) -> u32 { let c = r_cat(r); return select(1u, c + 1u, c < 3u); }
fn r_nb_len(r: u32) -> u32 { return (graphs_out[g_gid].rooms[r].dist_price_nb_conn >> 16u) & 0xFFu; }
fn r_conn_len(r: u32) -> u32 { return (graphs_out[g_gid].rooms[r].dist_price_nb_conn >> 24u) & 0xFFu; }
fn r_dir_cnt(r: u32, d0: u32) -> u32 { return (graphs_out[g_gid].rooms[r].aux_index >> (d0 * 4u)) & 0xFu; }
fn r_nb_at(r: u32, i: u32) -> u32 { return (graphs_out[g_gid].nb_list_u32[r][i >> 2u] >> ((i & 3u) * 8u)) & 0xFFu; }
fn r_conn_at(r: u32, i: u32) -> u32 { return (graphs_out[g_gid].conn_list_u32[r][i >> 2u] >> ((i & 3u) * 8u)) & 0xFFu; }
fn r_limits(r: u32) -> vec4<i32> {
    let d = graphs_out[g_gid].rooms[r].dims_packed;
    return vec4<i32>(i32(d & 0xFFu), i32((d >> 8u) & 0xFFu), i32((d >> 16u) & 0xFFu), i32((d >> 24u) & 0xFFu));
}

fn f32_div_guarded(num: f32, den: f32, fb: ptr<function, bool>) -> f32 {
    if (den == 0.0) { *fb = true; return 0.0; }
    if (num == 0.0) { return 0.0; }
    let q0 = num / den;
    let r = df64_sub(df64_from_f32(num), df64_two_prod(q0, den));
    let q1 = r.x / den;
    return df64_to_f32_guarded(df64_two_sum(q0, q1), 1e-11, 0.0, fb);
}
fn room_center_f(b: vec4<i32>) -> vec2<f32> { return vec2<f32>(f32(b.x + b.z) * 0.5, f32(b.y + b.w) * 0.5); }
fn normalize_angle_360(a_in: f32) -> f32 {
    var a = a_in;
    if (a >= 0.0 && a < 360.0) { return a; }
    if (a >= 360.0 && a < 720.0) { return a - 360.0; }
    if (a > -360.0 && a < 0.0) { return a + 360.0; }
    if (a >= 720.0 && a < 1080.0) { return a - 720.0; }
    a = a - trunc(a / 360.0) * 360.0;
    if (a < 0.0) { a = a + 360.0; }
    return a;
}
fn angle_between_pts(fx: f32, fy: f32, tx: f32, ty: f32, fb: ptr<function, bool>) -> f32 {
    let dx = tx - fx; let dy = ty - fy;
    if (dx == 0.0) {
        if (dy == 0.0) { *fb = true; return 0.0; }
        return select(0.0, 180.0, dy > 0.0);
    }
    if (dy == 0.0) { return select(-90.0, 90.0, dx > 0.0); }
    if (abs(dy) == abs(dx)) {
        var a = select(45.0, 135.0, (dx > 0.0) == (dy > 0.0));
        if (dx < 0.0) { a = a - 180.0; }
        return a;
    }
    return df64_angle_between_guarded(fx, fy, tx, ty, fb);
}
fn random_angle_from_target(to_c: f32, rng: ptr<function, Lcg48>) -> f32 {
    var cur = f32(lcg_next_bits24(rng)) * ANGLE_SCALE_24;
    var cur_d = abs(to_c - cur);
    for (var i = 0u; i < 4u; i = i + 1u) {
        let na = f32(lcg_next_bits24(rng)) * ANGLE_SCALE_24;
        let nd = abs(to_c - na);
        if (nd < cur_d) { cur = na; cur_d = nd; }
    }
    return cur;
}
fn selected_chance_3(deck: ptr<function, vec3<f32>>, def: vec3<f32>, rng: ptr<function, Lcg48>) -> u32 {
    var d = *deck;
    var p0 = max(d.x, 0.0); var p1 = p0 + max(d.y, 0.0); var p2 = p1 + max(d.z, 0.0);
    if (p2 <= 0.0) { *deck = def; d = def; p0 = max(d.x, 0.0); p1 = p0 + max(d.y, 0.0); p2 = p1 + max(d.z, 0.0); }
    let v = lcg_next_float(rng) * p2;
    if (v < p0) { return 0u; }
    if (v < p1) { return 1u; }
    return 2u;
}
fn dec_deck_3(deck: ptr<function, vec3<f32>>, idx: u32) {
    if (idx == 0u) { (*deck).x = (*deck).x - 1.0; }
    else if (idx == 1u) { (*deck).y = (*deck).y - 1.0; }
    else { (*deck).z = (*deck).z - 1.0; }
}
fn normal_int_pair(min_w: i32, max_w: i32, min_h: i32, max_h: i32, rng: ptr<function, Lcg48>) -> vec2<i32> {
    let f0 = lcg_next_float(rng); let f1 = lcg_next_float(rng);
    let f2 = lcg_next_float(rng); let f3 = lcg_next_float(rng);
    let w = min_w + i32(((f0 + f1) * 0.5) * f32(max_w - min_w + 1));
    let h = min_h + i32(((f2 + f3) * 0.5) * f32(max_h - min_h + 1));
    return vec2<i32>(w, h);
}
fn resize_flat(r: u32, w: i32, h: i32) {
    var b = wg_bounds[g_lid][r]; b.z = b.x + w; b.w = b.y + h;
    let fk = r_kind(r); var bad = -1;
    if (fk == KIND_CIRCLE_BASIN) { bad = 0; }
    else if (fk == KIND_LIBRARY_RING && r_cat(r) == 2u) { bad = 1; }
    if (bad >= 0) {
        if ((b.z - b.x + 1) % 2 == bad) { b.z = b.z - 1; }
        if ((b.w - b.y + 1) % 2 == bad) { b.w = b.w - 1; }
    }
    wg_bounds[g_lid][r] = b;
}
fn set_size_flat(r: u32, rng: ptr<function, Lcg48>) -> bool {
    let lim = r_limits(r);
    if (lim.x > lim.y || lim.z > lim.w) { return false; }
    let wh = normal_int_pair(lim.x, lim.y, lim.z, lim.w, rng);
    resize_flat(r, wh.x - 1, wh.y - 1); return true;
}
fn set_size_with_limit(r: u32, w: i32, h: i32, rng: ptr<function, Lcg48>) -> bool {
    let lim = r_limits(r);
    if (w < lim.x || h < lim.z) { return false; }
    if (lim.x <= lim.y && lim.z <= lim.w) {
        let wh = normal_int_pair(lim.x, lim.y, lim.z, lim.w, rng);
        resize_flat(r, wh.x - 1, wh.y - 1);
    }
    let b = wg_bounds[g_lid][r]; let cw = b.z - b.x + 1; let ch = b.w - b.y + 1;
    if (cw > w || ch > h) { resize_flat(r, min(cw, w) - 1, min(ch, h) - 1); }
    return true;
}
fn set_pos_flat(r: u32, x: i32, y: i32) {
    let b = wg_bounds[g_lid][r];
    wg_bounds[g_lid][r] = vec4<i32>(x, y, x + (b.z - b.x), y + (b.w - b.y));
}
fn push_conn_room(fk: u32) -> u32 {
    if (g_rcnt >= 48u) { g_fb = true; return 0u; }
    let id = g_rcnt; g_rcnt = id + 1u;
    wg_bounds[g_lid][id] = vec4<i32>(0, 0, 0, 0);
    graphs_out[g_gid].rooms[id] = FlatRoomMeta(
        array<i32, 4>(0, 0, 0, 0), fk | (3u << 10u), luts.room_limits_packed[fk], 1u << 8u, 0u,
    );
    graphs_out[g_gid].nb_mask[id] = vec2<u32>(0u, 0u);
    graphs_out[g_gid].conn_mask[id] = vec2<u32>(0u, 0u);
    let z4 = array<u32, 4>(0u, 0u, 0u, 0u);
    graphs_out[g_gid].nb_list_u32[id] = z4;
    graphs_out[g_gid].conn_list_u32[id] = z4;
    return id;
}
fn create_conn_room(depth: u32, rng: ptr<function, Lcg48>) -> u32 {
    var prof = 0u;
    if (depth == 5u || depth == 21u) { prof = 1u; }
    else if (depth >= 6u && depth <= 10u) { prof = 2u; }
    else if (depth >= 11u && depth <= 15u) { prof = 3u; }
    else if (depth >= 16u && depth <= 20u) { prof = 4u; }
    else if (depth >= 22u) { prof = 5u; }
    let u = lcg_next_bits24(rng); let row = luts.connection_thresh_24bit[prof]; var idx = 0u;
    for (var i = 0u; i < 5u; i = i + 1u) { idx = idx + select(0u, 1u, u >= row[i]); }
    return push_conn_room(CONNECTION_KIND_BASE + idx);
}
fn weight_weighted_list() -> bool {
    let orig = g_w_len;
    for (var i = 0u; i < orig; i = i + 1u) {
        let r = bw_get(i);
        if (r_is_std(r)) {
            let f = r_size_factor(r);
            for (var k = 1u; k < f * f; k = k + 1u) { if (!bw_push(r)) { return false; } }
        }
    }
    return true;
}
