// Pure baseline WGSL 1.0 Stage-A room-deck, secret-room, and `init_base_rooms`
// RNG advancement (mirrors `room_decks.rs`, `regular_level.rs`), using pure
// register-packed state (`vec4<u32>` special deck, `u32` region secrets) with
// zero dynamically-indexed thread-local arrays.
// Requires `abi_types.wgsl`, `lcg48.wgsl`, and `preflight_common.wgsl`.

const SPECIAL_CRYSTAL_MASK: u32 = (1u << 6u) | (1u << 7u) | (1u << 18u);
const SPECIAL_POTION_MASK: u32 =
    (1u << 2u) | (1u << 4u) | (1u << 12u) | (1u << 15u) | (1u << 16u) | (1u << 17u);

fn get_nib16(v: vec2<u32>, idx: u32) -> u32 {
    let w = select(v.x, v.y, idx >= 8u);
    return (w >> ((idx & 7u) * 4u)) & 0xFu;
}

fn set_nib16(v: vec2<u32>, idx: u32, val: u32) -> vec2<u32> {
    let sh = (idx & 7u) * 4u;
    let clr = ~(0xFu << sh);
    let ins = (val & 0xFu) << sh;
    if (idx < 8u) {
        return vec2<u32>((v.x & clr) | ins, v.y);
    }
    return vec2<u32>(v.x, (v.y & clr) | ins);
}

fn pack_special_word6(co: vec2<u32>, eq: vec2<u32>, base: u32) -> u32 {
    return (9u + get_nib16(co, base))
        | (get_nib16(eq, base) << 5u)
        | ((9u + get_nib16(co, base + 1u)) << 10u)
        | (get_nib16(eq, base + 1u) << 15u)
        | ((9u + get_nib16(co, base + 2u)) << 20u)
        | (get_nib16(eq, base + 2u) << 25u);
}

// Mirrors `SpecialRoom.initForRun()`, returning 19 interleaved room IDs
// (`0..9` = EquipmentSpecialRoom, `9..19` = ConsumableSpecialRoom) packed at
// 5 bits per entry (`6 + 6 + 6 + 1`) across `vec4<u32>`.
fn init_special_rooms(rng: ptr<function, Lcg48>) -> vec4<u32> {
    var eq = vec2<u32>(0x76543210u, 0x00000008u);
    for (var len = 9u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let a = get_nib16(eq, len - 1u);
        let b = get_nib16(eq, other);
        eq = set_nib16(eq, len - 1u, b);
        eq = set_nib16(eq, other, a);
    }
    var co = vec2<u32>(0x76543210u, 0x00000098u);
    for (var len = 10u; len >= 2u; len = len - 1u) {
        let other = lcg_next_int_bound(rng, len);
        let a = get_nib16(co, len - 1u);
        let b = get_nib16(co, other);
        co = set_nib16(co, len - 1u, b);
        co = set_nib16(co, other, a);
    }
    return vec4<u32>(
        pack_special_word6(co, eq, 0u),
        pack_special_word6(co, eq, 3u),
        pack_special_word6(co, eq, 6u),
        9u + get_nib16(co, 9u),
    );
}

fn get_special5(sp: vec4<u32>, idx: u32) -> u32 {
    if (idx < 6u) { return (sp.x >> (idx * 5u)) & 31u; }
    if (idx < 12u) { return (sp.y >> ((idx - 6u) * 5u)) & 31u; }
    if (idx < 18u) { return (sp.z >> ((idx - 12u) * 5u)) & 31u; }
    return sp.w & 31u;
}

fn rotate_special5_to_back(sp: vec4<u32>, pos: u32, sel: u32) -> vec4<u32> {
    var w0 = sp.x;
    var w1 = sp.y;
    var w2 = sp.z;
    var w3 = sp.w;
    if (pos < 6u) {
        let lo_mask = (1u << (pos * 5u)) - 1u;
        w0 = (w0 & lo_mask) | ((w0 >> 5u) & (~lo_mask)) | ((w1 & 31u) << 25u);
        w1 = (w1 >> 5u) | ((w2 & 31u) << 25u);
        w2 = (w2 >> 5u) | ((w3 & 31u) << 25u);
        w3 = sel;
    } else if (pos < 12u) {
        let lo_mask = (1u << ((pos - 6u) * 5u)) - 1u;
        w1 = (w1 & lo_mask) | ((w1 >> 5u) & (~lo_mask)) | ((w2 & 31u) << 25u);
        w2 = (w2 >> 5u) | ((w3 & 31u) << 25u);
        w3 = sel;
    } else if (pos < 18u) {
        let lo_mask = (1u << ((pos - 12u) * 5u)) - 1u;
        w2 = (w2 & lo_mask) | ((w2 >> 5u) & (~lo_mask)) | ((w3 & 31u) << 25u);
        w3 = sel;
    }
    return vec4<u32>(w0, w1, w2, w3);
}

