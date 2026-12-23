//! Differential parity tests for Stage-B CPU job runners (`grid_builder`, `patch`, `maze`).

#![forbid(unsafe_code)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[path = "flat_jobs_preflight_tests.rs"]
mod preflight_tests;

use bytemuck::Zeroable;

use crate::flat_abi::{
    FlatGridBuilderJobIn, FlatGridBuilderJobOut, FlatMazeJob, FlatPatchJob, U64LoHi,
};
use crate::geometry::PathFinder;
use crate::grid_builder::{self, ROOM_SIZE};
use crate::maze;
use crate::painter;
use crate::rng::RandomStack;
use crate::vault_rooms::{VaultRoom, VaultRoomKind as VK};

use super::cpu::byte_from_u32s;
use super::{run_grid_builder_job_cpu, run_maze_job_cpu, run_patch_job_cpu};

const fn unpack_i16(word: u32) -> (i32, i32) {
    (
        ((word & 0xFFFF) as u16).cast_signed() as i32,
        ((word >> 16) as u16).cast_signed() as i32,
    )
}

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

#[test]
fn grid_builder_job_matches_canonical_across_256_real_vaults() {
    let (mut ok_cnt, mut fail_cnt, mut seen_kinds) = (0_usize, 0_usize, 0_u32);
    for case in 0..256_u64 {
        let mut init_rng = RandomStack::with_base_seed(i64::try_from(case * 7919 + 17).unwrap());
        let mut ref_rooms = synthetic_vault_rooms(&mut init_rng);
        for r in &ref_rooms {
            seen_kinds |= 1_u32 << (r.kind as u8);
        }
        let rng_state = init_rng.top_raw_state();
        let job = FlatGridBuilderJobIn::from_vault_rooms(&ref_rooms, rng_state).unwrap();
        let out = job.run_cpu();
        assert_eq!(out, run_grid_builder_job_cpu(&job));

        let mut ref_rng = RandomStack::with_top_raw_state(rng_state);
        let ref_ok = grid_builder::build_grid(&mut ref_rooms, &mut ref_rng);
        assert_eq!(out.rng_out.to_u64(), ref_rng.top_raw_state(), "case {case}");
        if !ref_ok {
            fail_cnt += 1;
            assert_eq!((out.status_flags, out.failure_count), (0, 101));
            continue;
        }
        ok_cnt += 1;
        assert_eq!(out.status_flags, FlatGridBuilderJobOut::STATUS_OK);
        assert_eq!(out.placed_count as usize, ref_rooms.len());
        let step = ROOM_SIZE - 1;
        let ent = ref_rooms.iter().position(VaultRoom::is_entrance).unwrap();
        let eb = ref_rooms[ent].bounds;
        assert_eq!(unpack_i16(out.entry_xy), (eb.left / step, eb.top / step));

        let mut exp_occ = 0_u64;
        for (idx, room) in ref_rooms.iter().enumerate() {
            let b = room.bounds;
            let (l, t) = unpack_i16(out.bounds_packed[idx][0]);
            let (r, bot) = unpack_i16(out.bounds_packed[idx][1]);
            assert_eq!((l, t, r, bot), (b.left, b.top, b.right, b.bottom));
            let (gx, gy) = (l / step, t / step);
            for dx in 0..=i32::from(room.width() > ROOM_SIZE) {
                for dy in 0..=i32::from(room.height() > ROOM_SIZE) {
                    exp_occ |= 1_u64 << ((((gy + dy + 1) as u32) << 3) | ((gx + dx + 1) as u32));
                }
            }
            let mask = room
                .connected
                .iter()
                .fold(0_u32, |m, c| m | (1_u32 << (c.room as u32)));
            assert_eq!(out.conn_masks[idx] & 0x00FF_FFFF, mask);
            assert_eq!((out.conn_masks[idx] >> 24) as usize, room.connected.len());
            for slot in 0..8 {
                let want = room.connected.get(slot).map_or(0xFF, |c| c.room as u8);
                assert_eq!(byte_from_u32s(&out.conn_list_u32[idx], slot), want);
            }
        }
        assert_eq!(out.occ_bitboard.to_u64(), exp_occ, "case {case}");
    }
    assert!(
        ok_cnt >= 64 && fail_cnt >= 16,
        "ok={ok_cnt} fail={fail_cnt}"
    );
    assert_eq!(seen_kinds, (1_u32 << 23) - 1, "all 23 VaultRoomKinds hit");
}

#[test]
fn grid_builder_job_fallbacks_on_invalid_inputs() {
    assert!(FlatGridBuilderJobIn::from_vault_rooms(&[], 123).is_none());
    let mut rng = RandomStack::with_base_seed(9);
    let no_ent = [VaultRoom::standard(VK::Ring, &mut rng)];
    assert!(FlatGridBuilderJobIn::from_vault_rooms(&no_ent, 123).is_none());
    let too_many: Vec<_> = (0..25)
        .map(|i| VaultRoom::standard(if i == 0 { VK::Entrance } else { VK::Ring }, &mut rng))
        .collect();
    assert!(FlatGridBuilderJobIn::from_vault_rooms(&too_many, 123).is_none());

    let bad = FlatGridBuilderJobIn {
        rng_in: U64LoHi::from_u64(0x1234_5678),
        room_count: 1,
        room_kinds_packed: [99, 0, 0, 0, 0, 0, 0, 0],
        ..FlatGridBuilderJobIn::default()
    };
    let out = run_grid_builder_job_cpu(&bad);
    assert_eq!(out.status_flags, FlatGridBuilderJobOut::STATUS_FALLBACK);
    assert_eq!(out.rng_out, bad.rng_in);
}

