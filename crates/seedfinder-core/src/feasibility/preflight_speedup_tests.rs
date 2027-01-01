//! End-to-end differential tests for lazy room probing, multi-copy Wand/Ring
//! deck bounds, and 1,024-seed compact `room_decks` equivalence.

use crate::auto_trinkets;
use crate::feasibility::QueryPlan;
use crate::feasibility::quest_preflight::SeedPreflight;
use crate::feasibility::seed_preview::PreflightConfig;
use crate::flat_engine::Tier1Pool;
use crate::level_prelude::LimitedDrops;
use crate::main_world::CanonicalMainWorldGenerator;
use crate::query::{SearchQuery, scout_matches};
use crate::rng::{DepthSeedStream, RandomStack};
use crate::room_decks::{
    SelectedSpecialRoom, begin_special_floor, is_boss_depth, secrets_for_floor, select_secret_room,
    select_special_room,
};
use crate::run::{
    ConsumableSpecialRoom, EquipmentSpecialRoom, RunState, SpecialRoomKind, SpecialRoomState,
    initialize_run,
};
use crate::seed::DungeonSeed;

fn seed_at(index: u64) -> DungeonSeed {
    DungeonSeed::new((index * 4_123_456_789 + 987_654_321) % crate::seed::TOTAL_SEEDS).unwrap()
}

fn without_preflight(plan: &QueryPlan) -> QueryPlan {
    let mut reference = plan.clone();
    reference.preflight_config = PreflightConfig::default();
    reference
}

#[test]
fn presets_sources_or_slots_and_halls_match_ungated() {
    let docs = [
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"melee_weapon","upgrade":3,"max_depth":7},{"kind":"armor","effect":["Camouflage"]}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":true,"requirements":[{"kind":"melee_weapon","upgrade":3,"max_depth":7},{"kind":"armor","effect":["Camouflage"]}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"kind":"melee_weapon","tier":{"at_least":4},"upgrade":3},{"item":"ring_arcana","upgrade":{"at_least":2}}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":true,"requirements":[{"kind":"melee_weapon","tier":{"at_least":4},"upgrade":3},{"item":"ring_arcana","upgrade":{"at_least":2}}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"wandmaker_quest":"corpse_dust","requirements":[{"kind":"wand","upgrade":{"at_least":2}},{"kind":"armor","tier":{"at_least":4},"upgrade":{"at_least":2}}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"melee_weapon","upgrade":3,"source":"chest"}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":true,"requirements":[{"kind":"melee_weapon","upgrade":3,"source":"chest"}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"weapon","source":"statue","upgrade":{"at_least":1}}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"ring","source":"crystal_chest"}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"weapon","source":"sacrificial_fire","upgrade":{"at_least":2}}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"kind":"armor","source":"tomb","upgrade":{"at_least":1}}]}"#,
        r#"{"max_depth":14,"auto_apply_trinket":false,"requirements":[{"any_of":[{"kind":"melee_weapon","upgrade":3,"source":"chest"},{"item":"plate_armor","upgrade":2,"source":"blacksmith_reward"}]}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"kind":"wand","upgrade":3},{"kind":"armor","upgrade":3,"source":"blacksmith_reward"},{"kind":"ring","upgrade":{"at_least":3}}]}"#,
    ];
    let seeds: Vec<DungeonSeed> = (0..64_u64).map(seed_at).collect();
    let generator = CanonicalMainWorldGenerator;
    let mut matches = 0_usize;
    for doc in docs {
        let query: SearchQuery = crate::json_query::decode(doc).unwrap();
        query.validate().unwrap();
        let plan = QueryPlan::analyze(&query);
        let reference = without_preflight(&plan);
        let actual = auto_trinkets::search_batch(&generator, &query, &plan, &seeds);
        let expected = auto_trinkets::search_batch(&generator, &query, &reference, &seeds);
        for (idx, (a, e)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(a.is_some(), e.is_some(), "doc={doc} seed={}", seeds[idx]);
            if let (Some(a), Some(e)) = (a, e) {
                assert_eq!(a.recipe, e.recipe, "doc={doc}");
                assert_eq!(a.world, e.world, "doc={doc}");
                assert_eq!(
                    scout_matches(&a.world, &query),
                    scout_matches(&e.world, &query)
                );
                matches += 1;
            }
        }
    }
    assert!(matches >= 20);
}

