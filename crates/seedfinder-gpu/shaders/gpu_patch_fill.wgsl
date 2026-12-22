// Stage-B GPU Patch::generate + clear_mask + connected check + clean_diagonals.
// 1 workgroup (32 lanes) = 1 patch. Pure baseline WGSL 1.0 (no subgroups).
// Workgroup RAM: 4 * 512 B + 128 B + 32 B = 2,208 B <= 28 KiB. Requires df64.wgsl.

@group(1) @binding(0) var<storage, read_write> jobs: array<FlatPatchJob>;
@group(1) @binding(1) var<uniform> dispatch_info: vec4<u32>; // x=count, y=wg_x

var<workgroup> wg_a: array<U64LoHi, 64>;
var<workgroup> wg_b: array<U64LoHi, 64>;
var<workgroup> wg_c: array<U64LoHi, 64>;
var<workgroup> wg_open: array<U64LoHi, 64>;
var<workgroup> wg_pop: array<u32, 32>;
var<workgroup> wg_valid: u32;
var<workgroup> wg_clust: u32;
var<workgroup> wg_ctrl: u32;
var<workgroup> wg_rng_out: U64LoHi;
var<workgroup> wg_status: u32;

fn u64_shl_1(v: U64LoHi) -> U64LoHi { return vec2<u32>(v.x << 1u, (v.y << 1u) | (v.x >> 31u)); }
fn u64_shr_1(v: U64LoHi) -> U64LoHi { return vec2<u32>((v.x >> 1u) | (v.y << 31u), v.y >> 1u); }
fn u64_shl_k(v: U64LoHi, k: u32) -> U64LoHi {
    if (k == 32u) { return vec2<u32>(0u, v.x); }
    return vec2<u32>(v.x << k, (v.y << k) | (v.x >> (32u - k)));
}
fn u64_shr_k(v: U64LoHi, k: u32) -> U64LoHi {
    if (k == 32u) { return vec2<u32>(v.y, 0u); }
    return vec2<u32>((v.x >> k) | (v.y << (32u - k)), v.y >> k);
}
fn u64_not(v: U64LoHi) -> U64LoHi { return vec2<u32>(~v.x, ~v.y); }
fn u64_nonzero(v: U64LoHi) -> bool { return (v.x | v.y) != 0u; }
fn u64_get_bit(v: U64LoHi, x: u32) -> bool { return ((select(v.x, v.y, x >= 32u) >> (x & 31u)) & 1u) != 0u; }
fn u64_bit(x: u32) -> U64LoHi {
    if (x < 32u) { return vec2<u32>(1u << x, 0u); }
    return vec2<u32>(0u, 1u << (x - 32u));
}
fn u64_row_mask(w: u32) -> U64LoHi {
    if (w >= 64u) { return vec2<u32>(0xFFFFFFFFu, 0xFFFFFFFFu); }
    if (w < 32u) { return vec2<u32>((1u << w) - 1u, 0u); }
    return vec2<u32>(0xFFFFFFFFu, (1u << (w - 32u)) - 1u);
}
fn u64_get_2bits(v: U64LoHi, s: u32) -> u32 {
    if (s <= 30u) { return (v.x >> s) & 3u; }
    if (s == 31u) { return (v.x >> 31u) | ((v.y & 1u) << 1u); }
    return (v.y >> (s - 32u)) & 3u;
}
fn edge_pair_sum(lo2: u32, hi2: u32) -> u32 { return (lo2 & 1u) + (lo2 >> 1u) + ((hi2 & 1u) << 1u) + (hi2 & 2u); }

