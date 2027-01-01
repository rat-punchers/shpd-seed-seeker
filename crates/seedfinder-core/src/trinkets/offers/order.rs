//! Smith's-rule pre-init filter ordering for CPU and 32-wide GPU warps.

use super::filter::OfferFilter;
use crate::flat_abi::FlatPreflightQuery;
use crate::floor_filters::CompiledFloorRequirement;
use crate::level_prelude::Feeling;

const OVERRIDE_FEELINGS: u8 = (1 << Feeling::None as u8)
    | (1 << Feeling::Grass as u8)
    | (1 << Feeling::Water as u8)
    | (1 << Feeling::Traps as u8)
    | (1 << Feeling::Chasm as u8);

impl OfferFilter {
    /// CPU Smith's-rule pre-init ordering (`c_F / (1 - p_F) < c_T / (1 - p_T)`).
    pub(crate) fn prefers_feelings_first(
        &self,
        floors: &[Option<CompiledFloorRequirement>; 25],
        feeling_start: u8,
        last_feeling_depth: u8,
    ) -> bool {
        if last_feeling_depth == 0 || !self.is_active() {
            return false;
        }
        let (mut alive, mut exp_floors) = (1.0_f64, 0.0_f64);
        for depth in (feeling_start..=last_feeling_depth).filter(|d| d % 5 != 0) {
            exp_floors += alive;
            if let Some(wanted) = floors[usize::from(depth)].and_then(|f| f.feeling) {
                alive *= match (depth <= 1, wanted) {
                    (true, Feeling::None) => 1.0,
                    (true, _) => 0.0,
                    (false, Feeling::Dark | Feeling::Large | Feeling::Secrets) => 1.0 / 14.0,
                    (false, Feeling::None) => 7.0 / 14.0,
                    (false, _) => 8.0 / 14.0,
                };
            }
        }
        let (p_t, c_t) = self.survival_and_cost();
        alive < 1.0 && p_t < 1.0 && (0.5 + exp_floors) * (1.0 - p_t) < c_t * (1.0 - alive)
    }
}

/// 32-wide GPU warp-aware Smith's-rule ordering for `preflight_fast.wgsl`.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn gpu_prefers_feelings_first(q: &FlatPreflightQuery) -> bool {
    type Q = FlatPreflightQuery;
    if (q.flags & Q::FLAG_CHECK_FEELINGS) == 0
        || (q.flags & (Q::FLAG_CHECK_TRINKETS | Q::FLAG_CHECK_DECKS)) == 0
    {
        return false;
    }
    let m = q.floor_feeling_masks;
    let ovr = (q.flags & Q::FLAG_FEELINGS_TRINKET_OVERRIDE) != 0;
    let start = if ((m[0] >> 8) | (m[1] & 0xFF)) != 0 {
        1_usize
    } else if ((m[1] >> 16) | (m[2] & 0xFF00_FFFF) | (m[3] & 0x00FF_FFFF)) != 0 {
        6
    } else if m[4] != 0 {
        16
    } else {
        21
    };

    let (mut alive, mut c_f) = (1.0_f64, 0.5_f64);
    for d in (start..=q.depth_bounds[0].min(24) as usize).filter(|d| d % 5 != 0) {
        c_f += 1.0 - (1.0 - alive).powi(32);
        let want = ((m[d >> 2] >> ((d & 3) * 8)) & 0xFF) as u8;
        if want != 0 {
            let rolls = if d <= 1 {
                u32::from((want & 1) != 0) * 14
            } else {
                (want & 0xFE).count_ones()
                    + 7 * u32::from((want & 1) != 0 || (ovr && (want & OVERRIDE_FEELINGS) != 0))
            };
            alive *= f64::from(rolls) / 14.0;
        }
    }

    let mut p_t = 1.0_f64;
    if (q.flags & Q::FLAG_CHECK_TRINKETS) != 0 {
        let any = (q.flags & Q::FLAG_TRINKET_MODE_ANY) != 0;
        let (om, tm) = (q.trinket_offer_mask, q.trinket_transmute_mask);
        let tl = (4 + q.trinket_transmute_limit).min(17);
        if any {
            for (mask, lim) in [(om, 4), (tm, tl)] {
                let (k, miss_pool) = (mask.count_ones(), 17_u32.saturating_sub(lim));
                if k > 0 && k <= miss_pool {
                    let miss =
                        (0..k).fold(1.0, |a, j| a * f64::from(miss_pool - j) / f64::from(17 - j));
                    p_t *= 1.0 - miss;
                }
            }
        } else {
            let mut used = 0_u32;
            for (mask, lim) in [(om, 4), (tm & !om, tl)] {
                for _ in 0..mask.count_ones() {
                    if used >= 17 {
                        p_t = 0.0;
                        break;
                    }
                    p_t *= f64::from(lim.saturating_sub(used)) / f64::from(17 - used);
                    used += 1;
                }
            }
        }
    }
    if (q.flags & Q::FLAG_CHECK_DECKS) != 0 {
        let al = q.depth_bounds[1].min(11);
        for i in 0..q.artifact_req_mask.count_ones() {
            if i >= 11 {
                p_t = 0.0;
                break;
            }
            p_t *= f64::from(al.saturating_sub(i)) / f64::from(11 - i);
        }
        for (mask, lim, total) in [
            (q.ring_req_mask, q.depth_bounds[2].min(24), 36_u32),
            (q.wand_req_mask, q.depth_bounds[3].min(26), 39_u32),
        ] {
            if mask != 0 {
                let hit = 1.0 - (f64::from(total - lim) / f64::from(total)).powi(3);
                p_t *= hit.powi(mask.count_ones() as i32);
            }
        }
    }

    let (q_f, q_t) = ((1.0 - alive).powi(32), (1.0 - p_t).powi(32));
    let c_t = if (q.flags & Q::FLAG_CHECK_DECKS) != 0 {
        6.0
    } else {
        4.5
    };
    q_f > 0.0 && c_f * q_t < c_t * q_f
}