// Mirrors the 5 region-secret draws in `SecretRoom.initForRun()` using exact
// integer 24-bit thresholds (`0.0, 0.25, 0.5, 0.75, 0.0`), packed 4 bits each.
fn init_region_secrets(rng: ptr<function, Lcg48>) -> u32 {
    var out = 0u;
    for (var i = 0u; i < 5u; i = i + 1u) {
        let u = lcg_next_bits24(rng);
        let base_v = select(2u, 3u, i == 4u);
        let thresh = select(0u, i << 22u, i >= 1u && i <= 3u);
        out = out | ((base_v + select(0u, 1u, u < thresh)) << (i * 4u));
    }
    return out;
}

// Mirrors `LimitedDrops::laboratory_needed`.
fn limited_lab_needed(
    lim: ptr<function, LimitedState>,
    depth: u32,
    rng: ptr<function, Lcg48>,
) -> bool {
    let region = 1u + (depth / 5u);
    if (region > (*lim).labs) {
        let floor = depth % 5u;
        if (floor >= 4u || (floor == 3u && lcg_next_int_bound(rng, 2u) == 0u)) {
            (*lim).labs = (*lim).labs + 1u;
            return true;
        }
    }
    return false;
}

// Exact `Room::size_category_probabilities` for regular standard rooms (`0..34`).
fn std_room_size_probs(kind: u32) -> vec3<u32> {
    switch (kind) {
        case 0u: { return vec3<u32>(3u, 2u, 1u); } // SewerPipe
        case 1u, 6u, 7u, 12u, 18u: { return vec3<u32>(9u, 3u, 1u); } // Ring, Segmented, Pillars, CavesFissure, Statues
        case 4u, 9u, 14u, 19u, 22u: { return vec3<u32>(0u, 3u, 1u); } // CircleBasin, CellBlock, CircleWall, SegmentedLibrary, Skulls
        case 10u, 13u, 17u, 20u, 21u: { return vec3<u32>(4u, 2u, 1u); } // Cave, CirclePit, LibraryRing, Ruins, Chasm
        case 11u, 16u, 30u, 31u: { return vec3<u32>(2u, 1u, 0u); } // RegionDecoBridge, LibraryHall, Striped, Study
        case 24u, 25u: { return vec3<u32>(3u, 1u, 0u); } // Plants, Aquarium
        case 23u, 26u, 28u: { return vec3<u32>(6u, 3u, 1u); } // Ritual, Platform, Fissure
        case 27u, 33u: { return vec3<u32>(4u, 1u, 0u); } // Burned, Minefield
        default: { return vec3<u32>(1u, 0u, 0u); }
    }
}

fn std_room_profile(depth: u32) -> u32 {
    if (depth == 1u) { return 0u; }
    if (depth <= 4u) { return 1u; }
    if (depth <= 10u) { return 3u; }
    if (depth <= 15u) { return 4u; }
    if (depth <= 20u) { return 5u; }
    return 6u;
}

fn chances_room_count_lut(u: u32, lut_idx: u32) -> u32 {
    var idx = 0u;
    for (var i = 0u; i < 4u; i = i + 1u) {
        idx = idx + select(0u, 1u, u >= luts.room_count_thresh_24bit[lut_idx][i]);
    }
    return idx;
}

fn chances_std_room_lut(u: u32, profile: u32) -> u32 {
    var idx = 0u;
    for (var i = 0u; i < 16u; i = i + 1u) {
        idx = idx + select(0u, 1u, u >= luts.standard_room_thresh_24bit[profile][i]);
    }
    return idx;
}

// Exact `SecretRoom::secrets_for_floor` using pure-u32 IEEE-754 thresholds.
fn secrets_for_floor_u32(
    reg_sec: ptr<function, u32>,
    depth: u32,
    rng: ptr<function, Lcg48>,
) -> u32 {
    if (depth == 1u) {
        return 0u;
    }
    let shift = (depth / 5u) * 4u;
    let floors_left = 5u - (depth % 5u);
    let rem_sec = ((*reg_sec) >> shift) & 0xFu;
    let u = lcg_next_bits24(rng);
    let whole = rem_sec / floors_left;
    let num = rem_sec % floors_left;
    var thresh = 0u;
    if (num != 0u) {
        if (floors_left == 2u) {
            thresh = 0x800000u;
        } else if (floors_left == 3u) {
            thresh = select(0xAAAAABu, 0x555556u, num == 1u);
        } else {
            thresh = num << 22u;
        }
    }
    let picked = whole + select(0u, 1u, u < thresh);
    *reg_sec = (*reg_sec) - (picked << shift);
    return picked;
}

