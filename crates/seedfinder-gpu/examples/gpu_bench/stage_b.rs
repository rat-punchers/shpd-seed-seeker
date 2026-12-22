//! Stage-B (`gpu_grid_builder`, `gpu_maze`, `gpu_patch_fill`, `gpu_builder` raw + e2e)
//! GPU vs 1T/MT CPU benchmark and live byte-for-byte parity verification.

use bytemuck::{Pod, bytes_of};
use shpd_seedfinder_core::builder::GRAPH_STATUS_NEEDS_CPU_FALLBACK;
use shpd_seedfinder_core::flat_abi::{
    FlatGridBuilderJobIn, FlatGridBuilderJobOut, FlatMazeJob, FlatPatchJob,
};
use shpd_seedfinder_gpu::stage_b_patch_builder::run_builder_job_cpu;
use shpd_seedfinder_gpu::{
    GpuBuilderPipeline, GpuContext, GpuGridBuilderPipeline, GpuMazePipeline, GpuPatchPipeline,
};

use crate::stage_b_jobs::{
    make_builder_jobs, make_grid_builder_jobs, make_maze_jobs, make_patch_jobs,
};
use crate::{median_ms, run_mt, speedup};

struct StageBRow {
    name: &'static str,
    jobs: u32,
    gpu_ms: f64,
    single_ms: f64,
    parallel_ms: f64,
    fallbacks: usize,
    diffs: usize,
}

fn count_pod_diffs<T: Pod>(a: &[T], b: &[T]) -> usize {
    let common = a.len().min(b.len());
    let elem = a[..common]
        .iter()
        .zip(&b[..common])
        .filter(|(x, y)| bytes_of(*x) != bytes_of(*y))
        .count();
    elem + a.len().abs_diff(b.len())
}

fn print_stage_b_row(r: &StageBRow) {
    let jobs_s = f64::from(r.jobs) * 1_000.0 / r.gpu_ms;
    let fb_pct = (r.fallbacks as f64) * 100.0 / f64::from(r.jobs);
    let fb_str = format!("{}/{} ({fb_pct:.2}%)", r.fallbacks, r.jobs);
    println!(
        "{:<18} | {:7.2} | {:10.0} | {:9.2} | {:6.1}x | {:9.2} | {:6.1}x | {:<18} | {} diffs",
        r.name,
        r.gpu_ms,
        jobs_s,
        r.single_ms,
        speedup(r.single_ms, r.gpu_ms),
        r.parallel_ms,
        speedup(r.parallel_ms, r.gpu_ms),
        fb_str,
        r.diffs,
    );
}

fn bench_grid_builder(ctx: &GpuContext, jobs: u32, threads: usize) -> usize {
    let pipe = GpuGridBuilderPipeline::new(ctx);
    let inputs = make_grid_builder_jobs(jobs as usize);
    let single_ref: Vec<_> = inputs.iter().map(FlatGridBuilderJobIn::run_cpu).collect();
    let parallel_ref = run_mt(&inputs, threads, FlatGridBuilderJobIn::run_cpu);
    let gpu = pipe.run_batch(ctx, &inputs).expect("gpu_grid_builder");

    let fallbacks = gpu
        .iter()
        .filter(|g| (g.status_flags & FlatGridBuilderJobOut::STATUS_FALLBACK) != 0)
        .count();
    let diffs = count_pod_diffs(&gpu, &single_ref) + count_pod_diffs(&parallel_ref, &single_ref);

    let gpu_ms = median_ms(|| {
        pipe.run_batch(ctx, &inputs)
            .expect("gpu_grid_builder")
            .len()
    });
    let single_ms = median_ms(|| {
        inputs
            .iter()
            .map(FlatGridBuilderJobIn::run_cpu)
            .collect::<Vec<_>>()
            .len()
    });
    let parallel_ms = median_ms(|| run_mt(&inputs, threads, FlatGridBuilderJobIn::run_cpu).len());

    print_stage_b_row(&StageBRow {
        name: "gpu_grid_builder",
        jobs,
        gpu_ms,
        single_ms,
        parallel_ms,
        fallbacks,
        diffs,
    });
    diffs
}

fn bench_maze(ctx: &GpuContext, jobs: u32, threads: usize) -> usize {
    let pipe = GpuMazePipeline::new(ctx);
    let inputs = make_maze_jobs(jobs as usize);
    let run_one = |job: &FlatMazeJob| {
        let mut out = *job;
        out.run_cpu();
        out
    };
    let single_ref: Vec<_> = inputs.iter().map(run_one).collect();
    let parallel_ref = run_mt(&inputs, threads, run_one);
    let gpu = pipe.run_batch(ctx, &inputs).expect("gpu_maze");

    let fallbacks = gpu
        .iter()
        .filter(|g| (g.status_flags & FlatMazeJob::STATUS_FALLBACK) != 0)
        .count();
    let diffs = count_pod_diffs(&gpu, &single_ref) + count_pod_diffs(&parallel_ref, &single_ref);

    let gpu_ms = median_ms(|| pipe.run_batch(ctx, &inputs).expect("gpu_maze").len());
    let single_ms = median_ms(|| inputs.iter().map(run_one).collect::<Vec<_>>().len());
    let parallel_ms = median_ms(|| run_mt(&inputs, threads, run_one).len());

    print_stage_b_row(&StageBRow {
        name: "gpu_maze",
        jobs,
        gpu_ms,
        single_ms,
        parallel_ms,
        fallbacks,
        diffs,
    });
    diffs
}

