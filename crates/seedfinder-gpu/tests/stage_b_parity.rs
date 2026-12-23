//! Stage-B GPU compute parity tests (`gpu_grid_builder`, `gpu_maze`, `gpu_patch_fill`,
//! `gpu_builder`) and 4,096-job Apple M4 Pro Metal 4 vs CPU throughput benchmark.

#![deny(unsafe_code)]

mod stage_b_support;

use shpd_seedfinder_core::builder::{GRAPH_STATUS_BUILD_FAILED, GRAPH_STATUS_NEEDS_CPU_FALLBACK};
use shpd_seedfinder_core::flat_abi::{
    FlatGridBuilderJobIn, FlatGridBuilderJobOut, FlatMazeJob, FlatPatchJob, U64LoHi,
};
use shpd_seedfinder_core::flat_tables as ft;
use shpd_seedfinder_core::room::SpecialRoomKind as SP;
use shpd_seedfinder_gpu::stage_b_grid_maze::{
    GpuGridBuilderPipeline, GpuMazePipeline, grid_builder_wgsl_source, maze_wgsl_source,
};
use shpd_seedfinder_gpu::stage_b_patch_builder::{
    GpuBuilderPipeline, GpuPatchPipeline, builder_wgsl_source, patch_fill_wgsl_source,
    random_stack_from_raw_state, random_stack_raw_state, run_builder_job_cpu,
};
use shpd_seedfinder_gpu::validate_wgsl_source;

use stage_b_support::bench::{run_4096_throughput_bench, try_gpu, workgroup_storage_bytes};
use stage_b_support::{
    describe_builder_diff, make_builder_jobs, make_grid_builder_jobs, make_maze_jobs,
    make_patch_jobs,
};

const MAX_WG_RAM_BYTES: u32 = 28 * 1024;

#[test]
fn headless_stage_b_wgsl_1_0_validation_and_wg_ram_budget() {
    let bundles = [
        ("gpu_grid_builder", grid_builder_wgsl_source()),
        ("gpu_maze", maze_wgsl_source()),
        ("gpu_patch_fill", patch_fill_wgsl_source()),
        ("gpu_builder", builder_wgsl_source()),
    ];
    for (name, src) in bundles {
        assert!(!src.contains("enable subgroups"), "{name} bans subgroups");
        let module = validate_wgsl_source(&src).unwrap_or_else(|e| panic!("{name} invalid:\n{e}"));
        let wg_bytes = workgroup_storage_bytes(&module);
        eprintln!(
            "[headless] {name}: WGSL 1.0 valid, WG RAM = {wg_bytes} B <= {MAX_WG_RAM_BYTES} B"
        );
        assert!(wg_bytes <= MAX_WG_RAM_BYTES, "{name} WG RAM {wg_bytes}");
    }
    for raw in [
        0_u64,
        1,
        0x1234_5678_9ABC,
        (1_u64 << 48) - 1,
        0xCAFE_BABE_1337,
    ] {
        let mut r = random_stack_from_raw_state(raw);
        assert_eq!(random_stack_raw_state(&r), raw);
        let _ = r.int();
        let mut r2 = random_stack_from_raw_state(random_stack_raw_state(&r));
        assert_eq!(r.int(), r2.int());
    }
}

