//! Integration parity suite: 1,024-seed `full24` bit-exact parity
//! (`main_world` Tier-1 vs Tier-2 reference), challenges,
//! trinket choices, gated/deferred-vault search, Imp Vault.

use shpd_seedfinder_core::main_world::{
    CanonicalMainWorldGenerator, generate_main_world, generate_main_world_gated,
    generate_main_world_reference, generate_main_world_with_challenges,
    generate_main_world_with_trinket,
};
use shpd_seedfinder_core::{
    auto_trinkets,
    catalog::ItemId,
    challenges::Challenges,
    feasibility::QueryPlan,
    json_query,
    model::{Accessibility, GeneratedWorld, ItemSource, WorldItem},
    search::{FloorGate, WorldGenerator},
    seed::DungeonSeed,
    trinkets::trinket_order,
    vault_floor::generate_vault,
};

fn seed(raw: u64) -> DungeonSeed {
    DungeonSeed::new(raw).expect("seed in range")
}

#[test]
fn flat_1024_seed_full24_parity_main_world() {
    let mut vault_seeds = 0_usize;
    let has_vault = |w: &GeneratedWorld| {
        w.items
            .iter()
            .any(|i| i.source == ItemSource::VaultTreasure)
    };
    for s in (0_u64..1024).map(seed) {
        let reference = generate_main_world_reference(s, 24, Challenges::NONE, None).unwrap();
        let mw = generate_main_world(s, 24).unwrap();
        assert_eq!(mw, reference, "main_world mismatch on {s}");
        vault_seeds += usize::from(has_vault(&mw));
    }
    assert!(vault_seeds > 600, "expected >600 vaults, got {vault_seeds}");
}

#[test]
fn flat_challenges_and_trinket_choices_parity() {
    let chall = Challenges::LEVEL_GENERATION;
    for s in (0_u64..64).map(|i| seed(i * 17 + 5)) {
        let reference = generate_main_world_reference(s, 24, chall, None).unwrap();
        let scalar = generate_main_world_with_challenges(s, 24, chall).unwrap();
        assert_eq!(scalar, reference, "chall scalar {s}");
    }

    for tr in [
        ItemId::MossyClump,
        ItemId::TrapMechanism,
        ItemId::MimicTooth,
        ItemId::RatSkull,
        ItemId::ExoticCrystals,
        ItemId::ParchmentScrap,
    ] {
        for s in (0_u64..8).map(|i| seed(2000 + i * 29 + tr as u64)) {
            let r = generate_main_world_reference(s, 24, Challenges::NONE, Some(tr)).unwrap();
            let sw = generate_main_world_with_trinket(s, 24, Challenges::NONE, Some(tr)).unwrap();
            assert_eq!(sw, r, "trinket scalar {s}");
        }
    }
    for raw in 500_u64..516 {
        let s = seed(raw);
        let offer = trinket_order(s)[0];
        let r = generate_main_world_reference(s, 24, Challenges::NONE, Some(offer)).unwrap();
        let sw = generate_main_world_with_trinket(s, 24, Challenges::NONE, Some(offer)).unwrap();
        assert_eq!(sw, r, "initial_offer {s}");
    }
}

#[test]
fn flat_gated_search_and_deferred_vault_parity() {
    let cases = [
        (
            "imp_plus4",
            r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"ring_haste","upgrade":4,"source":"imp_reward"}]}"#,
        ),
        (
            "wand_floor",
            r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[],"wandmaker_quest":"corpse_dust","floor_requirements":[{"depth":2,"feeling":"grass"}]}"#,
        ),
        (
            "def_vault",
            r#"{"max_depth":24,"auto_apply_trinket":false,"requirements":[{"item":"ring_wealth","upgrade":2},{"item":"ring_haste","upgrade":2,"source":"vault_treasure"}]}"#,
        ),
        (
            "vault_pre",
            r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"plate_armor","upgrade":3,"source":"vault_treasure"}]}"#,
        ),
    ];
    let seeds: Vec<DungeonSeed> = (0_u64..64).map(seed).collect();
    let refs24: Vec<GeneratedWorld> = seeds
        .iter()
        .map(|&s| generate_main_world_reference(s, 24, Challenges::NONE, None).unwrap())
        .collect();
    let wgen = CanonicalMainWorldGenerator;

    for (label, doc) in cases {
        let q = json_query::decode(doc).unwrap();
        let plan = QueryPlan::analyze(&q);
        let d = plan.generation_depth();
        let gb = wgen.generate_batch_gated(&seeds, d, &plan);
        let ab = auto_trinkets::search_batch(&wgen, &q, &plan, &seeds);
        for (i, &s) in seeds.iter().enumerate() {
            let mut exp = if d == 24 {
                refs24[i].clone()
            } else {
                generate_main_world_reference(s, d, Challenges::NONE, None).unwrap()
            };
            let gs = generate_main_world_gated(s, d, &plan).unwrap();
            assert_eq!(gs, gb[i], "{label} scalar vs batch {s}");
            let want = q.matches(&exp);
            assert_eq!(gs.as_ref().is_some_and(|w| q.matches(w)), want, "{label}");
            assert_eq!(ab[i].is_some(), want, "{label} auto_trinkets");
            if let Some(w) = gs.as_ref() {
                if !plan.wants_vault_treasure() {
                    exp.items
                        .retain(|it| it.source != ItemSource::VaultTreasure);
                }
                assert_eq!(w, &exp, "{label} on {s}");
            }
        }
    }
    let cq = json_query::decode(cases[1].1).unwrap();
    let cp = QueryPlan::analyze(&cq);
    let (ch, d) = (Challenges::LEVEL_GENERATION, cp.generation_depth());
    let cg =
        CanonicalMainWorldGenerator::with_challenges(ch).generate_batch_gated(&seeds[..16], d, &cp);
    for (&s, g) in seeds[..16].iter().zip(&cg) {
        let r = generate_main_world_reference(s, d, ch, None).unwrap();
        assert_eq!(g.as_ref().is_some_and(|w| cq.matches(w)), cq.matches(&r));
    }
}

#[test]
fn flat_imp_vault_direct_parity() {
    let mut checked = 0_usize;
    let by_src = |w: &GeneratedWorld, src| -> Vec<WorldItem> {
        w.items
            .iter()
            .filter(|i| i.source == src)
            .cloned()
            .collect()
    };
    for chall in [Challenges::NONE, Challenges::LEVEL_GENERATION] {
        for s in (0_u64..32).map(seed) {
            let mw = generate_main_world_with_challenges(s, 19, chall).unwrap();
            let Some(imp) = mw.quests.imp else { continue };
            let imps = by_src(&mw, ItemSource::ImpReward);
            let Accessibility::Choice { group, .. } = imps[0].accessibility else {
                panic!()
            };
            let raw = i64::try_from(s.value()).unwrap();
            let exp = generate_vault(raw, imp.depth, chall).unwrap().world_items(
                imp.depth,
                group,
                u8::try_from(imps.len()).unwrap(),
            );
            assert_eq!(by_src(&mw, ItemSource::VaultTreasure), exp, "mw vault {s}");
            checked += 1;
        }
    }
    assert!(checked >= 32, "expected >=32 vault checks, got {checked}");
}
