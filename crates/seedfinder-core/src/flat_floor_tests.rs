//! Bit-exact parity tests for the unified Tier-1 flat floor engine, Phase 4C
//! fused painter, pooled Imp Vault, `#[cold]` Tier-2 fallback, and `K=32` batching.

use crate::catalog::ItemId;
use crate::challenges::Challenges;
use crate::flat_abi::FlatWorldOut;
use crate::flat_engine::painter_doors::{MAX_DOOR_ROOMS, normalize_rooms_flat};
use crate::flat_engine::{
    BATCH_K, FlatFloorError, Tier1Pool, generate_batch_flat, generate_regular_floor_flat,
    generate_world_flat, generate_world_flat_out,
};
use crate::flat_scratch::FlatFallback;
use crate::geometry::Rect;
use crate::level::{Feeling, Level};
use crate::level_prelude::LimitedDrops;
use crate::main_world::generate_main_world_reference;
use crate::model::{GeneratedWorld, ItemSource};
use crate::quests::QuestState;
use crate::rng::{DepthSeedStream, RandomStack};
use crate::room::{ConnectionRoomKind, Room};
use crate::run::RunState;
use crate::seed::DungeonSeed;
use crate::shop::ShopRunState;
use crate::trinkets::initial_offers;

fn assert_world_eq(seed: DungeonSeed, label: &str, flat: &GeneratedWorld, canon: &GeneratedWorld) {
    assert_eq!(flat.seed, canon.seed, "{label} seed {seed}");
    assert_eq!(
        flat.feelings, canon.feelings,
        "{label} feelings mismatch on {seed}"
    );
    assert_eq!(
        flat.floor_rooms, canon.floor_rooms,
        "{label} floor_rooms mismatch on {seed}"
    );
    assert_eq!(
        flat.quests, canon.quests,
        "{label} quests mismatch on {seed}"
    );
    assert_eq!(
        flat.ring_gems, canon.ring_gems,
        "{label} ring_gems mismatch on {seed}"
    );
    assert_eq!(
        flat.artifact_decks, canon.artifact_decks,
        "{label} artifact_decks mismatch on {seed}"
    );
    assert_eq!(flat.items, canon.items, "{label} items mismatch on {seed}");
}

#[test]
fn flat_scalar_and_batch_match_canonical_across_269_seeds_depth_24() {
    let mut seeds: Vec<DungeonSeed> = (0_u64..256).map(|v| DungeonSeed::new(v).unwrap()).collect();
    for code in ["AAA-AAA-AAA", "ABC-DEF-GHI", "HEL-LOO-WRD"] {
        seeds.push(DungeonSeed::from_code(code).unwrap());
    }
    for v in [
        1024_u64,
        4096,
        65_537,
        1_234_567,
        9_876_543,
        42_424_242,
        111_222_333,
        555_666_777,
        999_999_999,
        2_345_678_901,
    ] {
        seeds.push(DungeonSeed::new(v).unwrap());
    }
    assert_eq!(seeds.len(), 269); // 8 full K=32 batches + 13-seed tail

    let mut pool = Tier1Pool::new();
    let batched = generate_batch_flat(&seeds, 24, Challenges::NONE, None, true, &mut pool);
    assert_eq!(batched.len(), seeds.len());

    let mut vault_seeds = 0_usize;
    for (idx, (&seed, batch_res)) in seeds.iter().zip(batched.iter()).enumerate() {
        let canon = generate_main_world_reference(seed, 24, Challenges::NONE, None)
            .expect("canonical world");
        let sw = generate_world_flat(seed, 24, Challenges::NONE, None, true, &mut pool)
            .unwrap_or_else(|e| panic!("scalar err on #{idx} {seed}: {e}"));
        let bw = batch_res
            .as_ref()
            .unwrap_or_else(|e| panic!("batch err on #{idx} {seed}: {e}"));
        assert_world_eq(seed, "scalar", &sw, &canon);
        assert_world_eq(seed, "batch", bw, &canon);
        if sw
            .items
            .iter()
            .any(|it| it.source == ItemSource::VaultTreasure)
        {
            vault_seeds += 1;
        }
    }
    assert!(
        vault_seeds > 150,
        "expected >150 Imp Vault seeds, got {vault_seeds}"
    );
}

