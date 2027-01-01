//! Hoisted Stage-A (`continue_before_run_init`) batch screening.
//!
//! Dispatches SIMD feature detection (`avx2` on x86-64, `neon` on aarch64) and
//! filter specialization once per range instead of once per seed, eliminating
//! per-seed `std_detect` / out-of-line call / `vzeroupper` overhead while
//! staying bit-for-bit identical to [`crate::search::FloorGate::continue_before_run_init`].

use super::QueryPlan;
use crate::seed::DungeonSeed;

impl QueryPlan {
    /// Whether `continue_before_run_init` can reject seeds (an active or
    /// impossible trinket offer filter, an unsatisfiable plan, or a pre-init
    /// floor feeling filter).
    #[inline]
    #[must_use]
    pub(crate) const fn has_before_run_init_filter(&self) -> bool {
        self.is_unsatisfiable()
            || self.offer_filter.is_active()
            || self.offer_filter.is_impossible()
            || self.last_feeling_depth > 0
    }

    /// Screens `[start, end)` and appends every seed that passes
    /// `continue_before_run_init` into `out` in ascending order.
    pub(crate) fn screen_before_run_init_range(
        &self,
        start: u64,
        end: u64,
        out: &mut Vec<DungeonSeed>,
    ) {
        if start >= end || self.is_unsatisfiable() || self.offer_filter.is_impossible() {
            return;
        }
        let has_trinkets = self.offer_filter.is_active();
        let has_feelings = self.last_feeling_depth > 0;
        let push = |out: &mut Vec<DungeonSeed>, raw: u64| {
            out.push(
                DungeonSeed::new(raw)
                    .expect("a validated search interval contains only representable seeds"),
            );
        };

        if !has_trinkets {
            if has_feelings {
                for raw in start..end {
                    let seed = i64::try_from(raw).expect("validated seed fits i64");
                    if self.feelings_possible(seed) {
                        push(out, raw);
                    }
                }
            } else {
                out.extend((start..end).map(|raw| {
                    DungeonSeed::new(raw)
                        .expect("a validated search interval contains only representable seeds")
                }));
            }
            return;
        }

        if self.feelings_first {
            self.screen_feelings_first(start, end, out);
        } else if has_feelings {
            self.offer_filter.screen_range(start, end, |raw| {
                let seed = i64::try_from(raw).expect("validated seed fits i64");
                if self.feelings_possible(seed) {
                    push(out, raw);
                }
            });
        } else {
            self.offer_filter.screen_range(start, end, |raw| {
                push(out, raw);
            });
        }
    }

