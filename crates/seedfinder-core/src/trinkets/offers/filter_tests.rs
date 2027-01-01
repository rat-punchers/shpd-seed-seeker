use super::*;
use crate::catalog::ItemKind;
use crate::generator::random_category;
use crate::query::Requirement;
use crate::rng::RandomStack;

fn req(id: ItemId, t: u8) -> Requirement {
    Requirement {
        item: Some(id),
        trinket_transmutations: t,
        ..Requirement::any(ItemKind::Trinket)
    }
}

fn blanket(id: ItemId, t: u8) -> Requirement {
    Requirement {
        blanket: true,
        ..req(id, t)
    }
}

fn any_trinket(t: u8) -> Requirement {
    Requirement {
        trinket_transmutations: t,
        ..Requirement::any(ItemKind::Trinket)
    }
}

fn ref_kuhn(slot: usize, choices: &[u32], owners: &mut [usize; 17], seen: &mut u32) -> bool {
    let mut rem = choices[slot] & !*seen;
    while rem != 0 {
        let card = rem.trailing_zeros() as usize;
        *seen |= 1_u32 << card;
        if owners[card] == usize::MAX || ref_kuhn(owners[card], choices, owners, seen) {
            owners[card] = slot;
            return true;
        }
        rem &= !*seen;
    }
    false
}

/// Independent exact reference oracle over a concrete 17-card deck order.
fn reference_slots_fit(slots: &[Vec<Requirement>], order: &[ItemId; 17]) -> bool {
    let mut nb_choices = Vec::new();
    for slot in slots {
        if slot.is_empty() {
            return false;
        }
        let mut mask = 0_u32;
        for r in slot {
            let lim = (INITIAL_OFFER_COUNT + usize::from(r.trinket_transmutations)).min(17);
            for (pos, &id) in order.iter().take(lim).enumerate() {
                let matched = match r.item {
                    Some(wanted) => wanted == id,
                    None => r.kind == ItemKind::Trinket,
                };
                if matched {
                    mask |= 1_u32 << pos;
                }
            }
        }
        if mask == 0 {
            return false;
        }
        if !slot[0].blanket {
            nb_choices.push(mask);
        }
    }
    if nb_choices.len() > 17 {
        return false;
    }
    let mut owners = [usize::MAX; 17];
    (0..nb_choices.len()).all(|s| ref_kuhn(s, &nb_choices, &mut owners, &mut 0))
}

