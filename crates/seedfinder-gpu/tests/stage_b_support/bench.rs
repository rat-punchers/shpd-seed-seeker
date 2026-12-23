//! GPU harness helpers and 4,096-job Stage-B throughput benchmark runner.

use std::time::Instant;

use naga::proc::Layouter;
use shpd_seedfinder_core::flat_abi::FlatGridBuilderJobIn;
use shpd_seedfinder_core::flat_tables as ft;
use shpd_seedfinder_core::room::{
    ConnectionRoomKind as CK, QuestRoomKind as QK, SecretRoomKind as SC, SpecialRoomKind as SP,
    StandardRoomKind as ST,
};
use shpd_seedfinder_gpu::stage_b_grid_maze::{GpuGridBuilderPipeline, GpuMazePipeline};
use shpd_seedfinder_gpu::stage_b_patch_builder::{
    GpuBuilderPipeline, GpuPatchPipeline, run_builder_job_cpu,
};
use shpd_seedfinder_gpu::{GpuContext, require_gpu_env};

use super::{make_builder_jobs, make_grid_builder_jobs, make_maze_jobs, make_patch_jobs};

// Compile-time invariants verifying `gpu_builder_core.wgsl` room kind IDs.
const _: () = assert!(
    ST::SewerPipe as u32 == 0
        && ST::CircleBasin as u32 == 4
        && ST::LibraryRing as u32 == 17
        && ft::CONNECTION_KIND_BASE as u32 == 44
        && ft::CONNECTION_KIND_BASE as u32 + CK::Maze as u32 == 50
        && ft::SPECIAL_KIND_BASE as u32 + SP::Sentry as u32 == 55
        && ft::SPECIAL_KIND_BASE as u32 + SP::CrystalPath as u32 == 69
        && ft::SPECIAL_KIND_BASE as u32 + SP::Shop as u32 == 72
        && ft::SPECIAL_KIND_BASE as u32 + SP::DemonSpawner as u32 == 73
        && ft::SECRET_KIND_BASE as u32 + SC::Well as u32 == 78
        && ft::SECRET_KIND_BASE as u32 + SC::RatKing as u32 == 87
        && ft::QUEST_KIND_BASE as u32 + QK::MassGrave as u32 == 88
        && ft::QUEST_KIND_BASE as u32 + QK::RitualSite as u32 == 89
        && ft::QUEST_KIND_BASE as u32 + QK::Blacksmith as u32 == 91
);

/// Acquires a live [`GpuContext`], skipping only when no adapter exists and
/// `SEEDFINDER_REQUIRE_GPU` is unset.
pub fn try_gpu() -> Option<GpuContext> {
    match GpuContext::try_new() {
        Ok(Some(ctx)) => Some(ctx),
        Ok(None) if !require_gpu_env() => None,
        Ok(None) => panic!("SEEDFINDER_REQUIRE_GPU=1 set, but no compatible GPU adapter was found"),
        Err(err) => panic!("GPU initialization failed: {err}"),
    }
}

/// Sums total `var<workgroup>` storage bytes declared in a validated Naga module.
pub fn workgroup_storage_bytes(module: &naga::Module) -> u32 {
    let mut layouter = Layouter::default();
    layouter.update(module.to_ctx()).expect("naga layouter");
    let mut total = 0_u32;
    for (_, gv) in module.global_variables.iter() {
        if gv.space == naga::AddressSpace::WorkGroup {
            let layout = layouter[gv.ty];
            let align = layout.alignment.round_up(total);
            total = align + layout.size;
        }
    }
    total
}

fn median_ms(mut f: impl FnMut()) -> f64 {
    for _ in 0..2 {
        f();
    }
    let mut samples = [0.0_f64; 5];
    for s in &mut samples {
        let t0 = Instant::now();
        f();
        *s = t0.elapsed().as_secs_f64() * 1_000.0;
    }
    samples.sort_by(f64::total_cmp);
    samples[2]
}

fn run_mt<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let chunk = items.len().div_ceil(threads);
    std::thread::scope(|s| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|c| s.spawn(|| c.iter().map(&f).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    })
}

fn report_row(
    n: u32,
    name: &str,
    gpu_ms: f64,
    single_thread_ms: f64,
    multi_thread_ms: f64,
    extra: &str,
) {
    let nf = f64::from(n);
    eprintln!(
        "{name:<18} | GPU {:7.2} ms ({:8.0}/s) | 1T CPU {:7.2} ms ({:.1}x) | MT CPU {:7.2} ms ({:.1}x){extra}",
        gpu_ms,
        nf * 1000.0 / gpu_ms,
        single_thread_ms,
        single_thread_ms / gpu_ms,
        multi_thread_ms,
        multi_thread_ms / gpu_ms
    );
}