    fn screen_feelings_first(&self, start: u64, end: u64, out: &mut Vec<DungeonSeed>) {
        #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
        #[allow(unsafe_code)]
        if std::is_x86_feature_detected!("avx2") {
            // SAFETY: AVX2 support verified once before entering the loop.
            unsafe { self.screen_feelings_first_avx2(start, end, out) };
            return;
        }
        #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
        {
            self.screen_feelings_first_avx2(start, end, out);
            return;
        }
        #[cfg(not(all(target_arch = "x86_64", target_feature = "avx2")))]
        for raw in start..end {
            let seed = i64::try_from(raw).expect("validated seed fits i64");
            if self.feelings_possible(seed) && self.offer_filter.possible(seed) {
                out.push(
                    DungeonSeed::new(raw)
                        .expect("a validated search interval contains only representable seeds"),
                );
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn screen_feelings_first_avx2(&self, start: u64, end: u64, out: &mut Vec<DungeonSeed>) {
        for raw in start..end {
            let seed = i64::try_from(raw).expect("validated seed fits i64");
            if self.feelings_possible(seed) && self.offer_filter.possible_avx2(seed) {
                out.push(
                    DungeonSeed::new(raw)
                        .expect("a validated search interval contains only representable seeds"),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ItemId, ItemKind};
    use crate::challenges::Challenges;
    use crate::floor_filters::FloorRequirement;
    use crate::level_prelude::Feeling;
    use crate::query::{ArcaneResinFilter, Requirement, SearchQuery, UpgradeRequirement};
    use crate::search::FloorGate;

    fn trinket_req(id: ItemId, t: u8) -> Requirement {
        Requirement {
            item: Some(id),
            trinket_transmutations: t,
            ..Requirement::any(ItemKind::Trinket)
        }
    }

    fn base_query(
        requirements: Vec<Requirement>,
        floor_requirements: Vec<FloorRequirement>,
    ) -> SearchQuery {
        SearchQuery {
            floor_requirements,
            auto_apply_trinket: false,
            arcane_resin_filter: ArcaneResinFilter::default(),
            arcane_resin_auto: false,
            arcane_resin: 0,
            requirements,
            max_depth: 22,
            challenges: Challenges::NONE,
            require_blacksmith: false,
            exclude_blacksmith_rewards: false,
            wandmaker_quest: None,
        }
    }

    fn floor(depth: u8, feeling: Feeling) -> FloorRequirement {
        FloorRequirement {
            depth,
            feeling: Some(feeling),
            rooms: Vec::new(),
            any_rooms: Vec::new(),
        }
    }

    fn assert_range_matches_scalar(plan: &QueryPlan, start: u64, end: u64) {
        let mut got = Vec::new();
        plan.screen_before_run_init_range(start, end, &mut got);
        let expected: Vec<DungeonSeed> = (start..end)
            .filter(|&raw| plan.continue_before_run_init(i64::try_from(raw).unwrap()))
            .map(|raw| DungeonSeed::new(raw).unwrap())
            .collect();
        assert_eq!(got, expected, "range [{start}, {end})");
    }

    #[test]
    fn screen_range_matches_continue_before_run_init_across_presets_and_tails() {
        // 1. Four trinkets (simple check_4 + feelings, trinkets-first).
        let four = QueryPlan::analyze(&base_query(
            vec![
                trinket_req(ItemId::DimensionalSundial, 0),
                trinket_req(ItemId::RatSkull, 0),
                trinket_req(ItemId::ParchmentScrap, 0),
                trinket_req(ItemId::PetrifiedSeed, 0),
            ],
            vec![floor(4, Feeling::Grass), floor(7, Feeling::Dark)],
        ));
        assert!(four.has_before_run_init_filter());
        assert!(!four.feelings_first());

        // 2. Ring of Wealth (feelings-first + check_5).
        let mut wealth = Requirement::any(ItemKind::Ring);
        wealth.item = Some(ItemId::RingWealth);
        wealth.upgrade = UpgradeRequirement::Exact(4);
        let row = QueryPlan::analyze(&base_query(
            vec![wealth, trinket_req(ItemId::DimensionalSundial, 1)],
            vec![floor(17, Feeling::Dark)],
        ));
        assert!(row.has_before_run_init_filter());
        assert!(row.feelings_first());

        // 3. DISINTEGRATE (trinkets-only check_5).
        let disint = QueryPlan::analyze(&base_query(
            vec![trinket_req(ItemId::EyeOfNewt, 1)],
            Vec::new(),
        ));
        assert!(disint.has_before_run_init_filter());

        // 4. General multi-draw OR trinket + feelings (check_general + or_slots).
        let mut or_a = trinket_req(ItemId::MossyClump, 5);
        or_a.alternative_group = Some(1);
        let mut or_b = trinket_req(ItemId::TrapMechanism, 5);
        or_b.alternative_group = Some(1);
        let general = QueryPlan::analyze(&base_query(
            vec![or_a, or_b],
            vec![floor(3, Feeling::Water)],
        ));
        assert!(general.has_before_run_init_filter());

        // 5. Feelings-only (no trinket filter).
        let feelings_only = QueryPlan::analyze(&base_query(
            vec![Requirement::any(ItemKind::Ring)],
            vec![floor(7, Feeling::Dark)],
        ));
        assert!(feelings_only.has_before_run_init_filter());

        // 6. Neither filter active.
        let none = QueryPlan::analyze(&base_query(
            vec![Requirement::any(ItemKind::Ring)],
            Vec::new(),
        ));
        assert!(!none.has_before_run_init_filter());

        // Cap at 1,024 seeds total across slices testing 4-wide/2-wide + odd tails.
        for plan in [&four, &row, &disint, &general, &feelings_only, &none] {
            assert_range_matches_scalar(plan, 0, 515);
            assert_range_matches_scalar(plan, 10_001, 10_510);
            assert_range_matches_scalar(plan, 42, 42);
            assert_range_matches_scalar(plan, 42, 43);
        }
    }

    #[test]
    #[allow(clippy::cast_possible_truncation)]
    fn screen_range_handles_retry_fallback_seeds_identically() {
        // Construct seeds whose prefix hits the Java bounded-draw retry screen,
        // including a known retry-triggering seed inside the base-26 seed space.
        let disint = QueryPlan::analyze(&base_query(
            vec![trinket_req(ItemId::EyeOfNewt, 1)],
            Vec::new(),
        ));
        let single = QueryPlan::analyze(&base_query(
            vec![trinket_req(ItemId::RatSkull, 0)],
            Vec::new(),
        ));
        // Around 40_000 seeds contain multiple retry::possible hits; test a
        // focused 256-seed slice around a verified retry-possible seed.
        let hit = (0..50_000_u64)
            .find(|&raw| {
                let state = crate::rng::JavaRandom::new(crate::rng::scramble_seed(
                    i64::try_from(raw).unwrap().wrapping_add(1),
                ))
                .state();
                let triples = crate::trinkets::prefix_retry_constants();
                let (lo, hi) = ((state & 65_535) as u32, (state >> 16) as u32);
                triples.2.iter().any(|&(m, mh, a)| {
                    hi.wrapping_mul(m)
                        .wrapping_add(lo.wrapping_mul(mh))
                        .wrapping_add(a)
                        >= triples.0
                })
            })
            .expect("retry-screen trigger exists within first 50k seeds");
        let start = hit.saturating_sub(5);
        let end = start + 19;
        assert_range_matches_scalar(&disint, start, end);
        assert_range_matches_scalar(&single, start, end);
    }
}