fn smooth_row(y: u32, h: u32, above: U64LoHi, mid: U64LoHi, below: U64LoHi, imask: U64LoHi, w: u32) -> U64LoHi {
    var col_lo = vec2<u32>(0u, 0u); var col_hi = vec2<u32>(0u, 0u); var row_cnt = 3u;
    if (h == 1u) { col_lo = mid; row_cnt = 1u; }
    else if (y == 0u || y + 1u == h) {
        let oth = select(above, below, y == 0u);
        col_lo = mid ^ oth; col_hi = mid & oth; row_cnt = 2u;
    } else {
        let axm = above ^ mid; col_lo = axm ^ below; col_hi = (above & mid) | (below & axm);
    }
    let ll = u64_shl_1(col_lo); let lh = u64_shl_1(col_hi);
    let rl = u64_shr_1(col_lo); let rh = u64_shr_1(col_hi);
    let lxm_l = ll ^ col_lo; let sum0 = lxm_l ^ rl; let carry_l = (ll & col_lo) | (rl & lxm_l);
    let lxm_h = lh ^ col_hi; let ones = lxm_h ^ rh; let maj = (lh & col_hi) | (rh & lxm_h);
    var meets = maj | ones | carry_l;
    if (row_cnt == 3u) { meets = (maj & (ones | carry_l | sum0)) | (ones & carry_l & sum0); }
    else if (row_cnt == 2u) { meets = maj | (ones & carry_l) | ((ones | carry_l) & sum0); }
    var nr = meets & imask;
    if (edge_pair_sum(col_lo.x & 3u, col_hi.x & 3u) >= row_cnt) { nr.x = nr.x | 1u; }
    let rs = w - 2u;
    if (edge_pair_sum(u64_get_2bits(col_lo, rs), u64_get_2bits(col_hi, rs)) >= row_cnt) { nr = nr | u64_bit(w - 1u); }
    return nr;
}

// Branchless Kogge-Stone horizontal flood preserving impassable start-cell quirk.
fn flood_row(r: U64LoHi, open: U64LoHi, w: u32) -> U64LoHi {
    if (!u64_nonzero(open & u64_not(r))) { return r; }
    var x = (r | ((u64_shl_1(r) | u64_shr_1(r)) & open)) & open;
    var p = open;
    x = x | (u64_shl_k(x, 1u) & p); p = p & u64_shl_k(p, 1u);
    x = x | (u64_shl_k(x, 2u) & p); p = p & u64_shl_k(p, 2u);
    x = x | (u64_shl_k(x, 4u) & p);
    if (w > 8u) {
        p = p & u64_shl_k(p, 4u); x = x | (u64_shl_k(x, 8u) & p);
        if (w > 16u) {
            p = p & u64_shl_k(p, 8u); x = x | (u64_shl_k(x, 16u) & p);
            p = p & u64_shl_k(p, 16u); x = x | (u64_shl_k(x, 32u) & p);
        }
    }
    p = open;
    x = x | (u64_shr_k(x, 1u) & p); p = p & u64_shr_k(p, 1u);
    x = x | (u64_shr_k(x, 2u) & p); p = p & u64_shr_k(p, 2u);
    x = x | (u64_shr_k(x, 4u) & p);
    if (w > 8u) {
        p = p & u64_shr_k(p, 4u); x = x | (u64_shr_k(x, 8u) & p);
        if (w > 16u) {
            p = p & u64_shr_k(p, 8u); x = x | (u64_shr_k(x, 16u) & p);
            p = p & u64_shr_k(p, 16u); x = x | (u64_shr_k(x, 32u) & p);
        }
    }
    return r | x;
}

fn fill_row_rng(rng_in: Lcg48, y: u32, w: u32, thresh: u32) -> U64LoHi {
    var rng = lcg_advance_n(rng_in, y * w);
    var lo = 0u; var hi = 0u;
    let w_lo = min(w, 32u);
    for (var x = 0u; x < w_lo; x = x + 1u) { if (lcg_next_bits24(&rng) < thresh) { lo = lo | (1u << x); } }
    for (var x = 32u; x < w; x = x + 1u) { if (lcg_next_bits24(&rng) < thresh) { hi = hi | (1u << (x - 32u)); } }
    return vec2<u32>(lo, hi);
}

fn round_f32_i32(v: f32) -> i32 {
    let f = floor(v);
    return i32(f) + select(0, 1, (v - f) >= 0.5);
}

fn correct_fill_lane0(w: u32, h: u32, fill_diff_in: i32, rng: ptr<function, Lcg48>) {
    var diff = fill_diff_in;
    if (diff == 0) { return; }
    let growing = diff < 0; let max_tries = (w * h + 9u) / 10u;
    let x_span = w - 2u; let y_span = h - 2u;
    while (diff != 0) {
        var px = 1u; var py = 1u; var tries = 0u;
        loop {
            px = lcg_next_int_bound(rng, x_span) + 1u;
            py = lcg_next_int_bound(rng, y_span) + 1u;
            tries = tries + 1u;
            if (u64_get_bit(wg_a[py], px) == growing || tries >= max_tries) { break; }
        }
        for (var ry = py - 1u; ry <= py + 1u; ry = ry + 1u) {
            for (var rx = px - 1u; rx <= px + 1u; rx = rx + 1u) {
                if (diff == 0) { break; }
                if (u64_get_bit(wg_a[ry], rx) != growing) {
                    wg_a[ry] = wg_a[ry] ^ u64_bit(rx);
                    diff = diff + select(-1, 1, growing);
                }
            }
            if (diff == 0) { break; }
        }
    }
}

