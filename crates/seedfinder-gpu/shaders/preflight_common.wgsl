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

// Read-only view of a previously compacted buffer for Pass 1B / Pass 2.
struct CompactionBufRead {
    count: u32,
    items: array<u32>,
}

const LCG_JUMP2_M: vec3<u32> = vec3<u32>(0x0A69u, 0xB460u, 0xBB20u);
const LCG_JUMP2_A: vec3<u32> = vec3<u32>(0xE6BAu, 0x942Du, 0x0040u);
const LCG_JUMP70_M: vec3<u32> = vec3<u32>(0xC8F9u, 0x45BCu, 0xC967u);
const LCG_JUMP70_A: vec3<u32> = vec3<u32>(0x019Eu, 0x8D00u, 0xCF66u);
const PREFIX70_RETRY_THRESHOLD: u32 = 0xFFFEFFF1u;

// Pure-u32 branchless IEEE-754 rounding helper (immune to Metal 4 fast-math).
// For `u in 0..2^24` and integer `sum <= 100`,
// `rn24_u32(u * sum) >> 24u` equals `floor(((u as f32) / 2^24) * (sum as f32))`
// bit-for-bit across all 16,777,216 outputs of `JavaRandom::next_bits(24)`.
fn rn24_u32(p: u32) -> u32 {
    return p + (0x80u >> countLeadingZeros(p | 1u));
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

// Advances `init_rng` past the 70-draw RunInit prefix before `trinket_seed`.
// Mirrors `trinkets/offers/retry.rs`: checks all 43 non-power-of-two shuffle
// draws in 32-bit carry-widened arithmetic and applies a single 70-draw jump
// when no retry is possible, falling back to exact skip loops otherwise.
fn skip_to_trinket_seed(rng: ptr<function, Lcg48>) {
    let r = *rng;
    let lo = r.x;
    let hi = (r.z << 16u) | r.y;
    var max_hi = 0u;
    max_hi = max(max_hi, hi * 0xDEECE66Du + lo * 0x0005DEECu + 0x00000000u);
    max_hi = max(max_hi, hi * 0xB4600A69u + lo * 0xBB20B460u + 0x0040942Du);
    max_hi = max(max_hi, hi * 0xBD0AC4B5u + lo * 0xD498BD0Au + 0x0AA8544Eu);
    max_hi = max(max_hi, hi * 0x772C5F11u + lo * 0x32EB772Cu + 0x2D3873C4u);
    max_hi = max(max_hi, hi * 0x3749A7F9u + lo * 0x45D73749u + 0x17617168u);
    max_hi = max(max_hi, hi * 0x7ED23B05u + lo * 0x37BC7ED2u + 0x17A0D192u);
    max_hi = max(max_hi, hi * 0x9F259F21u + lo * 0x75489F25u + 0x7CBA449Au);
    max_hi = max(max_hi, hi * 0x9F058E89u + lo * 0x121F9F05u + 0x7455BFB5u);
    max_hi = max(max_hi, hi * 0x6668AADDu + lo * 0x6BE66668u + 0xEE85F453u);
    max_hi = max(max_hi, hi * 0xCDCF4E19u + lo * 0x7415CDCFu + 0x916C5AD3u);
    max_hi = max(max_hi, hi * 0x8E7AB6A5u + lo * 0x0B838E7Au + 0x8E5C32BBu);
    max_hi = max(max_hi, hi * 0x60740241u + lo * 0x6DC26074u + 0x0D035201u);
    max_hi = max(max_hi, hi * 0xA40B76A9u + lo * 0x1CB4A40Bu + 0x04D799BEu);
    max_hi = max(max_hi, hi * 0x17495BF5u + lo * 0x01111749u + 0x409AA63Cu);
    max_hi = max(max_hi, hi * 0x0EB64551u + lo * 0xB05B0EB6u + 0x4C56A663u);
    max_hi = max(max_hi, hi * 0x19D79839u + lo * 0x662319D7u + 0x88141C55u);
    max_hi = max(max_hi, hi * 0x5D34444Du + lo * 0xDA405D34u + 0xCF784DFEu);
    max_hi = max(max_hi, hi * 0x619A42C9u + lo * 0x560F619Au + 0x303C4F3Du);
    max_hi = max(max_hi, hi * 0x05FB0595u + lo * 0x844A05FBu + 0xE2E580DEu);
    max_hi = max(max_hi, hi * 0x6E413E71u + lo * 0x230D6E41u + 0x9213C2A7u);
    max_hi = max(max_hi, hi * 0xA3930659u + lo * 0x784FA393u + 0xD0B5CA05u);
    max_hi = max(max_hi, hi * 0xC559A9E5u + lo * 0x31A6C559u + 0xFC21D156u);
    max_hi = max(max_hi, hi * 0xCAED1481u + lo * 0xFAC6CAEDu + 0x1E4C4C31u);
    max_hi = max(max_hi, hi * 0xE26A72E9u + lo * 0x35E8E26Au + 0xC8D3EB8Au);
    max_hi = max(max_hi, hi * 0x1757A2BDu + lo * 0x08581757u + 0x051457D9u);
    max_hi = max(max_hi, hi * 0xEA2D2185u + lo * 0xA2F4EA2Du + 0xADCAE8F4u);
    max_hi = max(max_hi, hi * 0x7DF0C3A1u + lo * 0x18F17DF0u + 0xAE50F8E4u);
    max_hi = max(max_hi, hi * 0xE5B1F18Du + lo * 0x4BB7E5B1u + 0xC0B1623Du);
    max_hi = max(max_hi, hi * 0xE24B94D5u + lo * 0xAE97E24Bu + 0x9FD91E54u);
    max_hi = max(max_hi, hi * 0x58B05D5Du + lo * 0xBDC058B0u + 0x9E17BE66u);
    max_hi = max(max_hi, hi * 0xEEB54E99u + lo * 0x20F1EEB5u + 0xC55B8DFAu);
    max_hi = max(max_hi, hi * 0x0ACF36C1u + lo * 0x8BEF0ACFu + 0x7F292738u);
    max_hi = max(max_hi, hi * 0x9D57B62Du + lo * 0x12C49D57u + 0x826E9E1Fu);
    max_hi = max(max_hi, hi * 0xC380FF29u + lo * 0x4ECBC380u + 0x50E160E4u);
    max_hi = max(max_hi, hi * 0xBD4041D1u + lo * 0x231EBD40u + 0x5E03E011u);
    max_hi = max(max_hi, hi * 0x5CDE7415u + lo * 0xE0CE5CDEu + 0x2BCFF371u);
    max_hi = max(max_hi, hi * 0xA05E4AF1u + lo * 0xE973A05Eu + 0xD4ADF100u);
    max_hi = max(max_hi, hi * 0x13A66E9Du + lo * 0x5AEF13A6u + 0xDCA5D50Du);
    max_hi = max(max_hi, hi * 0x03FA26D9u + lo * 0x1DDE03FAu + 0xC4EBAD34u);
    max_hi = max(max_hi, hi * 0x8C7E6901u + lo * 0xAB768C7Eu + 0xF77B9800u);
    max_hi = max(max_hi, hi * 0x0F159B6Du + lo * 0xB4500F15u + 0x5593A16Eu);
    max_hi = max(max_hi, hi * 0xA4531B69u + lo * 0x6178A453u + 0x1504475Cu);
    max_hi = max(max_hi, hi * 0xC0885811u + lo * 0xDF76C088u + 0x1302DBD3u);
    if (max_hi < PREFIX70_RETRY_THRESHOLD) {
        *rng = lcg_step_limbs(r, LCG_JUMP70_M, LCG_JUMP70_A);
        return;
    }
    skip_appearance_groups(rng, 3u);
    skip_shuffle_list(rng, 9u);
    skip_shuffle_list(rng, 10u);
    *rng = lcg_advance_n(*rng, 5u);
    skip_shuffle_list(rng, 12u);
    *rng = lcg_step(*rng);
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
