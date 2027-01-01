//! Sound compiler from [`QueryPlan`] to Stage-A [`FlatPreflightQuery`].
//!
//! Guarantees **zero false negatives**: every seed accepted by the full exact
//! CPU search engine passes the compiled [`FlatPreflightQuery`] on both CPU
//! (`eval_preflight_cpu`) and GPU (`GpuPreflightPipeline`). Any filter
//! that depends on seed-varying state not modeled by Stage A is conservatively
//! omitted rather than over-pruned.

#![forbid(unsafe_code)]

#[path = "flat_preflight_vault.rs"]
mod vault;

use crate::catalog::{ItemId, ItemKind};
use crate::feasibility::QueryPlan;
use crate::flat_abi::FlatPreflightQuery;
use crate::level_prelude::Feeling;

type Q = FlatPreflightQuery;

const ACTIVE_FILTER_MASK: u32 = Q::FLAG_UNSATISFIABLE
    | Q::FLAG_CHECK_TRINKETS
    | Q::FLAG_CHECK_DECKS
    | Q::FLAG_CHECK_FEELINGS
    | Q::FLAG_CHECK_WANDMAKER
    | Q::FLAG_CHECK_BLACKSMITH
    | Q::FLAG_CHECK_VAULT_SUPERSET;

impl FlatPreflightQuery {
    /// Whether Stage A has at least one active pruning filter (or proves the
    /// query unsatisfiable).
    #[must_use]
    pub const fn has_active_filters(&self) -> bool {
        (self.flags & ACTIVE_FILTER_MASK) != 0
    }

    /// Short human-readable labels for each active Stage-A filter family.
    #[must_use]
    pub fn active_filter_labels(&self) -> Vec<&'static str> {
        if (self.flags & Q::FLAG_UNSATISFIABLE) != 0 {
            return vec!["unsatisfiable"];
        }
        let mut labels = Vec::new();
        if (self.flags & Q::FLAG_CHECK_TRINKETS) != 0 {
            labels.push("trinkets");
        }
        if (self.flags & Q::FLAG_CHECK_DECKS) != 0 {
            labels.push("decks");
        }
        if (self.flags & Q::FLAG_CHECK_FEELINGS) != 0 {
            labels.push("feelings");
        }
        if (self.flags & Q::FLAG_CHECK_WANDMAKER) != 0 {
            labels.push("wandmaker");
        }
        if (self.flags & Q::FLAG_CHECK_BLACKSMITH) != 0 {
            labels.push("blacksmith");
        }
        if (self.flags & Q::FLAG_CHECK_VAULT_SUPERSET) != 0 {
            labels.push("vault-24");
        }
        labels
    }
}

impl QueryPlan {
    /// Compiles this query plan into a conservative, zero-false-negative
    /// Stage-A [`FlatPreflightQuery`] suitable for GPU or CPU batch screening.
    #[must_use]
    pub fn compile_flat_preflight(&self) -> FlatPreflightQuery {
        compile_query_plan(self)
    }
}

/// Compiles `plan` into a sound Stage-A [`FlatPreflightQuery`].
#[must_use]
pub fn compile_query_plan(plan: &QueryPlan) -> FlatPreflightQuery {
    let mut out = FlatPreflightQuery::default();
    if plan.is_unsatisfiable() {
        out.flags = Q::FLAG_UNSATISFIABLE;
        return out;
    }

    compile_trinkets(plan, &mut out);
    compile_decks(plan, &mut out);
    compile_feelings(plan, &mut out);
    if crate::trinkets::gpu_prefers_feelings_first(&out) {
        out.flags |= Q::FLAG_PREFLIGHT_FEELINGS_FIRST;
    }
    vault::compile_quests(plan, &mut out);
    vault::compile_vault(plan, &mut out);
    out
}

const fn trinket_bit(id: ItemId) -> Option<u32> {
    deck_bit(id, ItemId::RatSkull, 17)
}

const fn deck_bit(id: ItemId, base: ItemId, count: usize) -> Option<u32> {
    let start = base as usize;
    let raw = id as usize;
    if raw >= start && raw < start + count {
        #[allow(clippy::cast_possible_truncation)]
        Some((raw - start) as u32)
    } else {
        None
    }
}

fn compile_trinkets(plan: &QueryPlan, out: &mut FlatPreflightQuery) {
    let mut offer_mask = 0_u32;
    let mut trans_mask = 0_u32;
    let mut trans_limit = 0_u32;

    for slot in &plan.required_trinket_slots {
        if slot.len() != 1 {
            continue;
        }
        let req = &slot[0];
        let Some(bit) = req.item.and_then(trinket_bit) else {
            continue;
        };
        if req.trinket_transmutations == 0 {
            offer_mask |= 1_u32 << bit;
        } else if req.trinket_transmutations < 13 {
            trans_mask |= 1_u32 << bit;
            trans_limit = trans_limit.max(u32::from(req.trinket_transmutations));
        }
    }

    if offer_mask == 0 && trans_mask == 0 {
        let best_or = plan
            .required_trinket_slots
            .iter()
            .filter(|slot| slot.len() > 1)
            .filter_map(|slot| {
                let mut mask = 0_u32;
                let mut max_t = 0_u8;
                for req in slot {
                    let bit = req.item.and_then(trinket_bit)?;
                    mask |= 1_u32 << bit;
                    max_t = max_t.max(req.trinket_transmutations);
                }
                (max_t < 13 && mask.count_ones() < 17).then_some((max_t, mask.count_ones(), mask))
            })
            .min_by_key(|&(max_t, card, _)| (max_t, card));
        if let Some((max_t, _, mask)) = best_or {
            out.flags |= Q::FLAG_TRINKET_MODE_ANY;
            if max_t == 0 {
                offer_mask = mask;
            } else {
                trans_mask = mask;
                trans_limit = u32::from(max_t);
            }
        }
    }

    if offer_mask != 0 || trans_mask != 0 {
        out.flags |= Q::FLAG_CHECK_TRINKETS;
        out.trinket_offer_mask = offer_mask;
        out.trinket_transmute_mask = trans_mask;
        out.trinket_transmute_limit = trans_limit;
    }
}

