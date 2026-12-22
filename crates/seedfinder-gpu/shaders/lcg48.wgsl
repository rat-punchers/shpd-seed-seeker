// Pure baseline WGSL 1.0 bit-exact 48-bit JavaRandom LCG, 64-bit MX3 scrambler,
// DepthSeedStream, FastRem31, and 24-bit LUT chances helpers (zero u64 extension).
// Requires `abi_types.wgsl` (`U64LoHi`, `luts`) to be prepended.

alias Lcg48 = vec3<u32>;
const LCG_MULT: vec3<u32> = vec3<u32>(0xE66Du, 0xDEECu, 0x0005u);
const LCG_ADD: vec3<u32> = vec3<u32>(0x000Bu, 0x0000u, 0x0000u);

fn u64_add_u32(v: U64LoHi, delta: u32) -> U64LoHi {
    let lo = v.x + delta;
    return vec2<u32>(lo, v.y + select(0u, 1u, lo < v.x));
}

fn lcg_from_u64(v: U64LoHi) -> Lcg48 {
    return vec3<u32>(v.x & 0xFFFFu, v.x >> 16u, v.y & 0xFFFFu);
}

fn lcg_to_u64(r: Lcg48) -> U64LoHi {
    return vec2<u32>(r.x | (r.y << 16u), r.z & 0xFFFFu);
}

fn lcg_new(seed: U64LoHi) -> Lcg48 {
    return vec3<u32>(
        (seed.x & 0xFFFFu) ^ 0xE66Du,
        (seed.x >> 16u) ^ 0xDEECu,
        (seed.y & 0xFFFFu) ^ 0x0005u,
    );
}

// Exact 48-bit affine step `(r * m + a) mod 2^48` in 3x16-bit limbs.
fn lcg_step_limbs(r: Lcg48, m: vec3<u32>, a: vec3<u32>) -> Lcg48 {
    let p0 = r.x * m.x + a.x;
    let n0 = p0 & 0xFFFFu;
    let c0 = p0 >> 16u;
    let t1a = r.x * m.y;
    let t1b = r.y * m.x;
    let s1 = (t1a & 0xFFFFu) + (t1b & 0xFFFFu) + c0 + a.y;
    let n1 = s1 & 0xFFFFu;
    let c1 = (t1a >> 16u) + (t1b >> 16u) + (s1 >> 16u);
    let n2 = (r.x * m.z + r.y * m.y + r.z * m.x + c1 + a.z) & 0xFFFFu;
    return vec3<u32>(n0, n1, n2);
}

fn lcg_step(r: Lcg48) -> Lcg48 {
    return lcg_step_limbs(r, LCG_MULT, LCG_ADD);
}

fn lcg_apply_jump(r: Lcg48, j: array<u32, 4>) -> Lcg48 {
    return lcg_step_limbs(
        r,
        lcg_from_u64(vec2<u32>(j[0], j[1])),
        lcg_from_u64(vec2<u32>(j[2], j[3])),
    );
}

fn lcg_advance_pow2(r: Lcg48, exp: u32) -> Lcg48 {
    return lcg_apply_jump(r, luts.jump_pow2[exp]);
}

fn lcg_advance_n(r: Lcg48, steps: u32) -> Lcg48 {
    if (steps == 0u) { return r; }
    if (steps <= 32u) { return lcg_apply_jump(r, luts.jump_32[steps - 1u]); }
    var state = r;
    var rem = steps;
    var bit = 0u;
    while (rem != 0u) {
        if ((rem & 1u) != 0u) {
            state = lcg_apply_jump(state, luts.jump_pow2[bit]);
        }
        rem = rem >> 1u;
        bit = bit + 1u;
    }
    return state;
}

fn lcg_peek_bits24(r: Lcg48) -> u32 { return (r.z << 8u) | (r.y >> 8u); }
fn lcg_peek_bits31(r: Lcg48) -> u32 { return (r.z << 15u) | (r.y >> 1u); }
fn lcg_peek_bits32(r: Lcg48) -> u32 { return (r.z << 16u) | r.y; }

