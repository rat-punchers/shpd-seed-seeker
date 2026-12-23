//! CPU reference for the Stage-A GPU screener: run init, seed preflight and the
//! vault-24 superset. The GPU self-checks compare against it.

#![forbid(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::option_option
)]

use crate::artifacts::ArtifactDeck;
use crate::builder::RegularLevelBuilder;
use crate::catalog::{Effect, ITEMS, ItemId};
use crate::challenges::Challenges;
use crate::flat_abi::{FlatPreflightQuery, FlatRunState, FlatSeedBatchHeader};
use crate::flat_scratch::FlatRunParts;
use crate::generator::deck_sequence_from_category;
use crate::level_prelude::{Feeling, LimitedDrops, roll_feeling};
use crate::quests::{BlacksmithQuest, ImpQuest, QuestState, WandmakerQuest, WandmakerQuestType};
use crate::regular_level::init_base_rooms_into;
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory as Cat, GeneratorState, RunState};
use crate::shop::ShopRunState;
use crate::trinkets::{self, TrinketEffects};
use crate::vault_floor::{VaultEquipmentSuperset, vault_equipment_superset_preflight};

const _: () = assert!(ITEMS.len() <= 128);
const OVERRIDE_FEELINGS: u8 = (1 << Feeling::None as u8)
    | (1 << Feeling::Grass as u8)
    | (1 << Feeling::Water as u8)
    | (1 << Feeling::Traps as u8)
    | (1 << Feeling::Chasm as u8);

impl FlatSeedBatchHeader {
    pub const FLAG_GENERATE_VAULT: u32 = 1 << 0;

    /// Evaluates Stage-A preflight filtering over this seed batch on the CPU.
    #[must_use]
    pub fn eval_preflight_cpu(
        &self,
        query: &FlatPreflightQuery,
        out_survivors: &mut Vec<u32>,
    ) -> Vec<FlatRunState> {
        eval_preflight_batch_cpu(self, query, out_survivors)
    }
}

impl FlatPreflightQuery {
    pub const FLAG_UNSATISFIABLE: u32 = 1 << 0;
    pub const FLAG_CHECK_FEELINGS: u32 = 1 << 1;
    pub const FLAG_CHECK_TRINKETS: u32 = 1 << 2;
    pub const FLAG_CHECK_VAULT_SUPERSET: u32 = 1 << 3;
    pub const FLAG_CHECK_WANDMAKER: u32 = 1 << 4;
    pub const FLAG_CHECK_BLACKSMITH: u32 = 1 << 5;
    pub const FLAG_CHECK_DECKS: u32 = 1 << 6;
    pub const FLAG_FEELINGS_TRINKET_OVERRIDE: u32 = 1 << 7;
    pub const FLAG_TRINKET_SELECTED_KNOWN: u32 = 1 << 8;
    pub const FLAG_TRINKET_MODE_ANY: u32 = 1 << 9;
}

const fn byte_from_u32s(words: &[u32], idx: usize) -> u8 {
    ((words[idx >> 2] >> ((idx & 3) * 8)) & 0xFF) as u8
}

fn mask_hit(ids: impl IntoIterator<Item = ItemId>, base: ItemId, want: u32, any: bool) -> bool {
    if want == 0 {
        return true;
    }
    let got = ids.into_iter().fold(0_u32, |acc, id| {
        acc | (1_u32 << (id as usize - base as usize))
    });
    (any && (got & want) != 0) || (!any && (got & want) == want)
}

fn check_trinkets_and_decks(decks: &GeneratorState, query: &FlatPreflightQuery) -> bool {
    type Q = FlatPreflightQuery;
    if (query.flags & Q::FLAG_CHECK_TRINKETS) != 0 {
        let any = (query.flags & Q::FLAG_TRINKET_MODE_ANY) != 0;
        let offers = trinkets::initial_offers_from_generator(decks);
        if !mask_hit(offers, ItemId::RatSkull, query.trinket_offer_mask, any) {
            return false;
        }
        let tm = query.trinket_transmute_mask;
        if tm != 0 {
            let ord = trinkets::order_from_generator(decks);
            let lim = (4 + query.trinket_transmute_limit as usize).min(ord.len());
            if !mask_hit(ord[..lim].iter().copied(), ItemId::RatSkull, tm, any) {
                return false;
            }
        }
    }
    if (query.flags & Q::FLAG_CHECK_DECKS) == 0 {
        return true;
    }
    let art_mask = query.artifact_req_mask;
    if art_mask != 0 {
        let ord = ArtifactDeck::capture_order(decks.category(Cat::Artifact));
        let lim = (query.depth_bounds[1] as usize).min(ord.len());
        if !mask_hit(
            ord[..lim].iter().copied(),
            ItemId::AlchemistsToolkit,
            art_mask,
            false,
        ) {
            return false;
        }
    }
    let check_deck = |cat, lim, base, want| {
        if want == 0 {
            return true;
        }
        let seq = deck_sequence_from_category(decks.category(cat), lim);
        mask_hit(seq.into_iter().flatten(), base, want, false)
    };
    let rl = (query.depth_bounds[2] as usize).min(24);
    let wl = (query.depth_bounds[3] as usize).min(26);
    check_deck(Cat::Ring, rl, ItemId::RingAccuracy, query.ring_req_mask)
        && check_deck(Cat::Wand, wl, ItemId::WandMagicMissile, query.wand_req_mask)
}