@compute @workgroup_size(32, 1, 1)
fn gpu_patch_fill(@builtin(workgroup_id) wid3: vec3<u32>, @builtin(local_invocation_id) lid3: vec3<u32>) {
    let pid = wid3.x + wid3.y * dispatch_info.y;
    if (pid >= dispatch_info.x) { return; }
    let lane = lid3.x;
    let dims = jobs[pid].dims_packed;
    let w = dims & 0xFFu; let h = (dims >> 8u) & 0xFFu;
    let sx = (dims >> 16u) & 0xFFu; let sy = (dims >> 24u) & 0xFFu;
    let pstat = jobs[pid].params_status;
    let clust = pstat & 0xFFu; let flags = pstat & 0xFFFFu;
    let force = (flags & PATCH_FLAG_FORCE_FILL) != 0u;
    let check_conn = (flags & PATCH_FLAG_CHECK_CONNECTED) != 0u;
    let fill = jobs[pid].fill;
    let half_d = df64_two_sum(0.5, -fill).x * 0.5;
    let eff = select(fill, df64_two_sum(fill, half_d).x, force && clust > 0u);
    let thresh = u32(clamp(ceil(df64_two_prod(eff, 16777216.0).x), 0.0, 16777216.0));
    let rng_in_u64 = jobs[pid].rng_in;

    if (lane == 0u) {
        jobs[pid].fill_thresh_24bit = thresh;
        let ok = w >= 2u && w <= 64u && h >= 1u && h <= 64u && (!check_conn || (sx < w && sy < h));
        wg_valid = select(0u, 1u, ok); wg_clust = clust; wg_status = PATCH_STATUS_OK;
        if (!ok) { jobs[pid].rng_out = rng_in_u64; jobs[pid].params_status = flags | PATCH_STATUS_FALLBACK; }
    }
    if (workgroupUniformLoad(&wg_valid) == 0u) { return; }

    let rmask = u64_row_mask(w);
    let imask = rmask & u64_not(vec2<u32>(1u, 0u) | u64_bit(w - 1u));
    let rng0 = lcg_from_u64(rng_in_u64);
    for (var k = 0u; k < 2u; k = k + 1u) {
        let y = lane + k * 32u;
        if (y < h) { wg_a[y] = fill_row_rng(rng0, y, w, thresh); } else { wg_a[y] = vec2<u32>(0u, 0u); }
    }
    workgroupBarrier();

    let n_clust = workgroupUniformLoad(&wg_clust);
    for (var s = 0u; s < n_clust; s = s + 1u) {
        let from_a = (s & 1u) == 0u;
        for (var k = 0u; k < 2u; k = k + 1u) {
            let y = lane + k * 32u;
            if (y < h) {
                var ab = vec2<u32>(0u, 0u); if (y > 0u) { ab = select(wg_b[y - 1u], wg_a[y - 1u], from_a); }
                let md = select(wg_b[y], wg_a[y], from_a);
                var bl = vec2<u32>(0u, 0u); if (y + 1u < h) { bl = select(wg_b[y + 1u], wg_a[y + 1u], from_a); }
                let nr = smooth_row(y, h, ab, md, bl, imask, w);
                if (from_a) { wg_b[y] = nr; } else { wg_a[y] = nr; }
            }
        }
        workgroupBarrier();
    }
    if ((n_clust & 1u) == 1u) { wg_a[lane] = wg_b[lane]; wg_a[lane + 32u] = wg_b[lane + 32u]; workgroupBarrier(); }

    var my_pop = 0u;
    if (lane < h) { my_pop = countOneBits(wg_a[lane].x) + countOneBits(wg_a[lane].y); }
    if (lane + 32u < h) { my_pop = my_pop + countOneBits(wg_a[lane + 32u].x) + countOneBits(wg_a[lane + 32u].y); }
    wg_pop[lane] = my_pop;
    workgroupBarrier();

    if (lane == 0u) {
        var rng = lcg_advance_n(rng0, w * h);
        if (force && w > 2u && h > 2u) {
            var filled = 0u; for (var i = 0u; i < 32u; i = i + 1u) { filled = filled + wg_pop[i]; }
            correct_fill_lane0(w, h, i32(filled) - round_f32_i32(df64_two_prod(f32(w * h), fill).x), &rng);
        }
        wg_rng_out = lcg_to_u64(rng); wg_ctrl = select(0u, 1u, check_conn);
    }
    workgroupBarrier();

    if ((flags & PATCH_FLAG_APPLY_CLEAR_MASK) != 0u) {
        for (var k = 0u; k < 2u; k = k + 1u) {
            let y = lane + k * 32u;
            if (y < h) { wg_a[y] = wg_a[y] & u64_not(jobs[pid].rows[y]); }
        }
    }
    workgroupBarrier();

    if (workgroupUniformLoad(&wg_ctrl) != 0u) {
        for (var k = 0u; k < 2u; k = k + 1u) {
            let y = lane + k * 32u;
            wg_open[y] = select(vec2<u32>(0u, 0u), u64_not(wg_a[y]) & rmask, y < h);
            wg_b[y] = vec2<u32>(0u, 0u); wg_c[y] = vec2<u32>(0u, 0u);
        }
        workgroupBarrier();
        if (lane == 0u) { wg_b[sy] = flood_row(u64_bit(sx), wg_open[sy], w); wg_ctrl = 1u; }
        var parity = 0u;
        while (workgroupUniformLoad(&wg_ctrl) != 0u) {
            let from_b = (parity & 1u) == 0u; var chg = 0u; var miss = 0u;
            for (var k = 0u; k < 2u; k = k + 1u) {
                let y = lane + k * 32u;
                if (y < h) {
                    let op = wg_open[y]; let cur = select(wg_c[y], wg_b[y], from_b);
                    var ab = vec2<u32>(0u, 0u); if (y > 0u) { ab = select(wg_c[y - 1u], wg_b[y - 1u], from_b); }
                    var bl = vec2<u32>(0u, 0u); if (y + 1u < h) { bl = select(wg_c[y + 1u], wg_b[y + 1u], from_b); }
                    let nb = ab | bl;
                    let seed = ((nb | u64_shl_1(nb) | u64_shr_1(nb)) & op) & u64_not(cur);
                    var r = cur; if (u64_nonzero(seed)) { r = flood_row(cur | seed, op, w); chg = 1u; }
                    if (from_b) { wg_c[y] = r; } else { wg_b[y] = r; }
                    if (u64_nonzero(op & u64_not(r))) { miss = 1u; }
                }
            }
            wg_pop[lane] = chg | (miss << 1u);
            workgroupBarrier();
            if (lane == 0u) {
                var acc = 0u; for (var i = 0u; i < 32u; i = i + 1u) { acc = acc | wg_pop[i]; }
                if ((acc & 2u) == 0u) { wg_status = wg_status | PATCH_STATUS_CONNECTED; wg_ctrl = 0u; }
                else if ((acc & 1u) == 0u) { wg_ctrl = 0u; }
            }
            parity = parity + 1u;
        }
    }

    if (lane == 0u && (flags & PATCH_FLAG_CLEAN_DIAGONALS) != 0u) {
        for (var y = 0u; y + 1u < h; y = y + 1u) {
            let curr = wg_a[y]; let nxt = wg_a[y + 1u]; let act = curr & u64_not(nxt);
            let cl = u64_shr_1(act) & u64_not(curr);
            let cr = (u64_shl_1(act) & rmask) & u64_not(curr);
            wg_a[y + 1u] = nxt & u64_not(cl | cr);
        }
    }
    workgroupBarrier();

    for (var k = 0u; k < 2u; k = k + 1u) {
        let y = lane + k * 32u;
        jobs[pid].rows[y] = select(vec2<u32>(0u, 0u), wg_a[y], y < h);
    }
    if (lane == 0u) { jobs[pid].rng_out = wg_rng_out; jobs[pid].params_status = flags | wg_status; }
}
