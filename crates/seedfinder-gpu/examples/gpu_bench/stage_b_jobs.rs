//! Deterministic Stage-B job generators for `gpu_bench`.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use shpd_seedfinder_core::builder::RegularLevelBuilder;
use shpd_seedfinder_core::flat_abi::{
    FlatBuilderGraph, FlatGridBuilderJobIn, FlatMazeJob, FlatPatchJob, U64LoHi,
};
use shpd_seedfinder_core::level_prelude::{Feeling, LimitedDrops};
use shpd_seedfinder_core::quests::QuestState;
use shpd_seedfinder_core::regular_level::init_regular_rooms;
use shpd_seedfinder_core::rng::{RandomStack, seed_for_depth};
use shpd_seedfinder_core::run::initialize_run;
use shpd_seedfinder_core::vault_rooms::{VaultRoom, VaultRoomKind as VK};
use shpd_seedfinder_gpu::stage_b_patch_builder::{pack_builder_job, random_stack_raw_state};

const REAL_DEPTHS: [u32; 20] = [
    1, 2, 3, 4, 6, 7, 8, 9, 11, 12, 13, 14, 16, 17, 18, 19, 21, 22, 23, 24,
];
const FEELINGS: [Feeling; 5] = [
    Feeling::None,
    Feeling::Large,
    Feeling::Chasm,
    Feeling::Dark,
    Feeling::Secrets,
];

fn synthetic_vault_rooms(rng: &mut RandomStack) -> Vec<VaultRoom> {
    let mut rooms = vec![VaultRoom::standard(VK::Entrance, rng)];
    let mut size = 0_i32;
    while size < 9 {
        let idx = rng.int_bound(i32::from(VK::STANDARD_TABLE.len() as u8)) as usize;
        let room = VaultRoom::standard(VK::STANDARD_TABLE[idx], rng);
        size += room.kind.size_factor();
        rooms.push(room);
    }
    rooms.push(VaultRoom::standard(VK::Tokens, rng));
    rooms.push(VaultRoom::standard(VK::SimpleEnemyTreasure, rng));
    let tiers = [
        VK::TIER_ONE_TREASURES,
        VK::TIER_TWO_TREASURES,
        VK::TIER_THREE_TREASURES,
    ];
    for i in 0..7_usize {
        let kind = tiers[i % 3][rng.int_bound(3) as usize];
        rooms.push(VaultRoom::standard(kind, rng));
    }
    rooms.push(VaultRoom::final_room());
    rooms
}

pub(crate) fn make_grid_builder_jobs(count: usize) -> Vec<FlatGridBuilderJobIn> {
    let mut jobs = Vec::with_capacity(count);
    for case in 0..count {
        let seed = i64::try_from(case * 7919 + 17).expect("case fits i64");
        let mut rng = RandomStack::with_base_seed(seed);
        let rooms = synthetic_vault_rooms(&mut rng);
        let state = random_stack_raw_state(&rng);
        jobs.push(
            FlatGridBuilderJobIn::from_vault_rooms(&rooms, state)
                .expect("synthetic vault fits FlatGridBuilderJobIn"),
        );
    }
    jobs
}

pub(crate) fn make_maze_jobs(count: usize) -> Vec<FlatMazeJob> {
    let mut jobs = Vec::with_capacity(count);
    for case in 0..count {
        let w = 3 + i32::from(((case * 5) % 26) as u8);
        let h = 3 + i32::from(((case * 11) % 62) as u8);
        let preinit = (case & 1) != 0;
        let seed = i64::try_from(case * 65537 + 99).expect("case fits i64");
        let rng_in = random_stack_raw_state(&RandomStack::with_base_seed(seed));
        let mut job = FlatMazeJob::new(rng_in, w, h);
        if preinit {
            job.status_flags = FlatMazeJob::FLAG_PREINIT;
            let wu = w as usize;
            let hu = h as usize;
            let full_col = if hu == 64 {
                u64::MAX
            } else {
                (1_u64 << hu) - 1
            };
            let edge_col = 1_u64 | (1_u64 << (hu - 1));
            let mut cols = [0_u64; 28];
            cols[0] = full_col;
            cols[wu - 1] = full_col;
            for col in cols.iter_mut().take(wu - 1).skip(1) {
                *col = edge_col;
            }
            let door_y = (1 + (case % (hu - 2).max(1))) as u32;
            let door_x = 1 + (case % (wu - 2).max(1));
            cols[0] &= !(1_u64 << door_y);
            cols[door_x] &= !1_u64;
            job.cols = cols.map(U64LoHi::from_u64);
        }
        jobs.push(job);
    }
    jobs
}

