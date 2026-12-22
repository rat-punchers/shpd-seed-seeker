// Pure baseline WGSL 1.0 Stage-A Pass 2 helpers: v4.0.4 Imp Vault equipment
// generation (`setup_equipment` 24 items) and 4-slot requirement matching.
// Requires `abi_types.wgsl`, `lcg48.wgsl`, and `preflight_common.wgsl`.

@group(1) @binding(0) var<storage, read> params: PreflightParams;

fn vault_wand_id(idx: u32) -> u32 {
    // Offsets from 51 (WandMagicMissile): (0,3,4,1,6,8,7,2, 5,10,12,9,11).
    let word = select(0x27861430u, 0x000B9CA5u, idx >= 8u);
    return 51u + ((word >> ((idx & 7u) * 4u)) & 0xFu);
}

fn seen128_has(seen: vec4<u32>, id: u32) -> bool {
    let w = id >> 5u;
    let bit = 1u << (id & 31u);
    let word = select(
        select(seen.x, seen.y, w == 1u),
        select(seen.z, seen.w, w == 3u),
        w >= 2u,
    );
    return (word & bit) != 0u;
}

// Pure by-value update avoids `ptr<function, vec4<u32>>` component pointer
// writes (`OpAccessChain` on vector pointers), which miscompile on Adreno 6xx.
fn seen128_with(seen: vec4<u32>, id: u32) -> vec4<u32> {
    let w = id >> 5u;
    let bit = 1u << (id & 31u);
    return vec4<u32>(
        seen.x | select(0u, bit, w == 0u),
        seen.y | select(0u, bit, w == 1u),
        seen.z | select(0u, bit, w == 2u),
        seen.w | select(0u, bit, w == 3u),
    );
}

// Mirrors `vault_loot::random_weapon_enchantment_ignoring` (returns 0..17).
fn vault_random_weapon_ench(rng: ptr<function, Lcg48>, ignore: u32) -> u32 {
    let u = lcg_next_bits24(rng);
    let q = rn24_u32(u * 100u) >> 24u;
    let rarity = select(select(0u, 1u, q >= 50u), 2u, q >= 90u);
    let base = select(select(0u, 5u, rarity == 1u), 13u, rarity == 2u);
    let len = select(select(5u, 8u, rarity == 1u), 4u, rarity == 2u);
    if (ignore >= base && ignore < base + len) {
        let pick = lcg_next_int_bound(rng, len - 1u);
        let raw = base + pick;
        return raw + select(0u, 1u, raw >= ignore);
    }
    return base + lcg_next_int_bound(rng, len);
}

// Mirrors `vault_loot::random_armor_glyph_ignoring(_, None)` (returns 0..13).
fn vault_random_armor_glyph(rng: ptr<function, Lcg48>) -> u32 {
    let u = lcg_next_bits24(rng);
    let q = rn24_u32(u * 100u) >> 24u;
    let rarity = select(select(0u, 1u, q >= 50u), 2u, q >= 90u);
    let base = select(select(0u, 4u, rarity == 1u), 10u, rarity == 2u);
    let len = select(select(4u, 6u, rarity == 1u), 3u, rarity == 2u);
    return base + lcg_next_int_bound(rng, len);
}

// Outer-stream portion of `roll_weapon_v4`: advances upgrade + returns child seed.
fn vault_roll_weapon_outer(rng: ptr<function, Lcg48>) -> U64LoHi {
    if (lcg_next_int_bound(rng, 4u) == 0u) {
        let _u2 = lcg_next_int_bound(rng, 5u);
    }
    return lcg_next_i64(rng);
}

// Mirrors `VaultEquipmentLoot::weapon_effect` (returns 0..17 or 0xFF = None).
// Only evaluates the child RNG when `int_bound(3) < tier` (zero RNG divergence).
fn vault_weapon_effect(
    child_seed: U64LoHi,
    tier: u32,
    has_parchment: bool,
    rng: ptr<function, Lcg48>,
) -> u32 {
    if (lcg_next_int_bound(rng, 3u) >= tier) {
        return 0xFFu;
    }
    var child = lcg_new_scrambled(child_seed);
    let u = lcg_next_bits24(&child);
    var ignore = 0xFFu;
    if (has_parchment) {
        ignore = vault_random_weapon_ench(&child, 0xFFu);
    } else if (u >= 15099494u) {
        // u >= 0.9_f32 (0xE66666); curses (u < 0.3_f32) never collide with enchants.
        ignore = vault_random_weapon_ench(&child, 0xFFu);
    }
    return vault_random_weapon_ench(rng, ignore);
}

// Advances outer RNG past `equipment::roll_wand` (discarded by vault tier setup).
fn vault_skip_roll_wand(rng: ptr<function, Lcg48>) {
    if (lcg_next_int_bound(rng, 3u) == 0u) {
        let _u2 = lcg_next_int_bound(rng, 5u);
    }
    *rng = lcg_step(*rng);
}