fn can_select_any(plan: &QueryPlan, targets: &[ItemId]) -> bool {
    if let Some(policy) = &plan.auto_trinket {
        return policy.preferred().iter().any(|id| targets.contains(id));
    }
    plan.selected_slots.iter().flatten().any(|req| {
        req.trinket_transmutations == 0 && req.item.is_some_and(|id| targets.contains(&id))
    })
}

fn compile_decks(plan: &QueryPlan, out: &mut FlatPreflightQuery) {
    let mimic_or_spyglass = can_select_any(plan, &[ItemId::MimicTooth, ItemId::CrackedSpyglass]);
    let mut art_entries: Vec<(u32, u32)> = Vec::new();
    let mut ring_mask = 0_u32;
    let mut wand_mask = 0_u32;

    for (idx, slot) in plan.slots.iter().enumerate() {
        if plan.waivable(idx) || slot.len() != 1 {
            continue;
        }
        let rp = &slot[0];
        let req = &rp.requirement;
        if req.level_sum.is_some() {
            continue;
        }
        let Some(id) = req.item else {
            continue;
        };
        match req.kind {
            ItemKind::Artifact => {
                let Some(bit) = deck_bit(id, ItemId::AlchemistsToolkit, 11) else {
                    continue;
                };
                // Seed-independent upper bounds on artifact deck draws:
                // d=1: <=1 overall + <=1 crystal room = 2 (trinkets inactive on d=1).
                // d=2..=4 without MimicTooth/CrackedSpyglass:
                //   <=1 overall (total overall_n <= 70) + <=d crystal/pit + <=4 ChestChasm.
                let base_bound = match (rp.max_depth, mimic_or_spyglass) {
                    (1, _) => Some(2_u32),
                    (2, false) => Some(7_u32),
                    (3, false) => Some(8_u32),
                    (4, false) => Some(9_u32),
                    _ => None,
                };
                if let Some(bound) = base_bound {
                    let lim = bound.saturating_add(u32::from(req.artifact_transmutations));
                    if lim < 11 {
                        art_entries.push((lim, bit));
                    }
                }
            }
            ItemKind::Ring if rp.max_depth == 1 => {
                if let Some(bit) = deck_bit(id, ItemId::RingAccuracy, 12) {
                    ring_mask |= 1_u32 << bit;
                }
            }
            ItemKind::Wand if rp.max_depth == 1 => {
                if let Some(bit) = deck_bit(id, ItemId::WandMagicMissile, 13) {
                    wand_mask |= 1_u32 << bit;
                }
            }
            _ => {}
        }
    }

    if let Some((art_lim, art_mask)) = pick_tightest_artifact_mask(&art_entries) {
        out.artifact_req_mask = art_mask;
        out.depth_bounds[1] = art_lim;
    }
    if ring_mask != 0 {
        out.ring_req_mask = ring_mask;
        out.depth_bounds[2] = 2;
    }
    if wand_mask != 0 {
        out.wand_req_mask = wand_mask;
        out.depth_bounds[3] = 2;
    }
    if out.artifact_req_mask != 0 || out.ring_req_mask != 0 || out.wand_req_mask != 0 {
        out.flags |= Q::FLAG_CHECK_DECKS;
    }
}

fn pick_tightest_artifact_mask(entries: &[(u32, u32)]) -> Option<(u32, u32)> {
    let mut best: Option<(f64, u32, u32)> = None;
    for &(cand_lim, _) in entries {
        let mut mask = 0_u32;
        for &(lim, bit) in entries {
            if lim <= cand_lim {
                mask |= 1_u32 << bit;
            }
        }
        let k = mask.count_ones();
        let mut prob = 1.0_f64;
        for i in 0..k {
            prob *= f64::from(cand_lim.saturating_sub(i)) / f64::from(11 - i);
        }
        if best
            .is_none_or(|(bp, bl, _)| prob.total_cmp(&bp).then_with(|| cand_lim.cmp(&bl)).is_lt())
        {
            best = Some((prob, cand_lim, mask));
        }
    }
    best.map(|(_, lim, mask)| (lim, mask))
}

fn compile_feelings(plan: &QueryPlan, out: &mut FlatPreflightQuery) {
    let mut last_depth = 0_u32;
    for depth in 1..=24_usize {
        if depth % 5 == 0 {
            continue;
        }
        let Some(feeling) = plan.floor_requirements[depth].and_then(|c| c.feeling) else {
            continue;
        };
        if depth == 1 && feeling == Feeling::None {
            continue;
        }
        let bit = 1_u32 << (feeling as u8);
        out.floor_feeling_masks[depth / 4] |= bit << ((depth % 4) * 8);
        #[allow(clippy::cast_possible_truncation)]
        {
            last_depth = last_depth.max(depth as u32);
        }
    }
    if last_depth > 0 {
        out.flags |= Q::FLAG_CHECK_FEELINGS;
        out.depth_bounds[0] = last_depth;
        if can_select_any(plan, &[ItemId::MossyClump, ItemId::TrapMechanism]) {
            out.flags |= Q::FLAG_FEELINGS_TRINKET_OVERRIDE;
        }
    }
}