fn bench_patch_fill(ctx: &GpuContext, jobs: u32, threads: usize) -> usize {
    let pipe = GpuPatchPipeline::new(ctx);
    let inputs = make_patch_jobs(jobs as usize);
    let run_one = |job: &FlatPatchJob| {
        let mut out = *job;
        out.run_cpu();
        out
    };
    let single_ref: Vec<_> = inputs.iter().map(run_one).collect();
    let parallel_ref = run_mt(&inputs, threads, run_one);
    let gpu = pipe.run_batch(ctx, &inputs).expect("gpu_patch_fill");

    let fallbacks = gpu
        .iter()
        .filter(|g| (g.params_status & FlatPatchJob::STATUS_FALLBACK) != 0)
        .count();
    let diffs = count_pod_diffs(&gpu, &single_ref) + count_pod_diffs(&parallel_ref, &single_ref);

    let gpu_ms = median_ms(|| pipe.run_batch(ctx, &inputs).expect("gpu_patch_fill").len());
    let single_ms = median_ms(|| inputs.iter().map(run_one).collect::<Vec<_>>().len());
    let parallel_ms = median_ms(|| run_mt(&inputs, threads, run_one).len());

    print_stage_b_row(&StageBRow {
        name: "gpu_patch_fill",
        jobs,
        gpu_ms,
        single_ms,
        parallel_ms,
        fallbacks,
        diffs,
    });
    diffs
}

fn bench_builder(ctx: &GpuContext, jobs: u32, threads: usize) -> usize {
    let pipe = GpuBuilderPipeline::new(ctx);
    let inputs = make_builder_jobs(jobs as usize);
    let single_ref: Vec<_> = inputs
        .iter()
        .map(|j| run_builder_job_cpu(j, &mut |_, _| {}))
        .collect();
    let parallel_ref = run_mt(&inputs, threads, |j| run_builder_job_cpu(j, &mut |_, _| {}));
    let mt_diffs = count_pod_diffs(&parallel_ref, &single_ref);

    let gpu_raw = pipe.run_batch(ctx, &inputs).expect("gpu_builder raw");
    let mut raw_fallbacks = 0_usize;
    let mut raw_diffs = mt_diffs;
    for (g, c) in gpu_raw.iter().zip(&single_ref) {
        if (g.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK) != 0 {
            raw_fallbacks += 1;
        } else if bytes_of(g) != bytes_of(c) {
            raw_diffs += 1;
        }
    }

    let (gpu_e2e, e2e_fallbacks) = pipe
        .run_batch_with_cpu_fallback(ctx, &inputs, |_, _, _| {})
        .expect("gpu_builder e2e");
    let e2e_diffs = count_pod_diffs(&gpu_e2e, &single_ref) + mt_diffs;

    let gpu_raw_ms = median_ms(|| pipe.run_batch(ctx, &inputs).expect("gpu_builder raw").len());
    let gpu_e2e_ms = median_ms(|| {
        pipe.run_batch_with_cpu_fallback(ctx, &inputs, |_, _, _| {})
            .expect("gpu_builder e2e")
            .0
            .len()
    });
    let single_ms = median_ms(|| {
        inputs
            .iter()
            .map(|j| run_builder_job_cpu(j, &mut |_, _| {}))
            .collect::<Vec<_>>()
            .len()
    });
    let parallel_ms =
        median_ms(|| run_mt(&inputs, threads, |j| run_builder_job_cpu(j, &mut |_, _| {})).len());

    print_stage_b_row(&StageBRow {
        name: "gpu_builder (raw)",
        jobs,
        gpu_ms: gpu_raw_ms,
        single_ms,
        parallel_ms,
        fallbacks: raw_fallbacks,
        diffs: raw_diffs,
    });
    print_stage_b_row(&StageBRow {
        name: "gpu_builder (e2e)",
        jobs,
        gpu_ms: gpu_e2e_ms,
        single_ms,
        parallel_ms,
        fallbacks: e2e_fallbacks,
        diffs: e2e_diffs,
    });
    raw_diffs + e2e_diffs
}

pub(crate) fn run_stage_b(ctx: &GpuContext, jobs: u32, threads: usize) -> usize {
    println!("=== Stage B: Procedural Kernels ({jobs} jobs, MT={threads}T) ===");
    println!(
        "{:<18} | {:>7} | {:>10} | {:>9} | {:>7} | {:>9} | {:>7} | {:<18} | Parity",
        "Kernel", "GPU ms", "jobs/s", "1T CPU ms", "vs 1T", "MT CPU ms", "vs MT", "Fallbacks"
    );
    println!("{}", "-".repeat(120));

    let mut total_diffs = 0_usize;
    total_diffs += bench_grid_builder(ctx, jobs, threads);
    total_diffs += bench_maze(ctx, jobs, threads);
    total_diffs += bench_patch_fill(ctx, jobs, threads);
    total_diffs += bench_builder(ctx, jobs, threads);
    total_diffs
}
