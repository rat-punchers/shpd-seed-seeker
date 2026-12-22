// Pure baseline WGSL 1.0 Stage-A preflight shared types, fast-math-immune
// integer `chances` helpers, floor-prelude RNG, and `RunInit` skip primitives.
// Requires `abi_types.wgsl` and `lcg48.wgsl` to be prepended.

// Host-uploaded preflight batch descriptor (304 B, 16B-aligned std430).
struct PreflightParams {
    header: FlatSeedBatchHeader,
    query: FlatPreflightQuery,
    pack_flags: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

// Writable stream-compaction output buffer (`count` + compacted seed records).
struct CompactionBuf {
    count: atomic<u32>,
    items: array<u32>,
}

// Read-only view of a previously compacted buffer for Pass 1B / Pass 2 / Pass 3.
struct CompactionBufRead {
    count: u32,
    items: array<u32>,
}

// Pure-u32 IEEE-754 round-to-nearest-even to 24 significand bits (immune to
// Metal 4 fast-math). For `u in 0..2^24` and integer `sum <= 100`,
// `rn24_u32(u * sum) >> 24u` equals `floor(((u as f32) / 2^24) * (sum as f32))`
// bit-for-bit across all 16,777,216 outputs of `JavaRandom::next_bits(24)`.
fn rn24_u32(p: u32) -> u32 {
    if (p < (1u << 24u)) {
        return p;
    }
    let shift = (31u - countLeadingZeros(p)) - 23u;
    let mask = (1u << shift) - 1u;
    let half = 1u << (shift - 1u);
    let rem = p & mask;
    let lsb = (p >> shift) & 1u;
    let round_up = (rem > half) || (rem == half && lsb == 1u);
    return (p & (~mask)) + select(0u, 1u << shift, round_up);
}

// Exact `RandomStack::chances(&[w0, w1, w2])` for small integer weights.
fn chances_u32_3(u: u32, w0: u32, w1: u32, w2: u32) -> u32 {
    let sum = w0 + w1 + w2;
    let q = rn24_u32(u * sum) >> 24u;
    if (q < w0) {
        return 0u;
    }
    if (q < w0 + w1) {
        return 1u;
    }
    return 2u;
}

// Fast-skips `groups` 12-element appearance permutations (`bounds 12..=1`),
// matching `run::skip_appearance_groups` with exact fallback on rare rejection.
fn skip_appearance_groups(rng: ptr<function, Lcg48>, groups: u32) {
    // Packed 4-bit jump_32 indices for the 8 non-power-of-two bounds in 12..=1:
    // (0, 1, 2, 3, 5, 6, 7, 9) -> 0x97653210u (zero thread-local array).
    var s = *rng;
    var max_b = 0u;
    for (var g = 0u; g < groups; g = g + 1u) {
        for (var k = 0u; k < 8u; k = k + 1u) {
            let idx = (0x97653210u >> (k * 4u)) & 0xFu;
            let jumped = lcg_apply_jump(s, luts.jump_32[idx]);
            max_b = max(max_b, lcg_peek_bits31(jumped));
        }
        s = lcg_apply_jump(s, luts.jump_32[11u]);
    }
    if (max_b < 0x7FFFFFF8u) {
        *rng = s;
        return;
    }
    var exact = *rng;
    for (var g = 0u; g < groups; g = g + 1u) {
        for (var rem = 12u; rem >= 1u; rem = rem - 1u) {
            let _v = lcg_next_int_bound(&exact, rem);
        }
    }
    *rng = exact;
}

// Advances RNG past `Collections.shuffle` of a length-`n` list (`bounds n..=2`).
// Fast-skips without division/LUT reads when no draw can hit Java's modulo
// rejection threshold (`2^31 - (2^31 % len) > 2^31 - n`), falling back to the
// exact loop on the rare (~1e-8) boundary case.
fn skip_shuffle_list(rng: ptr<function, Lcg48>, n: u32) {
    var s = *rng;
    var max_b = 0u;
    for (var i = 1u; i < n; i = i + 1u) {
        s = lcg_step(s);
        max_b = max(max_b, lcg_peek_bits31(s));
    }
    if (max_b < (0x80000000u - n)) {
        *rng = s;
        return;
    }
    var exact = *rng;
    for (var len = n; len >= 2u; len = len - 1u) {
        let _v = lcg_next_int_bound(&exact, len);
    }
    *rng = exact;
}

struct LimitedState {
    strength: u32,
    upgrade: u32,
    stylus: u32,
    labs: u32,
    flags: u32, // bit 0: ench_stone, bit 1: intuition, bit 2: catalyst
}

fn limited_new() -> LimitedState {
    return LimitedState(0u, 0u, 0u, 0u, 0u);
}

// Mirrors `LimitedDrops::roll_for_floor` for regular depths `1..=24`.
fn limited_roll_for_floor(
    lim: ptr<function, LimitedState>,
    depth: u32,
    rng: ptr<function, Lcg48>,
) {
    let region = depth / 5u;
    let floor = depth % 5u;

    let str_quota = (region + 1u) * 2u;
    if ((*lim).strength < str_quota) {
        let left = str_quota - (*lim).strength;
        var target_left = 2u - (floor >> 1u);
        if ((floor & 1u) == 1u && lcg_next_int_bound(rng, 2u) == 0u) {
            target_left = target_left - 1u;
        }
        if (target_left < left) {
            (*lim).strength = (*lim).strength + 1u;
        }
    }

    let upg_quota = (region + 1u) * 3u;
    if ((*lim).upgrade < upg_quota) {
        let left = upg_quota - (*lim).upgrade;
        if (lcg_next_int_bound(rng, 5u - floor) < left) {
            (*lim).upgrade = (*lim).upgrade + 1u;
        }
    }

    let sty_quota = region + 1u;
    if ((*lim).stylus < sty_quota) {
        let left = sty_quota - (*lim).stylus;
        if (lcg_next_int_bound(rng, 5u - floor) < left) {
            (*lim).stylus = (*lim).stylus + 1u;
        }
    }

    if (((*lim).flags & 1u) == 0u && region >= 1u) {
        var fv = depth - 5u;
        if (fv > 4u) {
            fv = fv - 1u;
        }
        if (lcg_next_int_bound(rng, 9u - fv) == 0u) {
            (*lim).flags = (*lim).flags | 1u;
        }
    }

    if (depth < 5u && ((*lim).flags & 2u) == 0u) {
        if (lcg_next_int_bound(rng, 4u - depth) == 0u) {
            (*lim).flags = (*lim).flags | 2u;
        }
    }

    if (depth < 5u && ((*lim).flags & 4u) == 0u) {
        if (lcg_next_int_bound(rng, 4u - depth) == 0u) {
            (*lim).flags = (*lim).flags | 4u;
        }
    }
}

// Mirrors `level_prelude::roll_feeling` under the no-trinket preflight stream.
fn roll_feeling_u32(depth: u32, rng: ptr<function, Lcg48>) -> u32 {
    if (depth <= 1u) {
        return 0u;
    }
    let r = lcg_next_int_bound(rng, 14u);
    if (r < 7u) {
        return r + 1u;
    }
    *rng = lcg_advance_n(*rng, 2u);
    return 0u;
}