/// Evaluates one packed vault-superset slot (`vault_tier_min_upg[slot]`:
/// byte 0 = `(min_upg & 0xF) | (refill_tier_mask << 4)`, byte 1 = `max_depth`,
/// byte 2 = flags where bit 0 requires effect and bit 2 requires exact upgrade).
fn vault_slot_matches(
    sup: &VaultEquipmentSuperset,
    query: &FlatPreflightQuery,
    depth: u8,
    slot: usize,
) -> bool {
    let [b0, max_depth, sf, _] = query.vault_tier_min_upg[slot].to_le_bytes();
    if max_depth != 0 && depth > max_depth {
        return false;
    }
    let (min_upg, refill_mask, masks) = (b0 & 0x0F, b0 >> 4, query.vault_slot_masks[slot]);
    let item_hit = sup.items.iter().any(|eq| {
        let id = eq.item as usize;
        let id_ok = (masks[id / 32] & (1_u32 << (id % 32))) != 0;
        let upg_ok =
            (sf & 4 != 0 && eq.upgrade == min_upg) || (sf & 4 == 0 && eq.upgrade >= min_upg);
        let eff_ok = sf & 1 == 0
            || match eq.effect {
                Some(Effect::Weapon(wpn)) => (query.vault_effect_mask[0] & (1 << wpn as u8)) != 0,
                Some(Effect::Armor(arm)) => (query.vault_effect_mask[1] & (1 << arm as u8)) != 0,
                None => false,
            };
        id_ok && upg_ok && eff_ok
    });
    item_hit || (sup.refillable_tier_mask & refill_mask) != 0
}

