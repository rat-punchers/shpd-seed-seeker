//! Shared pure GPU auto-routing policy (zero `wgpu`) used identically by the
//! CLI (`--gpu auto`) and native search sessions (`GpuMode::Auto`).

use shpd_seedfinder_core::flat_abi::FlatPreflightQuery;

use crate::device::GpuAdapterClass;

type Q = FlatPreflightQuery;

/// Default maximum Stage-A survival fraction (`3.0%`) before auto mode hands off to CPU.
pub const DEFAULT_MAX_SURVIVAL_PCT: f64 = 0.03;

/// Tighter survival fraction (`1.0%`) for high-core desktop integrated GPUs on
/// `TRINKETS`/`FEELINGS`-only queries, where multicore CPU preflight matches or
/// beats unified-memory iGPU dispatch + readback + survivor verification.
pub const IGPU_HIGH_CORE_FAST_MAX_SURVIVAL_PCT: f64 = 0.01;

/// CPU worker count strictly above which a desktop integrated GPU applies the
/// tighter fast-filter auto-routing threshold.
pub const IGPU_HIGH_CORE_WORKER_THRESHOLD: usize = 4;

const POST_RUN_INIT_MASK: u32 = Q::FLAG_CHECK_DECKS
    | Q::FLAG_CHECK_VAULT_SUPERSET
    | Q::FLAG_CHECK_WANDMAKER
    | Q::FLAG_CHECK_BLACKSMITH;

const TRINKET_COUNT: u32 = 17;
const TRINKET_OFFERS: u32 = 4;
const TRINKET_VALID_MASK: u32 = (1_u32 << TRINKET_COUNT) - 1;
const OVERRIDE_FEELINGS: u8 = 0x4F;

/// Static pre-dispatch routing decision for auto GPU mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoRouteDecision {
    UseGpu,
    SkipLowGain { expected_survival: f64 },
}

/// Returns `true` when `query` uses any Stage-A filter beyond pure trinkets
/// and floor feelings (early decks, quests, or Vault-24 superset).
#[must_use]
pub const fn has_post_run_init_filter(query: &FlatPreflightQuery) -> bool {
    (query.flags & POST_RUN_INIT_MASK) != 0
}

/// Exact rational `(num, den)` survival threshold (`survivors / screened <= num / den`)
/// used by auto mode for a given adapter class, query, and CPU worker count.
#[must_use]
pub const fn max_auto_survival_ratio(
    class: GpuAdapterClass,
    query: &FlatPreflightQuery,
    workers: usize,
) -> (u64, u64) {
    if matches!(class, GpuAdapterClass::Integrated)
        && workers > IGPU_HIGH_CORE_WORKER_THRESHOLD
        && !has_post_run_init_filter(query)
    {
        (1, 100)
    } else {
        (3, 100)
    }
}

/// Exact Stage-A survival probability for queries that filter strictly on
/// `TRINKETS` and/or `FEELINGS` (independent uniform deck/feeling rolls).
///
/// Returns `None` when any post-run-init filter is active, when no Stage-A
/// filter is active, or when a hand-crafted query combines unsupported masks.
#[must_use]
pub fn analytical_fast_survival(query: &FlatPreflightQuery) -> Option<f64> {
    if (query.flags & Q::FLAG_UNSATISFIABLE) != 0 {
        return Some(0.0);
    }
    if has_post_run_init_filter(query) {
        return None;
    }
    let check_trinkets = (query.flags & Q::FLAG_CHECK_TRINKETS) != 0;
    let check_feelings = (query.flags & Q::FLAG_CHECK_FEELINGS) != 0;
    if !check_trinkets && !check_feelings {
        return None;
    }

    let mut prob = 1.0_f64;
    if check_trinkets {
        prob *= analytical_trinket_survival(query)?;
    }
    if check_feelings {
        prob *= analytical_feeling_survival(query);
    }
    Some(prob)
}

/// Decides statically before shader compilation whether auto mode should skip
/// the GPU because CPU preflight is expected to beat it.
#[must_use]
pub fn static_auto_route(
    class: GpuAdapterClass,
    query: &FlatPreflightQuery,
    workers: usize,
) -> AutoRouteDecision {
    if !matches!(class, GpuAdapterClass::Integrated)
        || workers <= IGPU_HIGH_CORE_WORKER_THRESHOLD
        || has_post_run_init_filter(query)
    {
        return AutoRouteDecision::UseGpu;
    }
    if let Some(expected_survival) = analytical_fast_survival(query) {
        let (num, den) = max_auto_survival_ratio(class, query, workers);
        #[allow(clippy::cast_precision_loss)]
        let limit = num as f64 / den as f64;
        if expected_survival > limit {
            return AutoRouteDecision::SkipLowGain { expected_survival };
        }
    }
    AutoRouteDecision::UseGpu
}