#[test]
fn flat_matches_canonical_at_all_region_and_boss_boundaries() {
    let seeds: Vec<DungeonSeed> = (0_u64..10)
        .map(|v| DungeonSeed::new(v * 37 + 3).unwrap())
        .collect();
    let mut pool = Tier1Pool::new();
    for depth in [1_u8, 4, 5, 6, 9, 10, 14, 15, 19, 20, 21, 24] {
        let batched = generate_batch_flat(&seeds, depth, Challenges::NONE, None, true, &mut pool);
        for (&seed, bres) in seeds.iter().zip(batched.iter()) {
            let canon = generate_main_world_reference(seed, depth, Challenges::NONE, None).unwrap();
            let sw =
                generate_world_flat(seed, depth, Challenges::NONE, None, true, &mut pool).unwrap();
            let bw = bres.as_ref().unwrap();
            assert_world_eq(seed, &format!("scalar d{depth}"), &sw, &canon);
            assert_world_eq(seed, &format!("batch d{depth}"), bw, &canon);
        }
    }
    assert_eq!(
        generate_world_flat(seeds[0], 0, Challenges::NONE, None, true, &mut pool),
        Err(FlatFloorError::InvalidDepth(0))
    );
    assert_eq!(
        generate_world_flat(seeds[0], 25, Challenges::NONE, None, true, &mut pool),
        Err(FlatFloorError::InvalidDepth(25))
    );
}

#[test]
fn flat_matches_canonical_with_level_generation_challenges() {
    let seeds: Vec<DungeonSeed> = (0_u64..32)
        .map(|v| DungeonSeed::new(v * 13 + 7).unwrap())
        .collect();
    let mut pool = Tier1Pool::new();
    let chall = Challenges::LEVEL_GENERATION;
    let batched = generate_batch_flat(&seeds, 24, chall, None, true, &mut pool);
    for (&seed, bres) in seeds.iter().zip(batched.iter()) {
        let canon = generate_main_world_reference(seed, 24, chall, None).unwrap();
        let sw = generate_world_flat(seed, 24, chall, None, true, &mut pool).unwrap();
        let bw = bres.as_ref().unwrap();
        assert_world_eq(seed, "chall scalar", &sw, &canon);
        assert_world_eq(seed, "chall batch", bw, &canon);
    }
}

#[test]
fn flat_matches_canonical_with_trinket_choices() {
    let mut pool = Tier1Pool::new();
    let trinkets = [
        ItemId::MossyClump,
        ItemId::TrapMechanism,
        ItemId::MimicTooth,
        ItemId::RatSkull,
        ItemId::ExoticCrystals,
    ];
    for trinket in trinkets {
        let seeds: Vec<DungeonSeed> = (0_u64..8)
            .map(|i| DungeonSeed::new(100 + i * 19 + u64::from(trinket as u8)).unwrap())
            .collect();
        let batched =
            generate_batch_flat(&seeds, 24, Challenges::NONE, Some(trinket), true, &mut pool);
        for (&seed, bres) in seeds.iter().zip(batched.iter()) {
            let canon =
                generate_main_world_reference(seed, 24, Challenges::NONE, Some(trinket)).unwrap();
            let sw =
                generate_world_flat(seed, 24, Challenges::NONE, Some(trinket), true, &mut pool)
                    .unwrap();
            let bw = bres.as_ref().unwrap();
            assert_world_eq(seed, &format!("trinket {trinket:?} scalar"), &sw, &canon);
            assert_world_eq(seed, &format!("trinket {trinket:?} batch"), bw, &canon);
        }
    }
    for v in 0_u64..16 {
        let seed = DungeonSeed::new(v + 500).unwrap();
        let offer = initial_offers(seed)[0];
        let canon = generate_main_world_reference(seed, 24, Challenges::NONE, Some(offer)).unwrap();
        let sw =
            generate_world_flat(seed, 24, Challenges::NONE, Some(offer), true, &mut pool).unwrap();
        assert_world_eq(seed, "initial_offer", &sw, &canon);
    }
}

