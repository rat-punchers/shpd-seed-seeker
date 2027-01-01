//! Unit tests for shared GPU auto-routing thresholds and analytical survival.

use shpd_seedfinder_core::flat_abi::FlatPreflightQuery;

use super::*;

type Q = FlatPreflightQuery;

fn dark_feeling_query(depths: &[usize], feeling_override: bool) -> FlatPreflightQuery {
    let mut q = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_FEELINGS
            | if feeling_override {
                Q::FLAG_FEELINGS_TRINKET_OVERRIDE
            } else {
                0
            },
        ..FlatPreflightQuery::default()
    };
    let mut last = 0_u32;
    for &d in depths {
        q.floor_feeling_masks[d >> 2] |= (1_u32 << 4) << ((d & 3) * 8);
        #[allow(clippy::cast_possible_truncation)]
        {
            last = last.max(d as u32);
        }
    }
    q.depth_bounds[0] = last;
    q
}

fn ring_of_wealth_query() -> FlatPreflightQuery {
    let mut q = dark_feeling_query(&[17], false);
    q.flags |= Q::FLAG_CHECK_TRINKETS;
    q.trinket_transmute_mask = 1 << 6;
    q.trinket_transmute_limit = 1;
    q
}

#[test]
fn analytical_probabilities_match_exact_combinatorics() {
    let row = ring_of_wealth_query();
    let p_row = analytical_fast_survival(&row).unwrap();
    assert!((p_row - (5.0 / 17.0) * (1.0 / 14.0)).abs() < 1e-12);

    let one_trinket = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 1 << 0,
        ..FlatPreflightQuery::default()
    };
    assert!((analytical_fast_survival(&one_trinket).unwrap() - 4.0 / 17.0).abs() < 1e-12);

    let two_trinkets = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 0b11,
        ..FlatPreflightQuery::default()
    };
    assert!((analytical_fast_survival(&two_trinkets).unwrap() - 12.0 / 272.0).abs() < 1e-12);

    let three_trinkets = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 0b111,
        ..FlatPreflightQuery::default()
    };
    assert!((analytical_fast_survival(&three_trinkets).unwrap() - 24.0 / 4080.0).abs() < 1e-12);

    let four_trinkets = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 0b1111,
        ..FlatPreflightQuery::default()
    };
    assert!((analytical_fast_survival(&four_trinkets).unwrap() - 1.0 / 2380.0).abs() < 1e-12);

    let five_trinkets = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 0b1_1111,
        ..FlatPreflightQuery::default()
    };
    assert_eq!(analytical_fast_survival(&five_trinkets), Some(0.0));

    let any_two = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS | Q::FLAG_TRINKET_MODE_ANY,
        trinket_offer_mask: 0b11,
        ..FlatPreflightQuery::default()
    };
    assert!((analytical_fast_survival(&any_two).unwrap() - 116.0 / 272.0).abs() < 1e-12);

    let mixed = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 1 << 0,
        trinket_transmute_mask: 1 << 1,
        trinket_transmute_limit: 1,
        ..FlatPreflightQuery::default()
    };
    assert!((analytical_fast_survival(&mixed).unwrap() - 1.0 / 17.0).abs() < 1e-12);

    let two_dark = dark_feeling_query(&[2, 3], false);
    assert!((analytical_fast_survival(&two_dark).unwrap() - 1.0 / 196.0).abs() < 1e-12);

    let mut grass_override = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_FEELINGS | Q::FLAG_FEELINGS_TRINKET_OVERRIDE,
        ..FlatPreflightQuery::default()
    };
    grass_override.floor_feeling_masks[0] = (1_u32 << 3) << (2 * 8);
    grass_override.depth_bounds[0] = 2;
    assert!((analytical_fast_survival(&grass_override).unwrap() - 8.0 / 14.0).abs() < 1e-12);

    let dark_with_override = dark_feeling_query(&[17], true);
    assert!((analytical_fast_survival(&dark_with_override).unwrap() - 1.0 / 14.0).abs() < 1e-12);

    for post_flag in [
        Q::FLAG_CHECK_DECKS,
        Q::FLAG_CHECK_VAULT_SUPERSET,
        Q::FLAG_CHECK_WANDMAKER,
        Q::FLAG_CHECK_BLACKSMITH,
    ] {
        let q = FlatPreflightQuery {
            flags: Q::FLAG_CHECK_TRINKETS | post_flag,
            trinket_offer_mask: 1,
            ..FlatPreflightQuery::default()
        };
        assert!(has_post_run_init_filter(&q));
        assert_eq!(analytical_fast_survival(&q), None);
        assert_eq!(
            max_auto_survival_ratio(GpuAdapterClass::Integrated, &q, 12),
            (3, 100)
        );
    }

    let unsat = FlatPreflightQuery {
        flags: Q::FLAG_UNSATISFIABLE,
        ..FlatPreflightQuery::default()
    };
    assert_eq!(analytical_fast_survival(&unsat), Some(0.0));
    assert_eq!(
        analytical_fast_survival(&FlatPreflightQuery::default()),
        None
    );
}

