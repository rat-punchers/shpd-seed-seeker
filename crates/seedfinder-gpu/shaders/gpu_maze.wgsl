// Stage-B GPU Maze (`FlatMazeJob` in-place).
// Pure baseline WGSL 1.0 (no subgroups). Workgroup RAM: 64 * 28 * 8 B = 14 KiB <= 28 KiB.

@group(1) @binding(0) var<storage, read_write> jobs: array<FlatMazeJob>;
@group(1) @binding(1) var<uniform> dispatch_info: vec4<u32>;

var<workgroup> wg_cols: array<array<U64LoHi, 28>, 64>;

fn u64_shl(v: U64LoHi, s: u32) -> U64LoHi {
    return vec2<u32>(v.x << s, (v.y << s) | (v.x >> (32u - s)));
}

fn u64_shr(v: U64LoHi, s: u32) -> U64LoHi {
    return vec2<u32>((v.x >> s) | (v.y << (32u - s)), v.y >> s);
}

fn col_get_bit(c: U64LoHi, y: u32) -> bool {
    return ((select(c.x, c.y, y >= 32u) >> (y & 31u)) & 1u) != 0u;
}

fn col_set_bit(lid: u32, x: u32, y: u32) {
    let bit = 1u << (y & 31u);
    if (y < 32u) {
        wg_cols[lid][x].x = wg_cols[lid][x].x | bit;
    } else {
        wg_cols[lid][x].y = wg_cols[lid][x].y | bit;
    }
}

fn col_get_3bits(c: U64LoHi, s: u32) -> u32 {
    if (s <= 29u) { return (c.x >> s) & 7u; }
    if (s >= 32u) { return (c.y >> (s - 32u)) & 7u; }
    return ((c.x >> s) | (c.y << (32u - s))) & 7u;
}

fn valid_move_v(lid: u32, w: i32, h: i32, x: i32, y: i32, dy: i32) -> bool {
    if (x <= 0 || x >= w - 1) { return false; }
    let y1 = y + dy;
    let y2 = y1 + dy;
    if (y1 <= 0 || y1 >= h - 1 || y2 <= 0 || y2 >= h - 1) { return false; }
    let ux = u32(x);
    let m = wg_cols[lid][ux - 1u] | wg_cols[lid][ux] | wg_cols[lid][ux + 1u];
    return !col_get_bit(m, u32(y1)) && !col_get_bit(m, u32(y2));
}

fn valid_move_h(lid: u32, w: i32, h: i32, x: i32, y: i32, dx: i32) -> bool {
    if (y <= 0 || y >= h - 1) { return false; }
    let x1 = x + dx;
    let x2 = x1 + dx;
    if (x1 <= 0 || x1 >= w - 1 || x2 <= 0 || x2 >= w - 1) { return false; }
    let s = u32(y - 1);
    return (col_get_3bits(wg_cols[lid][u32(x1)], s) | col_get_3bits(wg_cols[lid][u32(x2)], s)) == 0u;
}

fn maze_has_any_valid(lid: u32, w: u32, interior: U64LoHi) -> bool {
    for (var x = 0u; x < w; x = x + 1u) {
        var mask = vec2<u32>(0u, 0u);
        if (x > 0u && x + 1u < w) {
            let u = wg_cols[lid][x - 1u] | wg_cols[lid][x] | wg_cols[lid][x + 1u];
            let clr = vec2<u32>(~u.x & interior.x, ~u.y & interior.y);
            mask = mask | (u64_shl(clr, 1u) & u64_shl(clr, 2u)) | (u64_shr(clr, 1u) & u64_shr(clr, 2u));
        }
        if (x + 3u < w) {
            let u = wg_cols[lid][x + 1u] | wg_cols[lid][x + 2u];
            let clr = vec2<u32>(~u.x, ~u.y);
            mask = mask | (clr & u64_shl(clr, 1u) & u64_shr(clr, 1u) & interior);
        }
        if (x >= 3u) {
            let u = wg_cols[lid][x - 1u] | wg_cols[lid][x - 2u];
            let clr = vec2<u32>(~u.x, ~u.y);
            mask = mask | (clr & u64_shl(clr, 1u) & u64_shr(clr, 1u) & interior);
        }
        let v = wg_cols[lid][x] & mask;
        if ((v.x | v.y) != 0u) { return true; }
    }
    return false;
}

fn fast_bound_draw(rng: ptr<function, Lcg48>, bound: u32, is_pow2: bool, p2s: u32, e: array<u32, 4>) -> u32 {
    if (is_pow2) {
        return lcg_next_bits31(rng) >> p2s;
    }
    let recip = e[1];
    let shift_hi = e[2] - 32u;
    let limit = e[3];
    var out = 0u;
    loop {
        let bits = lcg_next_bits31(rng);
        if (bits < limit) {
            out = bits - (umulhi_u32(bits, recip) >> shift_hi) * bound;
            break;
        }
    }
    return out;
}

fn skip_maze_dirs(rng: ptr<function, Lcg48>, j2_m: Lcg48, j2_a: Lcg48) {
    let s2 = lcg_step_limbs(*rng, j2_m, j2_a);
    if (lcg_peek_bits31(s2) < 2147483646u) {
        *rng = lcg_step(s2);
    } else {
        let _a = lcg_next_int_bound(rng, 4u);
        let _b = lcg_next_int_bound(rng, 3u);
        let _c = lcg_next_int_bound(rng, 2u);
    }
}