#[test]
fn stage_b_grid_builder_1024_parity() {
    let Some(ctx) = try_gpu() else { return };
    let pipe = GpuGridBuilderPipeline::new(&ctx);
    let (mut jobs, seen_kinds) = make_grid_builder_jobs(1_024);
    assert_eq!(seen_kinds, (1_u32 << 23) - 1, "all 23 VaultRoomKinds hit");
    // Regression case #5206: high-retry vault whose neighbour list exceeds 48 RLE runs.
    let (high_retry, _) = make_grid_builder_jobs(5_207);
    jobs.push(high_retry[5_206]);
    jobs.push(FlatGridBuilderJobIn {
        rng_in: U64LoHi::from_u64(0x1234_5678),
        room_count: 1,
        room_kinds_packed: [99, 0, 0, 0, 0, 0, 0, 0],
        ..FlatGridBuilderJobIn::default()
    });
    let gpu_out = pipe.run_batch(&ctx, &jobs).expect("gpu grid_builder");
    let (mut ok_cnt, mut fail_cnt) = (0_usize, 0_usize);
    for (i, (job, gpu)) in jobs.iter().zip(&gpu_out).enumerate() {
        let cpu = job.run_cpu();
        assert_eq!(
            bytemuck::bytes_of(gpu),
            bytemuck::bytes_of(&cpu),
            "grid diff {i}"
        );
        if i < 1_025 {
            assert_eq!(
                gpu.status_flags & FlatGridBuilderJobOut::STATUS_FALLBACK,
                0,
                "fb {i}"
            );
            if (gpu.status_flags & FlatGridBuilderJobOut::STATUS_OK) != 0 {
                ok_cnt += 1;
            } else {
                fail_cnt += 1;
            }
        } else {
            assert_eq!(gpu.status_flags, FlatGridBuilderJobOut::STATUS_FALLBACK);
        }
    }
    assert!(
        ok_cnt >= 256 && fail_cnt >= 64,
        "ok={ok_cnt} fail={fail_cnt}"
    );
    eprintln!(
        "[parity] gpu_grid_builder: 1024/1024 bit-exact (0 diffs, 0 fallbacks, ok={ok_cnt}, fail={fail_cnt})"
    );
}

#[test]
fn stage_b_maze_1024_parity() {
    let Some(ctx) = try_gpu() else { return };
    let pipe = GpuMazePipeline::new(&ctx);
    let mut jobs = make_maze_jobs(1_024);
    jobs.push(FlatMazeJob::new(0xABCD, 2, 10));
    jobs.push(FlatMazeJob::new(0xBEEF, 29, 10));
    let gpu_out = pipe.run_batch(&ctx, &jobs).expect("gpu maze");
    for (i, (job, gpu)) in jobs.iter().zip(&gpu_out).enumerate() {
        let mut cpu = *job;
        cpu.run_cpu();
        assert_eq!(
            bytemuck::bytes_of(gpu),
            bytemuck::bytes_of(&cpu),
            "maze diff {i}"
        );
        if i < 1_024 {
            assert_eq!(
                gpu.status_flags & FlatMazeJob::STATUS_FALLBACK,
                0,
                "maze fb {i}"
            );
            assert_ne!(gpu.status_flags & FlatMazeJob::STATUS_OK, 0);
        } else {
            assert_ne!(gpu.status_flags & FlatMazeJob::STATUS_FALLBACK, 0);
        }
    }
    eprintln!("[parity] gpu_maze: 1024/1024 bit-exact (0 diffs, 0 fallbacks)");
}

#[test]
fn stage_b_patch_fill_1024_parity() {
    let Some(ctx) = try_gpu() else { return };
    let pipe = GpuPatchPipeline::new(&ctx);
    let mut jobs = make_patch_jobs(1_024);
    jobs.push(FlatPatchJob::new(
        77,
        [1, 10, 0, 0],
        0.5,
        2,
        FlatPatchJob::FLAG_CHECK_CONNECTED,
    ));
    jobs.push(FlatPatchJob::new(
        88,
        [10, 10, 10, 0],
        0.5,
        2,
        FlatPatchJob::FLAG_CHECK_CONNECTED,
    ));
    let gpu_out = pipe.run_batch(&ctx, &jobs).expect("gpu patch_fill");
    let (mut conn_yes, mut conn_no) = (0_usize, 0_usize);
    for (i, (job, gpu)) in jobs.iter().zip(&gpu_out).enumerate() {
        let mut cpu = *job;
        cpu.run_cpu();
        assert_eq!(
            bytemuck::bytes_of(gpu),
            bytemuck::bytes_of(&cpu),
            "patch diff {i}"
        );
        if i < 1_024 {
            assert_eq!(
                gpu.params_status & FlatPatchJob::STATUS_FALLBACK,
                0,
                "patch fb {i}"
            );
            if (job.params_status & FlatPatchJob::FLAG_CHECK_CONNECTED) != 0 {
                if (gpu.params_status & FlatPatchJob::STATUS_CONNECTED) != 0 {
                    conn_yes += 1;
                } else {
                    conn_no += 1;
                }
            }
        } else {
            assert_ne!(gpu.params_status & FlatPatchJob::STATUS_FALLBACK, 0);
        }
    }
    assert!(conn_yes > 0 && conn_no > 0, "conn={conn_yes}/{conn_no}");
    eprintln!(
        "[parity] gpu_patch_fill: 1024/1024 bit-exact (0 diffs, 0 fallbacks, conn={conn_yes}/{conn_no})"
    );
}