#[test]
fn routing_and_measured_gate_respect_adapter_class_workers_and_filters() {
    let row = ring_of_wealth_query();
    assert_eq!(
        max_auto_survival_ratio(GpuAdapterClass::Integrated, &row, 12),
        (1, 100)
    );
    assert_eq!(
        max_auto_survival_ratio(GpuAdapterClass::Integrated, &row, 4),
        (3, 100)
    );
    assert_eq!(
        max_auto_survival_ratio(GpuAdapterClass::Discrete, &row, 12),
        (3, 100)
    );
    assert_eq!(
        max_auto_survival_ratio(GpuAdapterClass::MobileTile, &row, 8),
        (3, 100)
    );
    assert!(matches!(
        static_auto_route(GpuAdapterClass::Integrated, &row, 12),
        AutoRouteDecision::SkipLowGain { expected_survival } if expected_survival > 0.02
    ));
    assert_eq!(
        static_auto_route(GpuAdapterClass::Integrated, &row, 4),
        AutoRouteDecision::UseGpu
    );
    assert_eq!(
        static_auto_route(GpuAdapterClass::Discrete, &row, 12),
        AutoRouteDecision::UseGpu
    );

    let two_dark = dark_feeling_query(&[2, 3], false);
    assert_eq!(
        static_auto_route(GpuAdapterClass::Integrated, &two_dark, 12),
        AutoRouteDecision::UseGpu
    );
    let one_dark = dark_feeling_query(&[17], false);
    assert!(matches!(
        static_auto_route(GpuAdapterClass::Integrated, &one_dark, 12),
        AutoRouteDecision::SkipLowGain { .. }
    ));

    let two_trinkets = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 0b11,
        ..FlatPreflightQuery::default()
    };
    assert!(matches!(
        static_auto_route(GpuAdapterClass::Integrated, &two_trinkets, 12),
        AutoRouteDecision::SkipLowGain { .. }
    ));
    let three_trinkets = FlatPreflightQuery {
        flags: Q::FLAG_CHECK_TRINKETS,
        trinket_offer_mask: 0b111,
        ..FlatPreflightQuery::default()
    };
    assert_eq!(
        static_auto_route(GpuAdapterClass::Integrated, &three_trinkets, 12),
        AutoRouteDecision::UseGpu
    );

    assert!(passes_measured_gain_gate(
        GpuAdapterClass::Integrated,
        &row,
        12,
        10_000,
        100
    ));
    assert!(!passes_measured_gain_gate(
        GpuAdapterClass::Integrated,
        &row,
        12,
        10_000,
        101
    ));
    assert!(passes_measured_gain_gate(
        GpuAdapterClass::Discrete,
        &row,
        12,
        10_000,
        300
    ));
    assert!(!passes_measured_gain_gate(
        GpuAdapterClass::Discrete,
        &row,
        12,
        10_000,
        301
    ));
}