fn lcg_next_bits(rng: ptr<function, Lcg48>, bits: u32) -> u32 {
    *rng = lcg_step(*rng);
    return lcg_peek_bits32(*rng) >> (32u - bits);
}

fn lcg_next_bits24(rng: ptr<function, Lcg48>) -> u32 {
    *rng = lcg_step(*rng);
    return lcg_peek_bits24(*rng);
}

fn lcg_next_bits31(rng: ptr<function, Lcg48>) -> u32 {
    *rng = lcg_step(*rng);
    return lcg_peek_bits31(*rng);
}

fn lcg_next_bits32(rng: ptr<function, Lcg48>) -> u32 {
    *rng = lcg_step(*rng);
    return lcg_peek_bits32(*rng);
}

// Exact Java `nextLong()` including sign-extension of low 32-bit word.
fn lcg_next_i64(rng: ptr<function, Lcg48>) -> U64LoHi {
    let hi = lcg_next_bits32(rng);
    let lo = lcg_next_bits32(rng);
    return vec2<u32>(lo, hi - select(0u, 1u, (lo & 0x80000000u) != 0u));
}

fn lcg_next_float(rng: ptr<function, Lcg48>) -> f32 {
    return f32(lcg_next_bits24(rng)) * (1.0 / 16777216.0);
}

fn lcg_next_bool(rng: ptr<function, Lcg48>) -> bool {
    return lcg_next_bits(rng, 1u) != 0u;
}

// Exact 64-bit multiply by MX3_MULTIPLIER = 0xBEA2_25F9_EB34_556D in 4x16-bit limbs.
fn u64_mul_mx3(a: U64LoHi) -> U64LoHi {
    let a0 = a.x & 0xFFFFu;
    let a1 = a.x >> 16u;
    let a2 = a.y & 0xFFFFu;
    let a3 = a.y >> 16u;
    let p0 = a0 * 0x556Du;
    let r0 = p0 & 0xFFFFu;
    let c0 = p0 >> 16u;
    let t10 = a0 * 0xEB34u;
    let t11 = a1 * 0x556Du;
    let s1 = (t10 & 0xFFFFu) + (t11 & 0xFFFFu) + c0;
    let r1 = s1 & 0xFFFFu;
    let c1 = (t10 >> 16u) + (t11 >> 16u) + (s1 >> 16u);
    let t20 = a0 * 0x25F9u;
    let t21 = a1 * 0xEB34u;
    let t22 = a2 * 0x556Du;
    let s2 = (t20 & 0xFFFFu) + (t21 & 0xFFFFu) + (t22 & 0xFFFFu) + (c1 & 0xFFFFu);
    let r2 = s2 & 0xFFFFu;
    let c2 = (t20 >> 16u) + (t21 >> 16u) + (t22 >> 16u) + (c1 >> 16u) + (s2 >> 16u);
    let r3 = (a0 * 0xBEA2u + a1 * 0x25F9u + a2 * 0xEB34u + a3 * 0x556Du + c2) & 0xFFFFu;
    return vec2<u32>(r0 | (r1 << 16u), r2 | (r3 << 16u));
}

// Exact Shattered Pixel Dungeon MX3 seed pre-scrambler (`rng::scramble_seed`).
fn mx3_scramble(seed: U64LoHi) -> U64LoHi {
    var v = seed;
    v.x = v.x ^ v.y;
    v = u64_mul_mx3(v);
    v.x = v.x ^ ((v.x >> 29u) | (v.y << 3u));
    v.y = v.y ^ (v.y >> 29u);
    v = u64_mul_mx3(v);
    v.x = v.x ^ v.y;
    v = u64_mul_mx3(v);
    v.x = v.x ^ ((v.x >> 29u) | (v.y << 3u));
    v.y = v.y ^ (v.y >> 29u);
    return v;
}

fn lcg_new_scrambled(seed: U64LoHi) -> Lcg48 {
    return lcg_new(mx3_scramble(seed));
}

struct DepthSeedStream {
    rng: Lcg48,
    next_depth: u32,
}

fn depth_stream_new(dungeon_seed: U64LoHi) -> DepthSeedStream {
    return DepthSeedStream(lcg_new_scrambled(dungeon_seed), 0u);
}

