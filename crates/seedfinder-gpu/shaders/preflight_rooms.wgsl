// Pure baseline WGSL 1.0 Stage-A floor-prelude, feelings, and `init_base_rooms`
// RNG advancement (mirrors `level_prelude.rs`, `room_decks.rs`, `regular_level.rs`).
// Requires `abi_types.wgsl`, `lcg48.wgsl`, and `preflight_common.wgsl`.

const SPECIAL_CRYSTAL_MASK: u32 = (1u << 6u) | (1u << 7u) | (1u << 18u);
const SPECIAL_POTION_MASK: u32 =
    (1u << 2u) | (1u << 4u) | (1u << 12u) | (1u << 15u) | (1u << 16u) | (1u << 17u);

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

// Exact `SecretRoom::secrets_for_floor` using pure-u32 IEEE-754 thresholds.
fn secrets_for_floor_u32(
    reg_sec: ptr<function, array<u32, 5>>,
    depth: u32,
    rng: ptr<function, Lcg48>,
) -> u32 {
    if (depth == 1u) {
        return 0u;
    }
    let region = depth / 5u;
    let floors_left = 5u - (depth % 5u);
    let rem_sec = (*reg_sec)[region];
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
            // floors_left == 4, num in 1..=3
            thresh = num << 22u;
        }
    }
    let picked = whole + select(0u, 1u, u < thresh);
    (*reg_sec)[region] = rem_sec - picked;
    return picked;
}

fn filter_specials_mask(
    sp: ptr<function, array<u32, 19>>,
    len: u32,
    drop_mask: u32,
) -> u32 {
    var nw = 0u;
    for (var i = 0u; i < len; i = i + 1u) {
        let rm = (*sp)[i];
        if (((1u << rm) & drop_mask) == 0u) {
            (*sp)[nw] = rm;
            nw = nw + 1u;
        }
    }
    return nw;
}

// Mirrors `regular_level::init_base_rooms_into` RNG & persistent deck mutation.
fn init_base_rooms_rng(
    run_specials: ptr<function, array<u32, 19>>,
    pit_depth: ptr<function, i32>,
    reg_sec: ptr<function, array<u32, 5>>,
    lim: ptr<function, LimitedState>,
    depth: u32,
    feeling: u32,
    rng: ptr<function, Lcg48>,
) {
    let region = depth / 5u;
    *rng = lcg_advance_n(*rng, 4u); // entrance + exit rooms

    var std_bases = array<u32, 5>(4u, 5u, 6u, 6u, 8u);
    var std_maxes = array<u32, 5>(6u, 6u, 7u, 8u, 9u);
    var std_luts = array<u32, 5>(0u, 1u, 2u, 0u, 2u);
    var standards = 0u;
    if (feeling == 5u) {
        standards = (std_maxes[region] * 3u + 1u) >> 1u;
    } else {
        let u = lcg_next_bits24(rng);
        standards = std_bases[region] + chances_24bit_4(u, luts.room_count_thresh_24bit[std_luts[region]]);
    }

    let profile = std_room_profile(depth);
    let std_thresh = luts.standard_room_thresh_24bit[profile];
    var std_map = luts.standard_room_class_map[profile];
    var consumed = 0u;
    while (consumed < standards) {
        let remaining = standards - consumed;
        loop {
            let cls_idx = chances_24bit_16(lcg_next_bits24(rng), std_thresh);
            let kind = (std_map[cls_idx >> 2u] >> ((cls_idx & 3u) * 8u)) & 0xFFu;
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

    var spec_bases = array<u32, 5>(1u, 1u, 2u, 2u, 2u);
    var spec_maxes = array<u32, 5>(2u, 3u, 3u, 3u, 3u);
    var spec_luts = array<u32, 5>(3u, 0u, 4u, 2u, 1u);
    var spec_count = 0u;
    if (feeling == 5u) {
        spec_count = spec_maxes[region] + 1u;
    } else {
        let u = lcg_next_bits24(rng);
        spec_count = spec_bases[region] + chances_24bit_4(u, luts.room_count_thresh_24bit[spec_luts[region]]);
    }

    var floor_sp = *run_specials;
    var floor_len = 19u;
    var has_lab = limited_lab_needed(lim, depth, rng);
    let sp_thresh = luts.room_count_thresh_24bit[5u];
    var selected_sp = 0u;
    while (selected_sp < spec_count) {
        selected_sp = selected_sp + 1u;
        if (*pit_depth == i32(depth)) {
            *pit_depth = -1;
            spec_count = spec_count + 1u;
            floor_len = filter_specials_mask(&floor_sp, floor_len, SPECIAL_CRYSTAL_MASK);
            continue;
        }
        if (has_lab) {
            has_lab = false;
            continue;
        }
        if ((depth % 5u) == 4u) {
            floor_len = filter_specials_mask(&floor_sp, floor_len, 1u);
        }
        let idx = min(chances_24bit_4(lcg_next_bits24(rng), sp_thresh), floor_len - 1u);
        let sel = floor_sp[idx];
        if (sel == 0u) {
            *pit_depth = i32(depth) + 1;
        }
        let sel_bit = 1u << sel;
        var drop_mask = sel_bit;
        if ((sel_bit & SPECIAL_CRYSTAL_MASK) != 0u) { drop_mask = drop_mask | SPECIAL_CRYSTAL_MASK; }
        if ((sel_bit & SPECIAL_POTION_MASK) != 0u) { drop_mask = drop_mask | SPECIAL_POTION_MASK; }
        floor_len = filter_specials_mask(&floor_sp, floor_len, drop_mask);
        var pos = 19u;
        for (var i = 0u; i < 19u; i = i + 1u) {
            if ((*run_specials)[i] == sel) { pos = i; break; }
        }
        if (pos < 19u) {
            for (var i = pos; i < 18u; i = i + 1u) {
                (*run_specials)[i] = (*run_specials)[i + 1u];
            }
            (*run_specials)[18u] = sel;
        }
    }

    var sec_count = secrets_for_floor_u32(reg_sec, depth, rng);
    if (feeling == 7u) { sec_count = sec_count + 1u; }
    *rng = lcg_advance_n(*rng, sec_count);
}