#[test]
fn multi_copy_wand_and_ring_preflight_is_exact_and_prunes() {
    let docs = [
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_disintegration","upgrade":{"at_least":1}},{"item":"wand_disintegration"}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":true,"requirements":[{"item":"wand_disintegration"},{"item":"wand_disintegration"},{"item":"wand_disintegration"}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_regrowth","max_depth":9},{"item":"wand_regrowth","max_depth":19}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_transfusion"},{"item":"wand_transfusion"}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_lightning","upgrade":{"at_least":1}},{"item":"wand_lightning"},{"kind":"wand","allow_extra_copies":true}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"ring_energy"},{"item":"ring_energy"}]}"#,
        r#"{"max_depth":19,"auto_apply_trinket":true,"requirements":[{"item":"ring_wealth","max_depth":14},{"item":"ring_wealth","max_depth":19}]}"#,
    ];
    let seeds: Vec<DungeonSeed> = (0..128_u64).map(seed_at).collect();
    let generator = CanonicalMainWorldGenerator;
    let mut matches = 0_usize;
    for doc in docs {
        let query: SearchQuery = crate::json_query::decode(doc).unwrap();
        query.validate().unwrap();
        let plan = QueryPlan::analyze(&query);
        let reference = without_preflight(&plan);
        let actual = auto_trinkets::search_batch(&generator, &query, &plan, &seeds);
        let expected = auto_trinkets::search_batch(&generator, &query, &reference, &seeds);
        for (idx, (a, e)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(a.is_some(), e.is_some(), "doc={doc} seed={}", seeds[idx]);
            if let (Some(a), Some(e)) = (a, e) {
                assert_eq!(a.world, e.world, "doc={doc}");
                matches += 1;
            }
        }
    }
    assert!(matches >= 10);

    let single = crate::json_query::decode(
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_disintegration"}]}"#,
    )
    .unwrap();
    let triple = crate::json_query::decode(
        r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"wand_disintegration"},{"item":"wand_disintegration"},{"item":"wand_disintegration"}]}"#,
    )
    .unwrap();
    let (p1, p3) = (QueryPlan::analyze(&single), QueryPlan::analyze(&triple));
    let mut pool = Tier1Pool::new();
    let (mut pruned_1x, mut pruned_3x) = (0_usize, 0_usize);
    for &seed in &seeds {
        let run = RunState::new(i64::try_from(seed.value()).unwrap());
        if SeedPreflight::init_with_pool(&p1, &run, Some(None), false, &mut pool).is_err() {
            pruned_1x += 1;
        }
        if SeedPreflight::init_with_pool(&p3, &run, Some(None), false, &mut pool).is_err() {
            pruned_3x += 1;
        }
    }
    assert!(
        pruned_3x >= pruned_1x + 5,
        "expected multi-copy pruning: 1x={pruned_1x} 3x={pruned_3x}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn compact_room_decks_matches_vec_reference_across_1024_seeds() {
    use ConsumableSpecialRoom as C;
    use EquipmentSpecialRoom as E;
    use SelectedSpecialRoom as Sel;
    use SpecialRoomKind as S;

    let is_crystal = |r: Sel| {
        matches!(
            r,
            Sel::Pit
                | Sel::Scheduled(
                    S::Equipment(E::CrystalVault | E::CrystalChoice)
                        | S::Consumable(C::CrystalPath)
                )
        )
    };
    let is_potion = |r: Sel| {
        matches!(
            r,
            Sel::Scheduled(
                S::Equipment(E::Pool | E::Sentry)
                    | S::Consumable(C::Storage | C::ToxicGas | C::MagicalFire | C::Traps)
            )
        )
    };
    let weak = Sel::Scheduled(S::Equipment(E::WeakFloor));
    let ref_select = |st: &mut SpecialRoomState,
                      deck: &mut Vec<Sel>,
                      depth: i32,
                      rng: &mut RandomStack|
     -> Sel {
        if st.pit_needed_depth == depth {
            st.pit_needed_depth = -1;
            deck.retain(|&r| !is_crystal(r));
            return Sel::Pit;
        }
        if let Some(pos) = deck.iter().position(|&r| r == Sel::Laboratory) {
            return deck.remove(pos);
        }
        if is_boss_depth(depth + 1) {
            deck.retain(|&r| r != weak);
        }
        let mut idx = rng.chances(&[6.0, 3.0, 1.0]).unwrap();
        while idx >= deck.len() {
            idx -= 1;
        }
        let sel = deck[idx];
        if sel == weak {
            st.pit_needed_depth = depth + 1;
        }
        if is_crystal(sel) {
            deck.retain(|&r| !is_crystal(r));
        } else if is_potion(sel) {
            deck.retain(|&r| !is_potion(r));
        } else {
            deck.retain(|&r| r != sel);
        }
        if let Sel::Scheduled(kind) = sel
            && let Some(pos) = st.run_specials.iter().position(|&r| r == kind)
        {
            st.run_specials[pos..].rotate_left(1);
        }
        sel
    };

    for idx in 0..1024_u64 {
        let seed = i64::try_from(seed_at(idx).value()).unwrap();
        let (mut a, mut b) = (initialize_run(seed), initialize_run(seed));
        let (mut lim_a, mut lim_b) = (LimitedDrops::default(), LimitedDrops::default());
        let (mut actual_seeds, mut ref_seeds) =
            (DepthSeedStream::new(seed), DepthSeedStream::new(seed));
        let (mut ra, mut rb) = (
            RandomStack::with_base_seed(0),
            RandomStack::with_base_seed(0),
        );
        for d in (1..=24_i32).filter(|d| d % 5 != 0) {
            ra.push(actual_seeds.next_for_depth(u32::try_from(d).unwrap()));
            rb.push(ref_seeds.next_for_depth(u32::try_from(d).unwrap()));
            let mut da = begin_special_floor(&a.special_rooms, &mut lim_a, d, &mut ra);
            let mut db = Vec::with_capacity(20);
            if lim_b.laboratory_needed(d, &mut rb) {
                lim_b.record_laboratory();
                db.push(Sel::Laboratory);
            }
            db.extend(b.special_rooms.run_specials.into_iter().map(Sel::Scheduled));
            assert_eq!(da.rooms(), db.as_slice());
            for _ in 0..4 {
                let pa = select_special_room(&mut a.special_rooms, &mut da, d, &mut ra);
                let pb = ref_select(&mut b.special_rooms, &mut db, d, &mut rb);
                assert_eq!(pa, pb);
                assert_eq!(da.rooms(), db.as_slice());
                assert_eq!(a.special_rooms, b.special_rooms);
            }
            let na = secrets_for_floor(&mut a.secret_rooms.region_secrets, d, &mut ra);
            let nb = secrets_for_floor(&mut b.secret_rooms.region_secrets, d, &mut rb);
            assert_eq!(na, nb);
            for _ in 0..na {
                let pick_b =
                    b.secret_rooms.run_secrets[rb.chances(&[6.0, 3.0, 1.0]).unwrap_or_default()];
                let pos = b
                    .secret_rooms
                    .run_secrets
                    .iter()
                    .position(|&r| r == pick_b)
                    .unwrap();
                b.secret_rooms.run_secrets[pos..].rotate_left(1);
                assert_eq!(
                    select_secret_room(&mut a.secret_rooms.run_secrets, &mut ra),
                    pick_b
                );
                assert_eq!(a.secret_rooms.run_secrets, b.secret_rooms.run_secrets);
            }
            ra.pop();
            rb.pop();
        }
    }
}
