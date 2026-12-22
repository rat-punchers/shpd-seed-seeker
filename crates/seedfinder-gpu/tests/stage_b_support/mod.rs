//! Shared deterministic job generators and diff helpers for Stage-B GPU parity & benchmarks.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

pub mod bench;

use shpd_seedfinder_core::builder::{BuilderKind, RegularLevelBuilder};
use shpd_seedfinder_core::flat_abi::{
    FlatBuilderGraph, FlatGridBuilderJobIn, FlatMazeJob, FlatPatchJob, U64LoHi,
};
use shpd_seedfinder_core::level_prelude::{Feeling, LimitedDrops};
use shpd_seedfinder_core::quests::QuestState;
use shpd_seedfinder_core::regular_level::init_regular_rooms;
use shpd_seedfinder_core::rng::{RandomStack, seed_for_depth};
use shpd_seedfinder_core::room::Room;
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

pub fn make_grid_builder_jobs(count: usize) -> (Vec<FlatGridBuilderJobIn>, u32) {
    let mut jobs = Vec::with_capacity(count);
    let mut seen_kinds = 0_u32;
    for case in 0..count {
        let mut rng = RandomStack::with_base_seed(i64::try_from(case * 7919 + 17).unwrap());
        let rooms = synthetic_vault_rooms(&mut rng);
        for r in &rooms {
            seen_kinds |= 1_u32 << (r.kind as u8);
        }
        let state = random_stack_raw_state(&rng);
        jobs.push(FlatGridBuilderJobIn::from_vault_rooms(&rooms, state).unwrap());
    }
    (jobs, seen_kinds)
}

pub fn make_maze_jobs(count: usize) -> Vec<FlatMazeJob> {
    let mut jobs = Vec::with_capacity(count);
    for case in 0..count {
        let w = 3 + i32::from(((case * 5) % 26) as u8);
        let h = 3 + i32::from(((case * 11) % 62) as u8);
        let preinit = (case & 1) != 0;
        let seed = i64::try_from(case * 65537 + 99).unwrap();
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
            for c in cols.iter_mut().take(wu - 1).skip(1) {
                *c = edge_col;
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

pub fn make_patch_jobs(count: usize) -> Vec<FlatPatchJob> {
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
        let seed = i64::try_from(case * 4099 + 31).unwrap();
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

pub struct BuilderBatchData {
    pub jobs: Vec<FlatBuilderGraph>,
    pub shop_dims: Vec<i32>,
    pub loop_count: usize,
    pub fig8_count: usize,
    pub unsized_shop_count: usize,
    pub presized_shop_count: usize,
}

pub fn make_builder_jobs(
    count: usize,
    single_attempt: bool,
    presize_all_shops: bool,
) -> BuilderBatchData {
    let mut jobs = Vec::with_capacity(count);
    let mut shop_dims = Vec::with_capacity(count);
    let (mut loop_count, mut fig8_count) = (0_usize, 0_usize);
    let (mut unsized_shop_count, mut presized_shop_count) = (0_usize, 0_usize);
    for case in 0..count {
        let depth = REAL_DEPTHS[case % REAL_DEPTHS.len()];
        let feeling = FEELINGS[(case / REAL_DEPTHS.len()) % FEELINGS.len()];
        let seed_u64 = ((case as u64) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) & 0x7FFF_FFFF_FFFF;
        let seed = i64::try_from(seed_u64).unwrap();
        let mut run = initialize_run(seed);
        let mut limited = LimitedDrops::default();
        let mut quests = QuestState::new();
        let mut rng = RandomStack::with_base_seed(seed);
        rng.push(seed_for_depth(seed, depth, 0));
        let builder = RegularLevelBuilder::for_regular_level(&mut rng);
        match builder.kind() {
            BuilderKind::Loop => loop_count += 1,
            BuilderKind::FigureEight => fig8_count += 1,
        }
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
        let shop_dim = 7 + i32::try_from(case % 4).unwrap();
        let has_shop = initial.iter().any(Room::is_shop);
        if has_shop {
            if presize_all_shops || ((case / REAL_DEPTHS.len()) & 1) == 0 {
                for r in &mut initial {
                    if r.is_shop() {
                        r.set_shop_minimum_dimension(shop_dim);
                    }
                }
                presized_shop_count += 1;
            } else {
                unsized_shop_count += 1;
            }
        }
        let state = random_stack_raw_state(&rng);
        jobs.push(pack_builder_job(
            &builder,
            &initial,
            state,
            depth,
            single_attempt,
        ));
        shop_dims.push(shop_dim);
    }
    BuilderBatchData {
        jobs,
        shop_dims,
        loop_count,
        fig8_count,
        unsized_shop_count,
        presized_shop_count,
    }
}

pub fn describe_builder_diff(idx: usize, gpu: &FlatBuilderGraph, cpu: &FlatBuilderGraph) -> String {
    if gpu.rng_state != cpu.rng_state {
        return format!(
            "job[{idx}] rng_state gpu={:#x} cpu={:#x} att={}/{} st={:#x}/{:#x}",
            gpu.rng_state.to_u64(),
            cpu.rng_state.to_u64(),
            gpu.edge_header[3],
            cpu.edge_header[3],
            gpu.status_flags,
            cpu.status_flags,
        );
    }
    if gpu.room_count != cpu.room_count || gpu.edge_header != cpu.edge_header {
        return format!(
            "job[{idx}] header rc={}/{} eh={:?}/{:?}",
            gpu.room_count, cpu.room_count, gpu.edge_header, cpu.edge_header
        );
    }
    for r in 0..48 {
        if gpu.rooms[r] != cpu.rooms[r] {
            return format!(
                "job[{idx}] room[{r}] gpu={:?} cpu={:?}",
                gpu.rooms[r], cpu.rooms[r]
            );
        }
        if gpu.nb_mask[r] != cpu.nb_mask[r] || gpu.nb_list_u32[r] != cpu.nb_list_u32[r] {
            return format!(
                "job[{idx}] nb[{r}] mask={:?}/{:?} list={:?}/{:?}",
                gpu.nb_mask[r], cpu.nb_mask[r], gpu.nb_list_u32[r], cpu.nb_list_u32[r]
            );
        }
        if gpu.conn_mask[r] != cpu.conn_mask[r] || gpu.conn_list_u32[r] != cpu.conn_list_u32[r] {
            return format!(
                "job[{idx}] conn[{r}] mask={:?}/{:?} list={:?}/{:?}",
                gpu.conn_mask[r], cpu.conn_mask[r], gpu.conn_list_u32[r], cpu.conn_list_u32[r]
            );
        }
    }
    format!(
        "job[{idx}] other header diff status={:#x}/{:#x}",
        gpu.status_flags, cpu.status_flags
    )
}
