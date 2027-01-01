//! Multi-copy Wand and Ring deck multiplicity check across distinct slots.

use crate::catalog::{ItemId, ItemKind};
use crate::flat_engine::Tier1Pool;
use crate::model::WorldItem;
use crate::quests::QuestSummary;
use crate::run::{GeneratorCategory, GeneratorState};
use crate::vault_loot::{EXCLUDED_RINGS, EXCLUDED_WANDS};

use super::SeedPreflight;
use crate::feasibility::deck_bounds::{
    ARTIFACT_DECK_SIZE, artifact_draw_bounds, count_in_deck_window, dropped_usize,
    has_ring_wand_bypass, max_ring_draws_range, max_wand_draws_range,
};
use crate::feasibility::{Quest, quest_for_source};

#[derive(Clone, Copy)]
struct CopySlot {
    target: ItemId,
    kind: ItemKind,
    max_depth: u8,
    allows_vault: bool,
}

/// Rejects when `N >= 2` mandatory, non-waivable, distinct singleton Wand or
/// Ring slots ask for more copies of the same `ItemId` than the seeded deck
/// window plus already-found copies plus at most one Vault copy can supply.
#[allow(clippy::too_many_arguments)]
pub(super) fn multi_copy_decks_viable(
    pf: &mut SeedPreflight<'_>,
    completed_depth: u8,
    generator: &GeneratorState,
    items: &[WorldItem],
    quests: QuestSummary,
    pending_vault_depth: Option<u8>,
    mut pool: Option<&mut Tier1Pool>,
) -> bool {
    let cfg = pf.plan.preflight_config;
    if !cfg.need_wand_deck && !cfg.need_ring_deck {
        return true;
    }
    let mut entries = [CopySlot {
        target: ItemId::WandMagicMissile,
        kind: ItemKind::Wand,
        max_depth: 0,
        allows_vault: false,
    }; 64];
    let mut len = 0_usize;
    for (slot_idx, slot) in pf.plan.slots.iter().enumerate() {
        if pf.plan.waivable(slot_idx) || slot.len() != 1 {
            continue;
        }
        let p = &slot[0];
        if !p.distinct_reward
            || p.requirement.blanket
            || p.requirement.allow_extra_copies
            || p.requirement.level_sum.is_some()
            || p.requirement.trinket_transmutations > 0
            || p.requirement.artifact_transmutations > 0
        {
            continue;
        }
        let Some(target) = p.requirement.item else {
            continue;
        };
        if !matches!(p.requirement.kind, ItemKind::Wand | ItemKind::Ring) || len >= entries.len() {
            continue;
        }
        entries[len] = CopySlot {
            target,
            kind: p.requirement.kind,
            max_depth: p.max_depth,
            allows_vault: p.vault,
        };
        len += 1;
    }
    if len < 2 {
        return true;
    }

    let mut checked = [false; 64];
    for i in 0..len {
        if checked[i] {
            continue;
        }
        let target = entries[i].target;
        let kind = entries[i].kind;
        let mut group_depths = [0_u8; 64];
        let mut group_vault = [false; 64];
        let mut count = 0_usize;
        for j in i..len {
            if entries[j].target == target {
                checked[j] = true;
                group_depths[count] = entries[j].max_depth;
                group_vault[count] = entries[j].allows_vault;
                count += 1;
            }
        }
        if count < 2 {
            continue;
        }
        if !target_copies_viable(
            pf,
            target,
            kind,
            &group_depths[..count],
            &group_vault[..count],
            completed_depth,
            generator,
            items,
            quests,
            pending_vault_depth,
            pool.as_deref_mut(),
        ) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn target_copies_viable(
    pf: &mut SeedPreflight<'_>,
    target: ItemId,
    kind: ItemKind,
    depths: &[u8],
    vault_flags: &[bool],
    completed_depth: u8,
    generator: &GeneratorState,
    items: &[WorldItem],
    quests: QuestSummary,
    pending_vault_depth: Option<u8>,
    mut pool: Option<&mut Tier1Pool>,
) -> bool {
    let order_empty = match kind {
        ItemKind::Wand => pf.preview.wand_order.is_empty(),
        ItemKind::Ring => pf.preview.ring_order.is_empty(),
        _ => true,
    };
    if order_empty {
        return true;
    }
    // Check every distinct prefix depth cap with at least 2 slots <= cap.
    let mut caps = [0_u8; 64];
    let mut caps_len = 0_usize;
    for &d in depths {
        if !caps[..caps_len].contains(&d) {
            caps[caps_len] = d;
            caps_len += 1;
        }
    }
    caps[..caps_len].sort_unstable();

    let from = completed_depth + 1;
    let category = if kind == ItemKind::Wand {
        GeneratorCategory::Wand
    } else {
        GeneratorCategory::Ring
    };
    let start = dropped_usize(generator, category);

    for &cap in &caps[..caps_len] {
        let mut required = 0_usize;
        let mut any_vault = false;
        for (&d, &v) in depths.iter().zip(vault_flags) {
            if d <= cap {
                required += 1;
                any_vault |= v;
            }
        }
        if required < 2 {
            continue;
        }

        let future_deck = if from <= cap {
            if has_ring_wand_bypass(&pf.preview, from, cap) {
                continue;
            }
            if kind == ItemKind::Ring {
                let art_dropped = dropped_usize(generator, GeneratorCategory::Artifact);
                let (_, max_art) =
                    artifact_draw_bounds(&pf.preview, generator, from, cap, quests.imp.is_none());
                if art_dropped.saturating_add(max_art) >= ARTIFACT_DECK_SIZE {
                    continue;
                }
            }
            let include_imp = quests.imp.is_none();
            let rem = if kind == ItemKind::Wand {
                max_wand_draws_range(
                    &pf.preview,
                    generator,
                    from,
                    cap,
                    quests.wandmaker.is_none(),
                    include_imp,
                )
            } else {
                max_ring_draws_range(&pf.preview, generator, from, cap, include_imp)
            };
            let order = if kind == ItemKind::Wand {
                &pf.preview.wand_order
            } else {
                &pf.preview.ring_order
            };
            let Some(copies) =
                count_in_deck_window(order, target, start, start.saturating_add(rem))
            else {
                continue;
            };
            copies
        } else {
            0
        };

        let mut already_non_imp = 0_usize;
        let mut already_imp_group = false;
        for item in items {
            if item.item == target && item.depth <= cap {
                if quest_for_source(item.source) == Some(Quest::Imp) {
                    already_imp_group = true;
                } else {
                    already_non_imp += 1;
                }
            }
        }
        let base = already_non_imp + usize::from(already_imp_group) + future_deck;
        if base >= required {
            continue;
        }
        // ImpReward and VaultTreasure share one choice group: at most +1 total.
        if already_imp_group || base + 1 < required || !any_vault {
            return false;
        }
        let excluded = match kind {
            ItemKind::Wand => EXCLUDED_WANDS.contains(&target),
            ItemKind::Ring => EXCLUDED_RINGS.contains(&target),
            _ => true,
        };
        if excluded {
            return false;
        }
        let vault_depth = if quests.imp.is_some() {
            let Some(vd) = pending_vault_depth.filter(|&d| d <= cap) else {
                return false;
            };
            Some(vd)
        } else if cap < 17 {
            return false;
        } else if let Some(vd) = pf.preview.imp_depth {
            if vd > cap || completed_depth >= vd {
                return false;
            }
            Some(vd)
        } else {
            None
        };
        if let Some(vd) = vault_depth
            && !pf.vault_may_contain_item(target, kind, vd, pool.as_deref_mut())
        {
            return false;
        }
    }
    true
}
