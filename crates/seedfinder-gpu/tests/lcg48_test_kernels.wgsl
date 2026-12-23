// Live hardware compute smoke-test entry kernels for `lcg48.wgsl`.

@group(1) @binding(0) var<storage, read> seeds_in: array<U64LoHi>;
@group(1) @binding(1) var<storage, read_write> step_out: array<u32>;
@group(1) @binding(2) var<storage, read_write> misc_out: array<u32>;

@compute @workgroup_size(1)
fn test_lcg_10k_steps() {
    for (var s = 0u; s < 5u; s = s + 1u) {
        var rng = lcg_new(seeds_in[s]);
        let base = s * 2000u;
        for (var i = 0u; i < 2000u; i = i + 1u) {
            let b32 = lcg_next_bits32(&rng);
            step_out[base + i] = b32 ^ (lcg_peek_bits24(rng) << 3u) ^ lcg_peek_bits31(rng);
        }
        let j_u64 = lcg_to_u64(lcg_advance_n(lcg_new(seeds_in[s]), 2000u));
        let r_u64 = lcg_to_u64(rng);
        misc_out[s * 2u] = select(1u, 0u, j_u64.x == r_u64.x && j_u64.y == r_u64.y);
        let p10 = lcg_to_u64(lcg_advance_pow2(lcg_new(seeds_in[s]), 10u));
        let n1k = lcg_to_u64(lcg_advance_n(lcg_new(seeds_in[s]), 1024u));
        misc_out[s * 2u + 1u] = select(1u, 0u, p10.x == n1k.x && p10.y == n1k.y);
    }
}

@compute @workgroup_size(64)
fn test_lcg_primitives(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= arrayLength(&seeds_in)) { return; }
    let seed = seeds_in[idx];
    let ob = idx * 12u;

    let sc = mx3_scramble(seed);
    misc_out[ob + 0u] = sc.x;
    misc_out[ob + 1u] = sc.y;

    var ds = depth_stream_new(seed);
    let d1 = depth_stream_next(&ds, 1u);
    let d9 = depth_stream_next(&ds, 9u);
    let d19 = depth_stream_next(&ds, 19u);
    let v19 = seed_for_depth(seed, 19u, 1u);
    misc_out[ob + 2u] = d1.x ^ d9.x ^ d19.x;
    misc_out[ob + 3u] = d1.y ^ d9.y ^ d19.y;
    misc_out[ob + 4u] = v19.x;
    misc_out[ob + 5u] = v19.y;

    var rng = lcg_new_scrambled(seed);
    var b_acc = 0u;
    for (var b = 1u; b <= 64u; b = b + 1u) {
        b_acc = (b_acc * 131u) ^ (lcg_next_int_bound(&rng, b) + b);
    }
    let b100 = lcg_next_int_bound(&rng, 100u);
    let b_huge = lcg_next_int_bound(&rng, 1073741825u);
    let rng_r = bitcast<u32>(lcg_next_int_range(&rng, -7, 13));
    let flt_bits = bitcast<u32>(lcg_next_float(&rng));
    let ch16 = chances_24bit_16(lcg_next_bits24(&rng), luts.standard_room_thresh_24bit[1]);
    let ch8 = chances_24bit_8(lcg_next_bits24(&rng), luts.connection_thresh_24bit[2]);
    let x31 = lcg_next_bits31(&rng);
    let rem_d = 3u + (idx % 61u);
    let rem_val = select(fast_rem31(x31, rem_d), x31 % rem_d, (rem_d & (rem_d - 1u)) == 0u);

    misc_out[ob + 6u] = b_acc;
    misc_out[ob + 7u] = b100 ^ (b_huge << 1u);
    misc_out[ob + 8u] = rng_r;
    misc_out[ob + 9u] = flt_bits;
    misc_out[ob + 10u] = (ch16 << 16u) | ch8;
    misc_out[ob + 11u] = rem_val;
}