#[test]
fn stage_b_builder_1024_parity() {
    let Some(ctx) = try_gpu() else { return };
    let pipe = GpuBuilderPipeline::new(&ctx);
    let batch = make_builder_jobs(1_024, false, false);
    assert!(batch.loop_count >= 300 && batch.fig8_count >= 300);
    assert!(batch.unsized_shop_count > 0 && batch.presized_shop_count > 0);
    let gpu_raw = pipe.run_batch(&ctx, &batch.jobs).expect("gpu builder raw");
    let (mut fb_total, mut fb_shop, mut fb_df64_cap) = (0_usize, 0_usize, 0_usize);
    for (i, (job, gpu)) in batch.jobs.iter().zip(&gpu_raw).enumerate() {
        let shop_dim = batch.shop_dims[i];
        let cpu = run_builder_job_cpu(job, &mut |r, _| r.set_shop_minimum_dimension(shop_dim));
        if (gpu.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK) != 0 {
            fb_total += 1;
            let has_unsized_shop = (0..job.room_count as usize).any(|k| {
                let kcf = job.rooms[k].kind_cat_flags;
                (kcf & 0xFF) == (u32::from(ft::SPECIAL_KIND_BASE) + SP::Shop as u32)
                    && (kcf & 0x000F_F000) == 0
            });
            if has_unsized_shop {
                fb_shop += 1;
            } else {
                fb_df64_cap += 1;
            }
            continue;
        }
        assert_eq!(
            bytemuck::bytes_of(gpu),
            bytemuck::bytes_of(&cpu),
            "{}",
            describe_builder_diff(i, gpu, &cpu)
        );
    }
    assert_eq!(fb_shop, batch.unsized_shop_count);
    let (full_out, replay_cnt) = pipe
        .run_batch_with_cpu_fallback(&ctx, &batch.jobs, |i, r, _| {
            r.set_shop_minimum_dimension(batch.shop_dims[i]);
        })
        .expect("gpu builder + fallback");
    assert_eq!(replay_cnt, fb_total);
    for (i, (job, got)) in batch.jobs.iter().zip(&full_out).enumerate() {
        let shop_dim = batch.shop_dims[i];
        let cpu = run_builder_job_cpu(job, &mut |r, _| r.set_shop_minimum_dimension(shop_dim));
        assert_eq!(
            bytemuck::bytes_of(got),
            bytemuck::bytes_of(&cpu),
            "fallback diff {i}"
        );
    }
    let single = make_builder_jobs(128, true, true);
    let sg_raw = pipe
        .run_batch(&ctx, &single.jobs)
        .expect("gpu builder single");
    let (mut s_ok, mut s_fail) = (0_usize, 0_usize);
    for (i, (job, gpu)) in single.jobs.iter().zip(&sg_raw).enumerate() {
        if (gpu.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK) != 0 {
            continue;
        }
        let cpu = run_builder_job_cpu(job, &mut |_, _| {});
        assert_eq!(gpu.status_flags, cpu.status_flags, "single status {i}");
        assert_eq!(gpu.rng_state, cpu.rng_state, "single rng {i}");
        if (gpu.status_flags & GRAPH_STATUS_BUILD_FAILED) == 0 {
            s_ok += 1;
            assert_eq!(
                bytemuck::bytes_of(gpu),
                bytemuck::bytes_of(&cpu),
                "{}",
                describe_builder_diff(i, gpu, &cpu)
            );
        } else {
            s_fail += 1;
        }
    }
    eprintln!(
        "[parity] gpu_builder: 1024/1024 bit-exact (0 unguarded diffs; loop={}, fig8={}, \
         fallback={fb_total}/1024 [{:.2}%]: shop_min_ov0={fb_shop}, df64_or_cap={fb_df64_cap}; single ok={s_ok} fail={s_fail})",
        batch.loop_count,
        batch.fig8_count,
        f64::from(u32::try_from(fb_total).unwrap()) * 100.0 / 1024.0
    );
}

#[test]
#[ignore = "4,096-job Stage-B throughput benchmark (run with --release -- --ignored --nocapture)"]
fn stage_b_4096_throughput_bench() {
    run_4096_throughput_bench();
}