fn check_floors_quests_and_vault(
    run: &RunState,
    query: &FlatPreflightQuery,
    selected_trinket: Option<Option<ItemId>>,
) -> bool {
    type Q = FlatPreflightQuery;
    let has = |bit| (query.flags & bit) != 0;
    let feel_last = u8::from(has(Q::FLAG_CHECK_FEELINGS)) * query.depth_bounds[0].min(24) as u8;
    let wm_on = has(Q::FLAG_CHECK_WANDMAKER);
    let bs_on = has(Q::FLAG_CHECK_BLACKSMITH);
    let vault_on = has(Q::FLAG_CHECK_VAULT_SUPERSET);
    let wm_dl = (((query.quest_req_packed >> 2) & 31) as u8).clamp(7, 9);
    let bs_dl = (((query.quest_req_packed >> 8) & 31) as u8).clamp(12, 14);
    let quest_last = (u8::from(wm_on) * wm_dl)
        .max(u8::from(bs_on) * bs_dl)
        .max(u8::from(vault_on) * 19);
    let last_depth = feel_last.max(quest_last);
    if last_depth == 0 {
        return true;
    }

    let feeling_override = has(Q::FLAG_FEELINGS_TRINKET_OVERRIDE);
    let wm_wanted = match query.quest_req_packed & 3 {
        1 => Some(WandmakerQuestType::CorpseDust),
        2 => Some(WandmakerQuestType::ElementalEmbers),
        3 => Some(WandmakerQuestType::Rotberry),
        _ => None,
    };
    let mut stream = DepthSeedStream::new(run.dungeon_seed);
    let mut specials = run.special_rooms.clone();
    let mut secrets = run.secret_rooms.clone();
    let mut limited = LimitedDrops::default();
    let mut rng = RandomStack::with_base_seed(0);
    let mut rooms = Vec::with_capacity(24);
    let mut wandmaker = WandmakerQuest::default();
    let mut blacksmith = BlacksmithQuest::default();
    let mut imp = ImpQuest::default();
    let (mut wm_hit, mut bs_hit, mut imp_depth) = (None, false, None);

    for depth in (1..=last_depth).filter(|d| d % 5 != 0) {
        rng.push(stream.next_for_depth(u32::from(depth)));
        limited.roll_for_floor(i32::from(depth), &mut rng);
        let feeling = roll_feeling(i32::from(depth), &mut rng);
        if depth <= feel_last {
            let want = byte_from_u32s(&query.floor_feeling_masks, usize::from(depth));
            let ovr = feeling_override
                && depth > 1
                && feeling == Feeling::None
                && (want & OVERRIDE_FEELINGS) != 0;
            if want != 0 && (want & (1_u8 << feeling as u8)) == 0 && !ovr {
                return false;
            }
        }
        if depth <= quest_last {
            RegularLevelBuilder::skip_for_regular_level(&mut rng);
            let _ = init_base_rooms_into(
                &mut rooms,
                &mut specials,
                &mut secrets,
                &mut limited,
                u32::from(depth),
                feeling,
                &mut rng,
            );
            if wm_on && WandmakerQuestType::WINDOW.contains(&depth) {
                if let Some(variant) = wandmaker.schedule_room(&mut rng, depth) {
                    (wandmaker.spawned, wm_hit) = (true, Some(variant));
                }
                if wm_hit.map_or(depth >= wm_dl, |a| wm_wanted.is_some_and(|w| a != w)) {
                    return false;
                }
            } else if bs_on && (12..=14).contains(&depth) {
                bs_hit |= blacksmith.begin_room_schedule(&mut rng, depth);
                if depth == bs_dl && !bs_hit {
                    return false;
                }
            } else if vault_on
                && (17..=19).contains(&depth)
                && imp.begin_room_schedule(&mut rng, depth)
            {
                imp_depth = Some(depth);
            }
        }
        rng.pop();
    }

    let (true, Some(depth), Some(trinket)) = (vault_on, imp_depth, selected_trinket) else {
        return true;
    };
    let fx = TrinketEffects::new(trinket, run.dungeon_seed);
    let Ok(sup) = vault_equipment_superset_preflight(run.dungeon_seed, depth, &fx) else {
        return false;
    };
    (0..(query.vault_slot_count as usize).min(4)).all(|s| vault_slot_matches(&sup, query, depth, s))
}

/// Executes Stage-A `RunInit` + `SeedPreflight` + Vault-24 Superset filtering
/// over a seed batch, writing survivor indices into `out_survivors`.
#[must_use]
pub fn eval_preflight_batch_cpu(
    header: &FlatSeedBatchHeader,
    query: &FlatPreflightQuery,
    out_survivors: &mut Vec<u32>,
) -> Vec<FlatRunState> {
    out_survivors.clear();
    let mut states = Vec::new();
    if (query.flags & FlatPreflightQuery::FLAG_UNSATISFIABLE) != 0 {
        return states;
    }
    let challenges = Challenges::new(header.challenges as u16).unwrap_or(Challenges::NONE);
    let gen_vault = (header.flags & FlatSeedBatchHeader::FLAG_GENERATE_VAULT) != 0;
    let sel = ((query.flags & FlatPreflightQuery::FLAG_TRINKET_SELECTED_KNOWN) != 0).then(|| {
        let id = query.trinket_selected_id as usize;
        (id < 17).then(|| ITEMS[ItemId::RatSkull as usize + id].id)
    });
    let base_seed = header.start_seed.to_u64();
    for idx in 0..header.count {
        let seed = base_seed.wrapping_add(u64::from(idx)).cast_signed();
        let mut run = RunState::with_challenges(seed, challenges);
        run.generate_vault = gen_vault;
        if !check_trinkets_and_decks(&run.generator, query)
            || !check_floors_quests_and_vault(&run, query, sel)
        {
            continue;
        }
        let parts = FlatRunParts {
            run,
            limited_drops: LimitedDrops::default(),
            shop: ShopRunState::default(),
            quests: QuestState::default(),
            trinket: TrinketEffects::new(sel.flatten(), seed),
            depth_stream: DepthSeedStream::new(seed),
            depth: 0,
            choice_group: 0,
            status: 0,
            artifact_dropped_per_depth: [0xFF; 25],
        };
        if let Ok(packed) = FlatRunState::from_parts(&parts) {
            out_survivors.push(idx);
            states.push(packed);
        }
    }
    states
}

#[cfg(test)]
#[path = "flat_jobs_preflight_tests.rs"]
mod tests;