#[test]
fn patch_job_matches_canonical_across_256_real_inputs() {
    type P = FlatPatchJob;
    let fills = [0.0_f32, 0.2, 0.35, 0.5, 0.65, 0.82, 1.0];
    let clusterings = [0_u8, 1, 2, 3, 5, 8, 12];
    let (mut saw_conn, mut saw_disc) = (0_usize, 0_usize);

    for case in 0..256_usize {
        let w = if case < 64 {
            3 + (case % 62)
        } else {
            16 + ((case * 7) % 49)
        };
        let h = if case < 64 {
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

        let rng_in =
            RandomStack::with_base_seed(i64::try_from(case * 4099 + 31).unwrap()).top_raw_state();
        let mut job = P::new(
            rng_in,
            [w as u8, h as u8, sx as u8, sy as u8],
            fill,
            cl,
            flags,
        );
        let mut clear = [0_u64; 64];
        if do_clr {
            for (y, slot) in clear.iter_mut().enumerate().take(h) {
                let m = 0xA5A5_5A5A_u64.rotate_left((case + y) as u32) & (u64::MAX >> (64 - w));
                (*slot, job.rows[y]) = (m, U64LoHi::from_u64(m));
            }
        }
        job.run_cpu();

        let mut ref_rows = [0_u64; 64];
        let mut ref_rng = RandomStack::with_top_raw_state(rng_in);
        let (wi, hi, ci) = (i32::from(w as u8), i32::from(h as u8), i32::from(cl));
        painter::generate_patch_bits_into(
            &mut ref_rows[..h],
            wi,
            hi,
            fill,
            ci,
            force,
            &mut ref_rng,
        );
        if case < 32 && !do_clr && !clean_diag {
            let mut brng = RandomStack::with_top_raw_state(rng_in);
            let bools = painter::generate_patch(wi, hi, fill, ci, force, &mut brng);
            for y in 0..h {
                for x in 0..w {
                    assert_eq!(((ref_rows[y] >> x) & 1) != 0, bools[y * w + x]);
                }
            }
        }
        if do_clr {
            for y in 0..h {
                ref_rows[y] &= !clear[y];
            }
        }
        let mut exp_st = P::STATUS_OK;
        if check_conn {
            let rm = u64::MAX >> (64 - w);
            let open = ref_rows.map(|r| (!r) & rm);
            if PathFinder::all_open_rows_connected(&open[..h], w, sx, sy) {
                exp_st |= P::STATUS_CONNECTED;
                saw_conn += 1;
            } else {
                saw_disc += 1;
            }
        }
        if clean_diag {
            painter::clean_diagonal_edges_bits(&mut ref_rows[..h], w);
        }
        assert_eq!(job.rng_out.to_u64(), ref_rng.top_raw_state(), "case {case}");
        assert_eq!(
            job.params_status,
            u32::from(cl) | flags | exp_st,
            "case {case}"
        );
        for (y, row) in job.rows.iter().enumerate() {
            assert_eq!(row.to_u64(), if y < h { ref_rows[y] } else { 0 });
        }
    }
    assert!(saw_conn > 0 && saw_disc > 0);

    let mut bad = P::new(77, [1, 10, 0, 0], 0.5, 2, P::FLAG_CHECK_CONNECTED);
    run_patch_job_cpu(&mut bad);
    assert_eq!(bad.params_status & P::STATUS_FALLBACK, P::STATUS_FALLBACK);
    assert_eq!(bad.rng_out, bad.rng_in);
}

#[test]
fn maze_job_matches_canonical_across_256_real_inputs() {
    for case in 0..256_usize {
        let w = 3 + i32::from(((case * 5) % 26) as u8);
        let h = 3 + i32::from(((case * 11) % 62) as u8);
        let preinit = (case & 1) != 0;
        let seed = i64::try_from(case * 65537 + 99).unwrap();
        let rng_in = RandomStack::with_base_seed(seed).top_raw_state();

        let mut job = FlatMazeJob::new(rng_in, w, h);
        let mut ref_cols = [0_u64; 28];
        maze::walled_border_cols_into(&mut ref_cols[..w as usize], w, h);
        if preinit {
            job.status_flags = FlatMazeJob::FLAG_PREINIT;
            let door_y = (1 + (case % (h as usize - 2).max(1))) as u32;
            let door_x = 1 + (case % (w as usize - 2).max(1));
            ref_cols[0] &= !(1_u64 << door_y);
            ref_cols[door_x] &= !1_u64;
            for (dst, &src) in job.cols.iter_mut().zip(&ref_cols[..w as usize]) {
                *dst = U64LoHi::from_u64(src);
            }
        }
        job.run_cpu();

        let mut ref_rng = RandomStack::with_top_raw_state(rng_in);
        maze::grow_maze(&mut ref_cols[..w as usize], w, h, &mut ref_rng);
        assert_eq!(job.rng_out.to_u64(), ref_rng.top_raw_state(), "case {case}");
        assert_eq!(
            job.status_flags & FlatMazeJob::STATUS_OK,
            FlatMazeJob::STATUS_OK
        );
        for (x, col) in job.cols.iter().enumerate() {
            assert_eq!(col.to_u64(), if x < w as usize { ref_cols[x] } else { 0 });
        }
    }
    for (w, h) in [(2, 10), (29, 10), (10, 2), (10, 65)] {
        let mut bad = FlatMazeJob {
            rng_in: U64LoHi::from_u64(55),
            width: w,
            height: h,
            ..FlatMazeJob::zeroed()
        };
        run_maze_job_cpu(&mut bad);
        assert_eq!(
            (bad.status_flags, bad.rng_out),
            (FlatMazeJob::STATUS_FALLBACK, bad.rng_in)
        );
    }
}
