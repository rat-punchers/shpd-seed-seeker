//! Zero-alloc `FlatWorldOut` world driver and `K=32` region-batched execution
//! over `[FlatRunState; 32]` (`42 KiB`).

use bytemuck::Zeroable;

use crate::catalog::ItemId;
use crate::challenges::Challenges;
use crate::city_boss_shop::generate_city_boss_shop;
use crate::flat_abi::{FlatRunState, FlatWorldOut};
use crate::flat_engine::floor::generate_regular_floor_gated;
use crate::flat_engine::floor_support::{finalize_world_out, init_world_out, record_floor_out};
use crate::flat_engine::{FlatFloorError, Tier1Pool};
use crate::flat_scratch::FlatRunParts;
use crate::level_prelude::LimitedDrops;
use crate::model::GeneratedWorld;
use crate::quests::QuestState;
use crate::rng::{DepthSeedStream, RandomStack};
use crate::run::{GeneratorCategory, RunState};
use crate::seed::DungeonSeed;
use crate::shop::ShopRunState;
use crate::trinkets::TrinketEffects;

/// Seeds processed per L1i-hot region batch (`32 * 1,312 B = 41,984 B` run state).
pub const BATCH_K: usize = 32;

const REGION_STAGES: [(u8, u8); 6] = [(1, 4), (6, 9), (11, 14), (16, 19), (20, 20), (21, 24)];

#[inline]
const fn effective_target(max_depth: u8) -> Result<u8, FlatFloorError> {
    if max_depth == 0 || max_depth > 24 {
        return Err(FlatFloorError::InvalidDepth(max_depth));
    }
    Ok(match max_depth {
        5 => 4,
        10 => 9,
        15 => 14,
        other => other,
    })
}

fn init_lane_out(
    seed: DungeonSeed,
    challenges: Challenges,
    vault: bool,
    out: &mut FlatWorldOut,
) -> FlatRunParts {
    let dseed = i64::try_from(seed.value()).expect("seed fits i64");
    let mut run = RunState::with_challenges_for_search(dseed, challenges);
    run.generate_vault = vault;
    let art_seed = run
        .generator
        .category(GeneratorCategory::Artifact)
        .seed
        .unwrap_or(0);
    init_world_out(seed, art_seed, out);
    FlatRunParts {
        run,
        limited_drops: LimitedDrops::default(),
        shop: ShopRunState::default(),
        quests: QuestState::new(),
        trinket: TrinketEffects::new(None, dseed),
        depth_stream: DepthSeedStream::new(dseed),
        depth: 0,
        choice_group: 0,
        status: 0,
        artifact_dropped_per_depth: [0xFF; 25],
    }
}

fn run_stage_for_lane(
    stage: (u8, u8),
    trinket: Option<ItemId>,
    p: &mut FlatRunParts,
    alchemy_avail: &mut bool,
    pool: &mut Tier1Pool,
    out: &mut FlatWorldOut,
) -> Result<(), FlatFloorError> {
    let mut rng = RandomStack::with_base_seed(0);
    rng.skip_cosmetics = true;
    rng.trinket = p.trinket.clone();
    let dseed = p.run.dungeon_seed;
    for depth in stage.0..=stage.1 {
        let root = p.depth_stream.next_for_depth(u32::from(depth));
        rng.push(root);
        let meta = if depth == 20 {
            let shop = generate_city_boss_shop(&mut p.run, &mut p.shop, &mut rng)?;
            pool.floor_items.clear();
            pool.floor_items.extend(shop.world_items);
            None
        } else {
            let d = u32::from(depth);
            let sum = generate_regular_floor_gated(
                &mut p.run,
                &mut p.limited_drops,
                &mut p.quests,
                &mut p.shop,
                d,
                None,
                None,
                pool,
                &mut rng,
                true,
            )?
            .expect("unfiltered floor never rejects");
            if trinket.is_some() && !*alchemy_avail && sum.alchemy_available {
                *alchemy_avail = true;
            }
            Some((sum.feeling, sum.rooms))
        };
        rng.pop();
        if trinket.is_some()
            && rng.trinket.selected.is_none()
            && *alchemy_avail
            && p.limited_drops.trinket_catalyst_dropped
        {
            rng.trinket = TrinketEffects::new(trinket, dseed);
        }
        let dropped = p
            .run
            .generator
            .category(GeneratorCategory::Artifact)
            .dropped;
        record_floor_out(
            depth,
            meta,
            &mut pool.floor_items,
            &mut p.choice_group,
            dropped,
            out,
        )?;
        p.depth = depth;
    }
    p.trinket = rng.trinket;
    Ok(())
}

/// Generates one world directly into `out` (zero world-output allocations).
///
/// # Errors
/// Returns [`FlatFloorError`] on invalid depth, output overflow, or generation error.
pub fn generate_world_flat_out(
    seed: DungeonSeed,
    max_depth: u8,
    challenges: Challenges,
    selected_trinket: Option<ItemId>,
    generate_vault: bool,
    pool: &mut Tier1Pool,
    out: &mut FlatWorldOut,
) -> Result<(), FlatFloorError> {
    let target = effective_target(max_depth)?;
    let mut parts = init_lane_out(seed, challenges, generate_vault, out);
    let mut alchemy = false;
    for &(lo, hi_max) in &REGION_STAGES {
        if lo > target {
            break;
        }
        let st = (lo, hi_max.min(target));
        run_stage_for_lane(st, selected_trinket, &mut parts, &mut alchemy, pool, out)?;
    }
    finalize_world_out(parts.run.dungeon_seed, &parts.quests, out);
    Ok(())
}