/// Measured 1-window selectivity gate shared by session and CLI auto mode.
#[must_use]
pub const fn passes_measured_gain_gate(
    class: GpuAdapterClass,
    query: &FlatPreflightQuery,
    workers: usize,
    screened: u64,
    survivors: usize,
) -> bool {
    let (num, den) = max_auto_survival_ratio(class, query, workers);
    (survivors as u64).saturating_mul(den) <= screened.saturating_mul(num)
}

fn analytical_trinket_survival(query: &FlatPreflightQuery) -> Option<f64> {
    let offer = query.trinket_offer_mask;
    let trans = query.trinket_transmute_mask;
    if ((offer | trans) & !TRINKET_VALID_MASK) != 0 {
        return None;
    }
    let any_mode = (query.flags & Q::FLAG_TRINKET_MODE_ANY) != 0;
    let trans_draws = TRINKET_OFFERS
        .saturating_add(query.trinket_transmute_limit)
        .min(TRINKET_COUNT);
    if any_mode {
        if offer == 0 && trans == 0 {
            Some(1.0)
        } else if trans == 0 {
            Some(p_any_in_draws(
                TRINKET_COUNT,
                TRINKET_OFFERS,
                offer.count_ones(),
            ))
        } else if offer == 0 {
            Some(p_any_in_draws(
                TRINKET_COUNT,
                trans_draws,
                trans.count_ones(),
            ))
        } else {
            None
        }
    } else {
        let k_offer = offer.count_ones();
        let p_offer = p_all_in_draws(TRINKET_COUNT, TRINKET_OFFERS, k_offer);
        if p_offer == 0.0 {
            return Some(0.0);
        }
        let k_extra = (trans & !offer).count_ones();
        let p_extra = p_all_in_draws(
            TRINKET_COUNT - k_offer,
            trans_draws.saturating_sub(k_offer),
            k_extra,
        );
        Some(p_offer * p_extra)
    }
}

fn analytical_feeling_survival(query: &FlatPreflightQuery) -> f64 {
    let feel_last = query.depth_bounds[0].min(24) as usize;
    let feel_override = (query.flags & Q::FLAG_FEELINGS_TRINKET_OVERRIDE) != 0;
    let mut prob = 1.0_f64;
    for depth in 1..=feel_last {
        if depth % 5 == 0 {
            continue;
        }
        let want = ((query.floor_feeling_masks[depth >> 2] >> ((depth & 3) * 8)) & 0xFF) as u8;
        if want == 0 {
            continue;
        }
        if depth == 1 {
            if (want & 1) == 0 {
                return 0.0;
            }
            continue;
        }
        let none_passes = (want & 1) != 0 || (feel_override && (want & OVERRIDE_FEELINGS) != 0);
        let passing = if none_passes { 7_u32 } else { 0_u32 } + (want & 0xFE).count_ones();
        prob *= f64::from(passing) / 14.0;
    }
    prob
}

/// Exact probability that `k` distinct required cards all appear within the
/// first `draws` cards of a uniform permutation of `total` cards.
fn p_all_in_draws(total: u32, draws: u32, k: u32) -> f64 {
    if k == 0 {
        return 1.0;
    }
    let d = draws.min(total);
    if k > d {
        return 0.0;
    }
    let mut prob = 1.0_f64;
    for i in 0..k {
        prob *= f64::from(d - i) / f64::from(total - i);
    }
    prob
}

/// Exact probability that at least one of `k` distinct cards appears within the
/// first `draws` cards of a uniform permutation of `total` cards.
fn p_any_in_draws(total: u32, draws: u32, k: u32) -> f64 {
    if k == 0 {
        return 0.0;
    }
    let d = draws.min(total);
    if d.saturating_add(k) > total {
        return 1.0;
    }
    let mut miss = 1.0_f64;
    for i in 0..k {
        miss *= f64::from(total - d - i) / f64::from(total - i);
    }
    1.0 - miss
}

#[cfg(test)]
#[path = "routing_tests.rs"]
mod tests;
