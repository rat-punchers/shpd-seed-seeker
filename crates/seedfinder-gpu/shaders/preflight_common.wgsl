// Pure baseline WGSL 1.0 Stage-A preflight shared types, fast-math-immune
// integer `chances` helpers, and `RunInit` RNG primitives.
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

// Read-only view of a previously compacted buffer for Pass 2 / Pass 3.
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

// Reads byte `idx` from a little-endian packed `array<u32, 8>`.
fn byte_from_u32_8(words: array<u32, 8>, idx: u32) -> u32 {
    var w = words;
    return (w[idx >> 2u] >> ((idx & 3u) * 8u)) & 0xFFu;
}

// Fast-skips `groups` 12-element appearance permutations (`bounds 12..=1`),
// matching `run::skip_appearance_groups` with exact fallback on rare rejection.
fn skip_appearance_groups(rng: ptr<function, Lcg48>, groups: u32) {
    var non_pow2 = array<u32, 8>(0u, 1u, 2u, 3u, 5u, 6u, 7u, 9u);
    var s = *rng;
    var max_b = 0u;
    for (var g = 0u; g < groups; g = g + 1u) {
        for (var k = 0u; k < 8u; k = k + 1u) {
            let jumped = lcg_apply_jump(s, luts.jump_32[non_pow2[k]]);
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

// Draws the 3rd appearance permutation (`RingGems`) into 3 LE-packed `u32`s.
fn draw_ring_gems_packed(rng: ptr<function, Lcg48>) -> array<u32, 3> {
    skip_appearance_groups(rng, 2u);
    var avail = array<u32, 12>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u, 9u, 10u, 11u);
    var out = array<u32, 3>(0u, 0u, 0u);
    var rem = 12u;
    for (var i = 0u; i < 12u; i = i + 1u) {
        let pick = lcg_next_int_bound(rng, rem);
        let gem = avail[pick];
        out[i >> 2u] = out[i >> 2u] | (gem << ((i & 3u) * 8u));
        for (var m = pick; m + 1u < rem; m = m + 1u) {
            avail[m] = avail[m + 1u];
        }
        rem = rem - 1u;
    }
    return out;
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

// Mirrors `SpecialRoom.initForRun()`, returning 19 interleaved room IDs
// (`0..9` = EquipmentSpecialRoom, `9..19` = ConsumableSpecialRoom).
fn init_special_rooms(rng: ptr<function, Lcg48>) -> array<u32, 19> {
    var eq = array<u32, 9>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u);
    for (var len = 9u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let tmp = eq[len - 1u];
        eq[len - 1u] = eq[other];
        eq[other] = tmp;
    }
    var co = array<u32, 10>(9u, 10u, 11u, 12u, 13u, 14u, 15u, 16u, 17u, 18u);
    for (var len = 10u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let tmp = co[len - 1u];
        co[len - 1u] = co[other];
        co[other] = tmp;
    }
    var run_sp: array<u32, 19>;
    run_sp[0] = co[0];
    for (var i = 0u; i < 9u; i = i + 1u) {
        run_sp[1u + i * 2u] = eq[i];
        run_sp[2u + i * 2u] = co[i + 1u];
    }
    return run_sp;
}

// Mirrors the 5 region-secret draws in `SecretRoom.initForRun()` using exact
// integer 24-bit thresholds (`0.0, 0.25, 0.5, 0.75, 0.0`).
fn init_region_secrets(rng: ptr<function, Lcg48>) -> array<u32, 5> {
    var base_v = array<u32, 5>(2u, 2u, 2u, 2u, 3u);
    var extra_t = array<u32, 5>(0u, 0x400000u, 0x800000u, 0xC00000u, 0u);
    var out: array<u32, 5>;
    for (var i = 0u; i < 5u; i = i + 1u) {
        let u = lcg_next_bits24(rng);
        out[i] = base_v[i] + select(0u, 1u, u < extra_t[i]);
    }
    return out;
}

// Mirrors `SecretRoom.initForRun()` list shuffle (`0..12`), packed into 3 `u32`s.
fn init_run_secrets_packed(rng: ptr<function, Lcg48>) -> array<u32, 3> {
    var sec = array<u32, 12>(0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u, 9u, 10u, 11u);
    for (var len = 12u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let tmp = sec[len - 1u];
        sec[len - 1u] = sec[other];
        sec[other] = tmp;
    }
    var out = array<u32, 3>(0u, 0u, 0u);
    for (var i = 0u; i < 12u; i = i + 1u) {
        out[i >> 2u] = out[i >> 2u] | (sec[i] << ((i & 3u) * 8u));
    }
    return out;
}