#[allow(clippy::too_many_lines)]
fn differential_cases() -> Vec<(&'static str, Vec<Vec<Requirement>>, u8, bool)> {
    let ids = TRINKET_IDS;
    let all_17_t13: Vec<Vec<Requirement>> = ids.iter().map(|&id| vec![req(id, 13)]).collect();
    let mut over_17 = all_17_t13.clone();
    over_17.push(vec![req(ids[0], 13)]);

    vec![
        ("single_t0", vec![vec![req(ids[0], 0)]], 4, false),
        (
            "four_trinkets_t0",
            (0..4).map(|i| vec![req(ids[i], 0)]).collect(),
            4,
            false,
        ),
        ("single_t1_5draw", vec![vec![req(ids[5], 1)]], 5, false),
        (
            "mixed_t0_t1",
            vec![vec![req(ids[0], 0)], vec![req(ids[5], 1)]],
            5,
            false,
        ),
        ("single_t5", vec![vec![req(ids[8], 5)]], 9, false),
        (
            "mixed_t0_t5_early",
            vec![vec![req(ids[1], 0)], vec![req(ids[8], 5)]],
            9,
            false,
        ),
        ("single_t12", vec![vec![req(ids[15], 12)]], 16, false),
        ("single_t13_always", vec![vec![req(ids[16], 13)]], 0, false),
        ("all_17_t13", all_17_t13, 0, false),
        ("over_17_impossible", over_17, 0, false),
        (
            "dup_singleton_impossible",
            vec![vec![req(ids[0], 0)], vec![req(ids[0], 2)]],
            0,
            false,
        ),
        (
            "five_t0_impossible",
            (0..5).map(|i| vec![req(ids[i], 0)]).collect(),
            0,
            false,
        ),
        (
            "or_overlap_t0_match",
            vec![
                vec![req(ids[0], 0), req(ids[1], 0)],
                vec![req(ids[0], 0), req(ids[1], 0)],
            ],
            4,
            true,
        ),
        (
            "or_overlap_mixed_always",
            vec![
                vec![req(ids[0], 0), req(ids[1], 13)],
                vec![req(ids[1], 13), req(ids[2], 1)],
                vec![req(ids[0], 0), req(ids[2], 1), req(ids[3], 5)],
            ],
            9,
            true,
        ),
        (
            "mixed_limit_or",
            vec![vec![req(ids[4], 1), req(ids[5], 8)]],
            12,
            false,
        ),
        (
            "blanket_tightens_nb",
            vec![vec![req(ids[2], 3)], vec![blanket(ids[2], 0)]],
            4,
            false,
        ),
        (
            "blanket_does_not_reserve",
            vec![
                vec![blanket(ids[0], 0)],
                vec![req(ids[0], 0), req(ids[1], 1)],
            ],
            4,
            false,
        ),
        (
            "blanket_or_plus_nb_or",
            vec![
                vec![blanket(ids[0], 1), blanket(ids[1], 1)],
                vec![req(ids[0], 1), req(ids[1], 1)],
            ],
            5,
            false,
        ),
        (
            "five_distinct_blankets_t0",
            (0..5).map(|i| vec![blanket(ids[i], 0)]).collect(),
            0,
            false,
        ),
        (
            "five_same_blanket_t0",
            (0..5).map(|_| vec![blanket(ids[0], 0)]).collect(),
            4,
            false,
        ),
        (
            "catalyst_alone_impossible",
            vec![vec![req(ItemId::TrinketCatalyst, 0)]],
            0,
            false,
        ),
        (
            "catalyst_in_or_ignored",
            vec![vec![req(ItemId::TrinketCatalyst, 0), req(ids[3], 1)]],
            5,
            false,
        ),
        ("any_trinket_alone", vec![vec![any_trinket(0)]], 0, false),
        (
            "four_t0_plus_any_t0_impossible",
            (0..4)
                .map(|i| vec![req(ids[i], 0)])
                .chain(std::iter::once(vec![any_trinket(0)]))
                .collect(),
            0,
            false,
        ),
        (
            "four_t1_plus_any_t0",
            (0..4)
                .map(|i| vec![req(ids[i], 1)])
                .chain(std::iter::once(vec![any_trinket(0)]))
                .collect(),
            5,
            false,
        ),
    ]
}

#[test]
fn offer_filter_matches_reference_across_1024_seeds_and_edge_cases() {
    let cases = differential_cases();
    let compiled: Vec<_> = cases
        .iter()
        .map(|(name, slots, exp_max, exp_match)| {
            let f = OfferFilter::compile(slots);
            assert_eq!(f.max_draw(), *exp_max, "{name}: max_draw");
            assert_eq!(f.needs_matching(), *exp_match, "{name}: needs_matching");
            (*name, slots, f)
        })
        .collect();

    for raw in 0..1024_i64 {
        let order = order_for_dungeon_seed(raw);
        for &(name, slots, ref filter) in &compiled {
            let expected = reference_slots_fit(slots, &order);
            assert_eq!(filter.possible(raw), expected, "{name} seed={raw}");
        }
    }

    // Verify `possible_from_generator` on initial decks (all cases) and non-initial
    // dropped decks (all active cases whose prefix stays before the deck reset).
    for raw in 0..32_i64 {
        let mut generator = RunState::new(raw).generator;
        let order0 = super::super::order_from_generator(&generator);
        for &(name, slots, ref filter) in &compiled {
            assert_eq!(
                filter.possible_from_generator(&generator),
                reference_slots_fit(slots, &order0),
                "{name} seed={raw} initial"
            );
        }
        let mut rng = RandomStack::with_base_seed(raw.wrapping_add(99));
        for drop in 1..=4_u8 {
            random_category(&mut rng, &mut generator, GeneratorCategory::Trinket, 1).unwrap();
            let order = super::super::order_from_generator(&generator);
            for &(name, slots, ref filter) in &compiled {
                if filter.max_draw() > 0
                    && filter.max_draw() <= 17 - drop
                    && !name.contains("always")
                {
                    assert_eq!(
                        filter.possible_from_generator(&generator),
                        reference_slots_fit(slots, &order),
                        "{name} seed={raw} dropped={drop}"
                    );
                }
            }
        }
    }
}