// Draws melee weapon class `ItemId` from tier category (`wep_cat: 0=T2..3=T5`).
fn vault_draw_melee_id(rng: ptr<function, Lcg48>, wep_cat: u32) -> u32 {
    let u = lcg_next_bits24(rng);
    let sum = select(14u, 12u, wep_cat <= 1u);
    let idx = (rn24_u32(u * sum) >> 24u) >> 1u;
    let base = 5u + wep_cat * 6u + select(0u, 1u, wep_cat == 3u);
    return base + idx;
}

// Draws thrown weapon class `ItemId` from tier category (`mis_cat: 0=T2..3=T5`).
fn vault_draw_missile_id(rng: ptr<function, Lcg48>, mis_cat: u32) -> u32 {
    let u = lcg_next_bits24(rng);
    let idx = (rn24_u32(u * 9u) >> 24u) / 3u;
    return 34u + mis_cat * 3u + idx;
}

// Tests one rolled vault equipment item against `num_slots` query slots,
// returning the bitmask of newly satisfied slots (`eff_kind`: 0=none, 1=wpn, 2=arm).
fn vault_match_item(
    num_slots: u32,
    item_id: u32,
    upg: u32,
    eff_kind: u32,
    eff_id: u32,
) -> u32 {
    let word_idx = item_id >> 5u;
    let item_bit = 1u << (item_id & 31u);
    var hits = 0u;
    for (var s = 0u; s < num_slots; s = s + 1u) {
        if ((params.query.vault_slot_masks[s][word_idx] & item_bit) == 0u) {
            continue;
        }
        let packed = params.query.vault_tier_min_upg[s];
        let min_upg = packed & 0xFu;
        let sf = (packed >> 16u) & 0xFFu;
        let exact = (sf & 4u) != 0u;
        let upg_ok = select(upg >= min_upg, upg == min_upg, exact);
        if (!upg_ok) {
            continue;
        }
        var eff_ok = (sf & 1u) == 0u;
        if (!eff_ok && eff_id < 32u) {
            if (eff_kind == 1u) {
                eff_ok = (params.query.vault_effect_mask[0] & (1u << eff_id)) != 0u;
            } else if (eff_kind == 2u) {
                eff_ok = (params.query.vault_effect_mask[1] & (1u << eff_id)) != 0u;
            }
        }
        if (eff_ok) {
            hits = hits | (1u << s);
        }
    }
    return hits;
}

// Advances RNG past `VaultConsumables::setup` + 3 food draws + `init_rooms`
// and computes the exact 4-bit `refillable_tier_mask` (0% false negatives).
fn vault_refillable_tier_mask(rng: ptr<function, Lcg48>) -> u32 {
    // Tier 0 & 1 consumables: 4x (one_of(2), one_of(3)).
    for (var k = 0u; k < 4u; k = k + 1u) {
        *rng = lcg_step(*rng);
        let _r = lcg_next_int_bound(rng, 3u);
    }
    // Tier 2 & 3 consumables (8x one_of(2)) + 3x food + Entrance room = 12 steps.
    *rng = lcg_advance_n(*rng, 12u);

    // 10 2-bit room weights: (2,2,2,2,2, 1,1,1,1,1) = 0x000556AAu (zero local array).
    var chances = 0x000556AAu;
    var sum = 15u;
    var size = 0u;
    var qe_count = 0u;
    var alt_fire = 0u;
    while (size < 9u) {
        let u = lcg_next_bits24(rng);
        let q = rn24_u32(u * sum) >> 24u;
        var acc = 0u;
        var idx = 0u;
        for (var i = 0u; i < 10u; i = i + 1u) {
            let shift = i * 2u;
            acc = acc + ((chances >> shift) & 3u);
            if (q < acc) {
                idx = i;
                chances = chances - (1u << shift);
                break;
            }
        }
        sum = sum - 1u;
        *rng = lcg_step(*rng); // VaultRoom::standard setSizeCat
        if (idx == 5u || idx == 6u) {
            *rng = lcg_step(*rng); // VaultLongRoom wide coin flip
            size = size + 2u;
        } else {
            size = size + 1u;
        }
        if (idx == 2u || idx == 4u) {
            qe_count = qe_count + 1u;
        } else if (idx == 8u) {
            alt_fire = alt_fire + 1u;
        }
    }

    var mask = 0u;
    if (4u + alt_fire > 6u) { mask = mask | 1u; }
    if (3u + qe_count > 6u) { mask = mask | 2u; }
    if (3u + qe_count > 6u) { mask = mask | 4u; }
    if (4u + qe_count > 6u) { mask = mask | 8u; }
    return mask;
}