/// Generates one canonical [`GeneratedWorld`] via the Tier-1 flat engine
/// (with `#[cold]` single-floor Tier-2 fallback on rare `> 64×64` floors).
///
/// # Errors
/// Returns [`FlatFloorError`] on invalid depth, output overflow, or generation error.
pub fn generate_world_flat(
    seed: DungeonSeed,
    max_depth: u8,
    challenges: Challenges,
    selected_trinket: Option<ItemId>,
    generate_vault: bool,
    pool: &mut Tier1Pool,
) -> Result<GeneratedWorld, FlatFloorError> {
    let mut out = FlatWorldOut::zeroed();
    let (tr, vt) = (selected_trinket, generate_vault);
    generate_world_flat_out(seed, max_depth, challenges, tr, vt, pool, &mut out)?;
    Ok(out.to_generated_world()?)
}

/// Region-batched `K=32` execution over `[FlatRunState; 32]` (`42 KiB`), keeping
/// L1i hot on one region at a time and writing directly into `outs`.
///
/// # Panics
/// Panics if `outs.len() != seeds.len()`.
pub fn generate_batch_flat_out(
    seeds: &[DungeonSeed],
    max_depth: u8,
    challenges: Challenges,
    selected_trinket: Option<ItemId>,
    generate_vault: bool,
    pool: &mut Tier1Pool,
    outs: &mut [Result<FlatWorldOut, FlatFloorError>],
) {
    assert_eq!(seeds.len(), outs.len(), "outs must match seeds length");
    let target = match effective_target(max_depth) {
        Ok(t) => t,
        Err(err) => {
            outs.fill(Err(err));
            return;
        }
    };
    let tr = selected_trinket;
    #[allow(clippy::large_stack_arrays)]
    let mut states = [FlatRunState::zeroed(); BATCH_K];
    for (chunk_idx, seed_chunk) in seeds.chunks(BATCH_K).enumerate() {
        let base = chunk_idx * BATCH_K;
        let out_chunk = &mut outs[base..base + seed_chunk.len()];
        let (mut active_mask, mut alchemy_mask) = (0_u32, 0_u32);
        for (i, &seed) in seed_chunk.iter().enumerate() {
            if out_chunk[i].is_err() {
                out_chunk[i] = Ok(FlatWorldOut::zeroed());
            }
            let out = out_chunk[i].as_mut().expect("initialized Ok");
            let parts = init_lane_out(seed, challenges, generate_vault, out);
            match FlatRunState::from_parts(&parts) {
                Ok(packed) => {
                    states[i] = packed;
                    active_mask |= 1_u32 << i;
                }
                Err(fb) => out_chunk[i] = Err(fb.into()),
            }
        }
        for &(lo, hi_max) in &REGION_STAGES {
            if lo > target || active_mask == 0 {
                break;
            }
            let (hi, last_stage) = (hi_max.min(target), hi_max.min(target) == target);
            for (i, slot) in out_chunk.iter_mut().enumerate() {
                let (bit, Ok(out)) = (1_u32 << i, slot.as_mut()) else {
                    continue;
                };
                if (active_mask & bit) == 0 {
                    continue;
                }
                let mut alch = (alchemy_mask & bit) != 0;
                let step =
                    states[i]
                        .to_parts()
                        .map_err(FlatFloorError::from)
                        .and_then(|mut parts| {
                            run_stage_for_lane((lo, hi), tr, &mut parts, &mut alch, pool, out)?;
                            if last_stage {
                                finalize_world_out(parts.run.dungeon_seed, &parts.quests, out);
                            } else {
                                states[i] = FlatRunState::from_parts(&parts)?;
                            }
                            Ok(())
                        });
                if alch {
                    alchemy_mask |= bit;
                }
                if let Err(err) = step {
                    *slot = Err(err);
                    active_mask &= !bit;
                }
            }
        }
    }
}

/// Region-batched `K=32` generator returning canonical [`GeneratedWorld`] results.
#[must_use]
pub fn generate_batch_flat(
    seeds: &[DungeonSeed],
    max_depth: u8,
    challenges: Challenges,
    selected_trinket: Option<ItemId>,
    generate_vault: bool,
    pool: &mut Tier1Pool,
) -> Vec<Result<GeneratedWorld, FlatFloorError>> {
    let (tr, vt) = (selected_trinket, generate_vault);
    let mut results = Vec::with_capacity(seeds.len());
    let mut chunk_outs = std::mem::take(&mut pool.batch_outs);
    let need = seeds.len().min(BATCH_K);
    if chunk_outs.len() < need {
        chunk_outs.resize_with(need, || Ok(FlatWorldOut::zeroed()));
    }
    for chunk in seeds.chunks(BATCH_K) {
        let slice = &mut chunk_outs[..chunk.len()];
        generate_batch_flat_out(chunk, max_depth, challenges, tr, vt, pool, slice);
        for res in slice.iter() {
            results.push(match res {
                Ok(out) => out.to_generated_world().map_err(FlatFloorError::from),
                Err(err) => Err(err.clone()),
            });
        }
    }
    pool.batch_outs = chunk_outs;
    results
}