#[test]
fn pooled_level_and_zero_alloc_out_reuse_buffers_including_vault() {
    let mut pool = Tier1Pool::new();
    let mut out: FlatWorldOut = bytemuck::Zeroable::zeroed();
    let mut saw_vault = false;
    let mut cap_after_warm = 0_usize;
    for v in 0_u64..16 {
        let seed = DungeonSeed::new(v).unwrap();
        generate_world_flat_out(seed, 24, Challenges::NONE, None, true, &mut pool, &mut out)
            .unwrap();
        let world = out.to_generated_world().unwrap();
        saw_vault |= world
            .items
            .iter()
            .any(|i| i.source == ItemSource::VaultTreasure);
        if pool.level.flat_mode {
            assert!(pool.level.passable.is_empty());
            assert!(pool.level.heap_cells.is_empty());
            assert!(pool.level.mob_cells.is_empty());
        }
        if v == 0 {
            cap_after_warm = pool.level.map.cells.capacity();
        }
    }
    assert!(
        saw_vault,
        "expected at least one Imp Vault in warm reuse loop"
    );
    assert!(cap_after_warm > 0 && pool.level.map.cells.capacity() <= 8192);
    assert_eq!(BATCH_K, 32);
}

#[test]
fn strict_tier1_floor_returns_flat_fallback_on_oversized_and_room_cap() {
    let mut lv = Level::new(1, Feeling::None);
    lv.reset_for_floor(1, Feeling::None, true);
    let mk = |rect| {
        let mut r = Room::connection(ConnectionRoomKind::Tunnel);
        r.bounds = rect;
        r
    };
    let mut wide = [mk(Rect::new(0, 0, 64, 5))];
    assert!(matches!(
        normalize_rooms_flat(&mut lv, &mut wide),
        Err(FlatFallback::GridExtentExceeded { width: 67, .. })
    ));
    let mut too_many: Vec<Room> = (0..=MAX_DOOR_ROOMS)
        .map(|_| mk(Rect::new(0, 0, 4, 4)))
        .collect();
    assert_eq!(
        normalize_rooms_flat(&mut lv, &mut too_many),
        Err(FlatFallback::RoomCapExceeded(MAX_DOOR_ROOMS + 1))
    );

    // Confirm real oversized floor returns Err(FlatFloorError::Fallback(GridExtentExceeded))
    // from strict `generate_regular_floor_flat`.
    let mut pool = Tier1Pool::new();
    let mut saw_real_fallback = false;
    'outer: for v in 0_u64..16 {
        let dseed = i64::try_from(v).unwrap();
        let mut run = RunState::with_challenges_for_search(dseed, Challenges::NONE);
        let (mut lim, mut q, mut shop) = (
            LimitedDrops::default(),
            QuestState::new(),
            ShopRunState::default(),
        );
        let mut stream = DepthSeedStream::new(dseed);
        let mut rng = RandomStack::with_base_seed(0);
        rng.skip_cosmetics = true;
        for d in (1_u32..=24).filter(|&d| !matches!(d, 5 | 10 | 15 | 20)) {
            let root = stream.next_for_depth(d);
            rng.push(root);
            let res = generate_regular_floor_flat(
                &mut run, &mut lim, &mut q, &mut shop, d, &mut pool, &mut rng,
            );
            rng.pop();
            if matches!(
                res,
                Err(FlatFloorError::Fallback(
                    FlatFallback::GridExtentExceeded { .. }
                ))
            ) {
                saw_real_fallback = true;
                break 'outer;
            }
        }
    }
    assert!(
        saw_real_fallback,
        "expected at least one real >64x64 floor in seeds 0..16"
    );
}