@compute @workgroup_size(64, 1, 1)
fn gpu_maze(@builtin(global_invocation_id) gid3: vec3<u32>, @builtin(local_invocation_id) lid3: vec3<u32>) {
    let gid = gid3.x;
    if (gid >= dispatch_info.x) { return; }
    let lid = lid3.x;

    let w_i = jobs[gid].width;
    let h_i = jobs[gid].height;
    let flags = jobs[gid].status_flags & 0xFFFFu;
    let rng_in = jobs[gid].rng_in;
    if (w_i < 3 || w_i > 28 || h_i < 3 || h_i > 64) {
        jobs[gid].rng_out = rng_in;
        jobs[gid].status_flags = flags | MAZE_STATUS_FALLBACK;
        return;
    }
    let w = u32(w_i);
    let h = u32(h_i);

    if ((flags & MAZE_FLAG_PREINIT) != 0u) {
        for (var x = 0u; x < w; x = x + 1u) { wg_cols[lid][x] = jobs[gid].cols[x]; }
    } else {
        var full = vec2<u32>(0xFFFFFFFFu, 0xFFFFFFFFu);
        if (h < 32u) { full = vec2<u32>((1u << h) - 1u, 0u); }
        else if (h < 64u) { full = vec2<u32>(0xFFFFFFFFu, (1u << (h - 32u)) - 1u); }
        var edges = vec2<u32>(1u, 0u);
        if (h < 33u) { edges.x = 1u | (1u << (h - 1u)); }
        else { edges.y = 1u << (h - 33u); }
        wg_cols[lid][0] = full;
        for (var x = 1u; x + 1u < w; x = x + 1u) { wg_cols[lid][x] = edges; }
        wg_cols[lid][w - 1u] = full;
    }

    var int_lo = 0xFFFFFFFEu;
    if (h - 1u < 32u) { int_lo = ((1u << (h - 1u)) - 1u) & 0xFFFFFFFEu; }
    var int_hi = 0u;
    if (h > 33u) { int_hi = (1u << (h - 33u)) - 1u; }
    let interior = vec2<u32>(int_lo, int_hi);

    let x_e = luts.fast_rem31[w];
    let y_e = luts.fast_rem31[h];
    let x_pow2 = (w & (w - 1u)) == 0u;
    let y_pow2 = (h & (h - 1u)) == 0u;
    let x_p2s = 31u - countTrailingZeros(w);
    let y_p2s = 31u - countTrailingZeros(h);
    let j2 = luts.jump_32[1];
    let j2_m = lcg_from_u64(vec2<u32>(j2[0], j2[1]));
    let j2_a = lcg_from_u64(vec2<u32>(j2[2], j2[3]));

    var rng = lcg_from_u64(rng_in);
    var saturated = !maze_has_any_valid(lid, w, interior);
    var fails = 0u;

    while (!saturated && fails < 2500u) {
        var px = 0u;
        var py = 0u;
        loop {
            px = fast_bound_draw(&rng, w, x_pow2, x_p2s, x_e);
            py = fast_bound_draw(&rng, h, y_pow2, y_p2s, y_e);
            if (col_get_bit(wg_cols[lid][px], py)) { break; }
        }
        var x = i32(px);
        var y = i32(py);
        let vn = valid_move_v(lid, w_i, h_i, x, y, -1);
        let ve = valid_move_h(lid, w_i, h_i, x, y, 1);
        let vs = valid_move_v(lid, w_i, h_i, x, y, 1);
        let vw = valid_move_h(lid, w_i, h_i, x, y, -1);

        var dx = 0;
        var dy = 0;
        var ok = false;
        if (!(vn || ve || vs)) {
            skip_maze_dirs(&rng, j2_m, j2_a);
            if (vw) { dx = -1; ok = true; }
        } else if (lcg_next_int_bound(&rng, 4u) == 0u && vn) {
            dy = -1; ok = true;
        } else if (lcg_next_int_bound(&rng, 3u) == 0u && ve) {
            dx = 1; ok = true;
        } else if (lcg_next_int_bound(&rng, 2u) == 0u && vs) {
            dy = 1; ok = true;
        } else if (vw) {
            dx = -1; ok = true;
        }

        if (!ok) {
            fails = fails + 1u;
            continue;
        }
        fails = 0u;
        var moves = 0u;
        loop {
            x = x + dx;
            y = y + dy;
            col_set_bit(lid, u32(x), u32(y));
            moves = moves + 1u;
            if (lcg_next_int_bound(&rng, moves) != 0u) { break; }
            let cont = select(valid_move_v(lid, w_i, h_i, x, y, dy), valid_move_h(lid, w_i, h_i, x, y, dx), dy == 0);
            if (!cont) { break; }
        }
        saturated = !maze_has_any_valid(lid, w, interior);
    }

    if (saturated) {
        for (var rem = fails; rem < 2500u; rem = rem + 1u) {
            loop {
                let px = fast_bound_draw(&rng, w, x_pow2, x_p2s, x_e);
                let py = fast_bound_draw(&rng, h, y_pow2, y_p2s, y_e);
                if (col_get_bit(wg_cols[lid][px], py)) { break; }
            }
            skip_maze_dirs(&rng, j2_m, j2_a);
        }
    }

    for (var x = 0u; x < w; x = x + 1u) { jobs[gid].cols[x] = wg_cols[lid][x]; }
    for (var x = w; x < 28u; x = x + 1u) { jobs[gid].cols[x] = vec2<u32>(0u, 0u); }
    jobs[gid].rng_out = lcg_to_u64(rng);
    jobs[gid].status_flags = flags | MAZE_STATUS_OK;
}