fn depth_stream_next(s: ptr<function, DepthSeedStream>, depth: u32) -> U64LoHi {
    let skip = depth - (*s).next_depth;
    if (skip > 0u) {
        if (skip < 64u) {
            (*s).rng = lcg_apply_jump((*s).rng, luts.depth_pair_jump[skip]);
        } else {
            (*s).rng = lcg_advance_n((*s).rng, skip * 2u);
        }
    }
    (*s).next_depth = depth + 1u;
    var rng = (*s).rng;
    let out = lcg_next_i64(&rng);
    (*s).rng = rng;
    return out;
}

fn seed_for_depth(dungeon_seed: U64LoHi, depth: u32, branch: u32) -> U64LoHi {
    let look_ahead = depth + 30u * branch;
    var rng = lcg_new_scrambled(dungeon_seed);
    if (look_ahead < 64u) {
        rng = lcg_apply_jump(rng, luts.depth_pair_jump[look_ahead]);
    } else {
        rng = lcg_advance_n(rng, look_ahead * 2u);
    }
    return lcg_next_i64(&rng);
}

// Exact high 32 bits of `u32 * u32` via 16-bit split (zero overflow).
fn umulhi_u32(a: u32, b: u32) -> u32 {
    let a0 = a & 0xFFFFu;
    let a1 = a >> 16u;
    let b0 = b & 0xFFFFu;
    let b1 = b >> 16u;
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 16u) + (p01 & 0xFFFFu) + (p10 & 0xFFFFu);
    return p11 + (p01 >> 16u) + (p10 >> 16u) + (mid >> 16u);
}

// Division-free 31-bit remainder for `0 <= x < 2^31` and non-pow2 `3 <= d <= 64`.
fn fast_rem31(x: u32, d: u32) -> u32 {
    let e = luts.fast_rem31[d];
    let q = umulhi_u32(x, e[1]) >> (e[2] - 32u);
    return x - q * d;
}

fn lcg_next_int_bound(rng: ptr<function, Lcg48>, bound: u32) -> u32 {
    if (bound <= 1u) {
        if (bound == 1u) { let _u = lcg_next_bits31(rng); }
        return 0u;
    }
    if ((bound & (bound - 1u)) == 0u) {
        return lcg_next_bits31(rng) >> (31u - countTrailingZeros(bound));
    }
    if (bound <= 64u) {
        let e = luts.fast_rem31[bound];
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
    var out = 0u;
    loop {
        let bits = lcg_next_bits31(rng);
        let val = bits % bound;
        if (((bits - val + (bound - 1u)) & 0x80000000u) == 0u) {
            out = val;
            break;
        }
    }
    return out;
}

fn lcg_next_int_range(rng: ptr<function, Lcg48>, min_v: i32, max_v: i32) -> i32 {
    let span = max_v - min_v + 1;
    if (span <= 0) { return min_v; }
    return min_v + i32(lcg_next_int_bound(rng, u32(span)));
}

fn lcg_normal_int_range(rng: ptr<function, Lcg48>, min_v: i32, max_v: i32) -> i32 {
    let f0 = lcg_next_float(rng);
    let f1 = lcg_next_float(rng);
    return min_v + i32((f0 + f1) * f32(max_v - min_v + 1) * 0.5);
}

fn chances_24bit_4(u: u32, t: array<u32, 4>) -> u32 {
    var idx = 0u;
    for (var i = 0u; i < 4u; i = i + 1u) { idx = idx + select(0u, 1u, u >= t[i]); }
    return idx;
}

fn chances_24bit_8(u: u32, t: array<u32, 8>) -> u32 {
    var idx = 0u;
    for (var i = 0u; i < 8u; i = i + 1u) { idx = idx + select(0u, 1u, u >= t[i]); }
    return idx;
}

fn chances_24bit_16(u: u32, t: array<u32, 16>) -> u32 {
    var idx = 0u;
    for (var i = 0u; i < 16u; i = i + 1u) { idx = idx + select(0u, 1u, u >= t[i]); }
    return idx;
}