// Mirrors `regular_level::init_base_rooms_into` RNG & persistent deck mutation.
fn init_base_rooms_rng(
    run_specials: ptr<function, vec4<u32>>,
    pit_depth: ptr<function, i32>,
    reg_sec: ptr<function, u32>,
    lim: ptr<function, LimitedState>,
    depth: u32,
    feeling: u32,
    rng: ptr<function, Lcg48>,
) {
    let region = depth / 5u;
    let rshift = region * 4u;
    *rng = lcg_advance_n(*rng, 4u); // entrance + exit rooms

    var standards = 0u;
    if (feeling == 5u) {
        let std_max = (0x00098766u >> rshift) & 0xFu;
        standards = (std_max * 3u + 1u) >> 1u;
    } else {
        let std_base = (0x00086654u >> rshift) & 0xFu;
        let std_lut = (0x00020210u >> rshift) & 0xFu;
        standards = std_base + chances_room_count_lut(lcg_next_bits24(rng), std_lut);
    }

    let profile = std_room_profile(depth);
    var consumed = 0u;
    while (consumed < standards) {
        let remaining = standards - consumed;
        loop {
            let cls_idx = chances_std_room_lut(lcg_next_bits24(rng), profile);
            let map_word = luts.standard_room_class_map[profile][cls_idx >> 2u];
            let kind = (map_word >> ((cls_idx & 3u) * 8u)) & 0xFFu;
            *rng = lcg_step(*rng); // StandardRoom constructor setSizeCat(0, 2)
            let p = std_room_size_probs(kind);
            let w0 = p.x;
            let w1 = select(0u, p.y, remaining >= 2u);
            let w2 = select(0u, p.z, remaining >= 3u);
            if (w0 + w1 + w2 > 0u) {
                consumed = consumed + chances_u32_3(lcg_next_bits24(rng), w0, w1, w2) + 1u;
                break;
            }
        }
    }

    var spec_count = 0u;
    if (feeling == 5u) {
        spec_count = ((0x00033332u >> rshift) & 0xFu) + 1u;
    } else {
        let spec_base = (0x00022211u >> rshift) & 0xFu;
        let spec_lut = (0x00012403u >> rshift) & 0xFu;
        spec_count = spec_base + chances_room_count_lut(lcg_next_bits24(rng), spec_lut);
    }

    var floor_drop = 0u;
    var has_lab = limited_lab_needed(lim, depth, rng);
    var selected_sp = 0u;
    while (selected_sp < spec_count) {
        selected_sp = selected_sp + 1u;
        if (*pit_depth == i32(depth)) {
            *pit_depth = -1;
            spec_count = spec_count + 1u;
            floor_drop = floor_drop | SPECIAL_CRYSTAL_MASK;
            continue;
        }
        if (has_lab) {
            has_lab = false;
            continue;
        }
        if ((depth % 5u) == 4u) {
            floor_drop = floor_drop | 1u;
        }
        let floor_len = 19u - countOneBits(floor_drop);
        let idx = min(chances_room_count_lut(lcg_next_bits24(rng), 5u), floor_len - 1u);
        let sp = *run_specials;
        var seen = 0u;
        var pos = 0u;
        var sel = 0u;
        for (var i = 0u; i < 19u; i = i + 1u) {
            let rm = get_special5(sp, i);
            if (((1u << rm) & floor_drop) == 0u) {
                if (seen == idx) {
                    pos = i;
                    sel = rm;
                    break;
                }
                seen = seen + 1u;
            }
        }
        if (sel == 0u) {
            *pit_depth = i32(depth) + 1;
        }
        let sel_bit = 1u << sel;
        floor_drop = floor_drop | sel_bit;
        if ((sel_bit & SPECIAL_CRYSTAL_MASK) != 0u) { floor_drop = floor_drop | SPECIAL_CRYSTAL_MASK; }
        if ((sel_bit & SPECIAL_POTION_MASK) != 0u) { floor_drop = floor_drop | SPECIAL_POTION_MASK; }
        *run_specials = rotate_special5_to_back(sp, pos, sel);
    }

    var sec_count = secrets_for_floor_u32(reg_sec, depth, rng);
    if (feeling == 7u) { sec_count = sec_count + 1u; }
    *rng = lcg_advance_n(*rng, sec_count);
}