pub(crate) fn make_patch_jobs(count: usize) -> Vec<FlatPatchJob> {
    type P = FlatPatchJob;
    let fills = [0.0_f32, 0.2, 0.35, 0.5, 0.65, 0.82, 1.0];
    let clusterings = [0_u8, 1, 2, 3, 5, 8, 12];
    let mut jobs = Vec::with_capacity(count);
    for case in 0..count {
        let w = if case < 128 {
            2 + (case % 63)
        } else {
            16 + ((case * 7) % 49)
        };
        let h = if case < 128 {
            1 + ((case * 3) % 64)
        } else {
            14 + ((case * 11) % 51)
        };
        let fill = fills[case % fills.len()];
        let cl = clusterings[(case / 7) % clusterings.len()];
        let (force, do_clr) = ((case & 1) != 0, (case & 2) != 0);
        let (check_conn, clean_diag) = ((case & 4) != 0, (case & 8) != 0);
        let (sx, sy) = ((case * 5) % w, (case * 13) % h);
        let flags = (u32::from(force) * P::FLAG_FORCE_FILL)
            | (u32::from(do_clr) * P::FLAG_APPLY_CLEAR_MASK)
            | (u32::from(check_conn) * P::FLAG_CHECK_CONNECTED)
            | (u32::from(clean_diag) * P::FLAG_CLEAN_DIAGONALS);
        let seed = i64::try_from(case * 4099 + 31).expect("case fits i64");
        let rng_in = random_stack_raw_state(&RandomStack::with_base_seed(seed));
        let mut job = P::new(
            rng_in,
            [w as u8, h as u8, sx as u8, sy as u8],
            fill,
            cl,
            flags,
        );
        if do_clr {
            let rm = u64::MAX >> (64 - w);
            for (y, slot) in job.rows.iter_mut().enumerate().take(h) {
                let m = 0xA5A5_5A5A_u64.rotate_left((case + y) as u32) & rm;
                *slot = U64LoHi::from_u64(m);
            }
        }
        jobs.push(job);
    }
    jobs
}

pub(crate) fn make_builder_jobs(count: usize) -> Vec<FlatBuilderGraph> {
    let mut jobs = Vec::with_capacity(count);
    for case in 0..count {
        let depth = REAL_DEPTHS[case % REAL_DEPTHS.len()];
        let feeling = FEELINGS[(case / REAL_DEPTHS.len()) % FEELINGS.len()];
        let seed_u64 = ((case as u64) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) & 0x7FFF_FFFF_FFFF;
        let seed = i64::try_from(seed_u64).expect("47-bit seed fits i64");
        let mut run = initialize_run(seed);
        let mut limited = LimitedDrops::default();
        let mut quests = QuestState::new();
        let mut rng = RandomStack::with_base_seed(seed);
        rng.push(seed_for_depth(seed, depth, 0));
        let builder = RegularLevelBuilder::for_regular_level(&mut rng);
        let mut initial = init_regular_rooms(
            &mut run,
            &mut limited,
            &mut quests,
            depth,
            feeling,
            &mut rng,
        )
        .expect("init_regular_rooms")
        .rooms;
        let shop_dim = 7 + i32::try_from(case % 4).expect("mod 4 fits i32");
        for r in &mut initial {
            if r.is_shop() {
                r.set_shop_minimum_dimension(shop_dim);
            }
        }
        let state = random_stack_raw_state(&rng);
        jobs.push(pack_builder_job(&builder, &initial, state, depth, false));
    }
    jobs
}