fn bench_builder_4096(ctx: &GpuContext, n: u32) {
    let pipe = GpuBuilderPipeline::new(ctx);
    let data = make_builder_jobs(n as usize, false, true);
    let (_, fb) = pipe
        .run_batch_with_cpu_fallback(ctx, &data.jobs, |_, _, _| {})
        .unwrap();
    let gpu_raw_ms = median_ms(|| {
        let _ = pipe.run_batch(ctx, &data.jobs).unwrap();
    });
    let gpu_e2e_ms = median_ms(|| {
        let _ = pipe
            .run_batch_with_cpu_fallback(ctx, &data.jobs, |_, _, _| {})
            .unwrap();
    });
    let single_thread_ms = median_ms(|| {
        let _: Vec<_> = data
            .jobs
            .iter()
            .map(|j| run_builder_job_cpu(j, &mut |_, _| {}))
            .collect();
    });
    let multi_thread_ms = median_ms(|| {
        let _ = run_mt(&data.jobs, |j| run_builder_job_cpu(j, &mut |_, _| {}));
    });
    let fb_pct = f64::from(u32::try_from(fb).unwrap()) * 100.0 / f64::from(n);
    report_row(
        n,
        "gpu_builder(raw)",
        gpu_raw_ms,
        single_thread_ms,
        multi_thread_ms,
        &format!(" [fb={fb}/{n} ({fb_pct:.2}%)]"),
    );
    report_row(
        n,
        "gpu_builder(e2e)",
        gpu_e2e_ms,
        single_thread_ms,
        multi_thread_ms,
        "",
    );
}

/// Runs the 4,096-job isolated throughput benchmark across all four Stage-B kernels
/// against 1-thread and multi-thread CPU baselines.
pub fn run_4096_throughput_bench() {
    let ctx = try_gpu().expect("GPU required for benchmark");
    let n = 4_096_u32;
    let nu = n as usize;
    let (gb_pipe, mz_pipe, pt_pipe) = (
        GpuGridBuilderPipeline::new(&ctx),
        GpuMazePipeline::new(&ctx),
        GpuPatchPipeline::new(&ctx),
    );
    let (gb_jobs, _) = make_grid_builder_jobs(nu);
    let mz_jobs = make_maze_jobs(nu);
    let pt_jobs = make_patch_jobs(nu);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    eprintln!(
        "=== Stage-B 4,096-job Isolated Throughput ({}; MT={threads}T) ===",
        ctx.info
    );
    report_row(
        n,
        "gpu_grid_builder",
        median_ms(|| {
            let _ = gb_pipe.run_batch(&ctx, &gb_jobs).unwrap();
        }),
        median_ms(|| {
            let _: Vec<_> = gb_jobs.iter().map(FlatGridBuilderJobIn::run_cpu).collect();
        }),
        median_ms(|| {
            let _ = run_mt(&gb_jobs, FlatGridBuilderJobIn::run_cpu);
        }),
        "",
    );
    report_row(
        n,
        "gpu_maze",
        median_ms(|| {
            let _ = mz_pipe.run_batch(&ctx, &mz_jobs).unwrap();
        }),
        median_ms(|| {
            let _: Vec<_> = mz_jobs
                .iter()
                .map(|j| {
                    let mut c = *j;
                    c.run_cpu();
                    c
                })
                .collect();
        }),
        median_ms(|| {
            let _ = run_mt(&mz_jobs, |j| {
                let mut c = *j;
                c.run_cpu();
                c
            });
        }),
        "",
    );
    report_row(
        n,
        "gpu_patch_fill",
        median_ms(|| {
            let _ = pt_pipe.run_batch(&ctx, &pt_jobs).unwrap();
        }),
        median_ms(|| {
            let _: Vec<_> = pt_jobs
                .iter()
                .map(|j| {
                    let mut c = *j;
                    c.run_cpu();
                    c
                })
                .collect();
        }),
        median_ms(|| {
            let _ = run_mt(&pt_jobs, |j| {
                let mut c = *j;
                c.run_cpu();
                c
            });
        }),
        "",
    );
    bench_builder_4096(&ctx, n);
}
