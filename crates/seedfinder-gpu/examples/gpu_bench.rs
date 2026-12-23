//! GPU vs 1T/MT CPU compute benchmark and live parity harness for `shpd-seedfinder-gpu`.
//!
//! Benchmarks Stage A (`RunInit` + `SeedPreflight` + Vault-24 superset + `FlatRunState` pack)
//! and Stage B (`gpu_grid_builder`, `gpu_maze`, `gpu_patch_fill`, `gpu_builder` raw & e2e)
//! with warmup + median of 5 runs and byte-for-byte parity verification against CPU oracles.

#![allow(clippy::cast_precision_loss)]

#[path = "gpu_bench/stage_a.rs"]
mod stage_a;
#[path = "gpu_bench/stage_b.rs"]
mod stage_b;
#[path = "gpu_bench/stage_b_jobs.rs"]
mod stage_b_jobs;

use std::hint::black_box;
use std::time::Instant;

use shpd_seedfinder_gpu::{GpuContext, LUT_TABLES_BYTE_LEN, require_gpu_env};

pub(crate) const DEFAULT_STAGE_A_SEEDS: u32 = 65_536;
pub(crate) const DEFAULT_STAGE_B_JOBS: u32 = 4_096;
pub(crate) const WARMUP_RUNS: usize = 2;
pub(crate) const MEASURED_RUNS: usize = 5;

#[derive(Clone, Copy, Debug)]
struct BenchConfig {
    seeds: u32,
    jobs: u32,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            seeds: DEFAULT_STAGE_A_SEEDS,
            jobs: DEFAULT_STAGE_B_JOBS,
        }
    }
}

fn print_usage() {
    println!(
        "Usage: gpu_bench [--seeds N] [--jobs N] [--help]\n\
         \n\
         Options:\n\
         \x20 --seeds N   Stage A seed batch size (default: {DEFAULT_STAGE_A_SEEDS})\n\
         \x20 --jobs N    Stage B job batch size  (default: {DEFAULT_STAGE_B_JOBS})\n\
         \x20 -h, --help  Show this help message\n\
         \n\
         Environment:\n\
         \x20 SEEDFINDER_GPU_BACKEND=metal|vulkan|dx12  Force a specific wgpu backend\n\
         \x20 SEEDFINDER_REQUIRE_GPU=1                  Exit non-zero if no adapter is found"
    );
}

fn parse_u32_flag(flag: &str, raw: &str) -> Result<u32, String> {
    let val: u32 = raw
        .parse()
        .map_err(|_| format!("invalid value for {flag}: {raw:?} (expected positive u32)"))?;
    if val == 0 {
        return Err(format!("{flag} must be >= 1"));
    }
    Ok(val)
}

fn parse_args() -> Result<Option<BenchConfig>, String> {
    let mut cfg = BenchConfig::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_usage();
                return Ok(None);
            }
            "--seeds" => {
                let raw = args
                    .next()
                    .ok_or_else(|| "missing value after --seeds".to_string())?;
                cfg.seeds = parse_u32_flag("--seeds", &raw)?;
            }
            "--jobs" => {
                let raw = args
                    .next()
                    .ok_or_else(|| "missing value after --jobs".to_string())?;
                cfg.jobs = parse_u32_flag("--jobs", &raw)?;
            }
            _ => {
                if let Some(raw) = arg.strip_prefix("--seeds=") {
                    cfg.seeds = parse_u32_flag("--seeds", raw)?;
                } else if let Some(raw) = arg.strip_prefix("--jobs=") {
                    cfg.jobs = parse_u32_flag("--jobs", raw)?;
                } else {
                    return Err(format!("unrecognized argument: {arg:?} (use --help)"));
                }
            }
        }
    }
    Ok(Some(cfg))
}

pub(crate) fn cpu_threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

pub(crate) fn median_ms<T>(mut f: impl FnMut() -> T) -> f64 {
    for _ in 0..WARMUP_RUNS {
        let _ = black_box(f());
    }
    let mut samples = [0.0_f64; MEASURED_RUNS];
    for slot in &mut samples {
        let t0 = Instant::now();
        let _ = black_box(f());
        *slot = t0.elapsed().as_secs_f64() * 1_000.0;
    }
    samples.sort_by(f64::total_cmp);
    samples[MEASURED_RUNS / 2]
}

pub(crate) fn run_mt<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    if items.is_empty() {
        return Vec::new();
    }
    let workers = threads.max(1);
    let chunk = items.len().div_ceil(workers).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|slice| s.spawn(|| slice.iter().map(&f).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker thread panicked"))
            .collect()
    })
}

pub(crate) fn speedup(cpu_ms: f64, gpu_ms: f64) -> f64 {
    if gpu_ms > 0.0 { cpu_ms / gpu_ms } else { 0.0 }
}

fn print_device_info(ctx: &GpuContext, cfg: BenchConfig, threads: usize) {
    let info = &ctx.info;
    println!(
        "=== shpd-seedfinder-gpu benchmark (warmup={WARMUP_RUNS}, median of {MEASURED_RUNS}) ==="
    );
    println!("Adapter     : {}", info.adapter_name);
    println!("Backend     : {} ({})", info.backend, info.device_type);
    println!(
        "Max WG RAM  : {} B ({:.1} KiB) | max_buf={} MiB | max_bind={} MiB | max_wg_inv={}",
        info.max_compute_workgroup_storage_size,
        f64::from(info.max_compute_workgroup_storage_size) / 1024.0,
        info.max_buffer_size / (1024 * 1024),
        info.max_storage_buffer_binding_size / (1024 * 1024),
        info.max_compute_invocations_per_workgroup,
    );
    let driver = format!("{} {}", info.driver, info.driver_info);
    if !driver.trim().is_empty() {
        println!("Driver      : {}", driver.trim());
    }
    println!("LUT blob    : {LUT_TABLES_BYTE_LEN} B (std430 @group(0) @binding(0))");
    println!(
        "Config      : CPU={threads}T | Stage A seeds={} | Stage B jobs={}",
        cfg.seeds, cfg.jobs
    );
    println!();
}

fn main() {
    let cfg = match parse_args() {
        Ok(Some(cfg)) => cfg,
        Ok(None) => return,
        Err(msg) => {
            eprintln!("error: {msg}");
            std::process::exit(2);
        }
    };

    let ctx = match GpuContext::try_new() {
        Ok(Some(ctx)) => ctx,
        Ok(None) if !require_gpu_env() => {
            println!("No compatible Metal/Vulkan/DX12 GPU adapter found; exiting cleanly.");
            return;
        }
        Ok(None) => {
            eprintln!("SEEDFINDER_REQUIRE_GPU=1 is set, but no compatible GPU adapter was found.");
            std::process::exit(1);
        }
        Err(err) => {
            eprintln!("GPU initialization error: {err}");
            std::process::exit(1);
        }
    };

    let threads = cpu_threads();
    print_device_info(&ctx, cfg, threads);

    let preflight_diffs = stage_a::run_stage_a(&ctx, cfg.seeds, threads);
    println!();
    let kernel_diffs = stage_b::run_stage_b(&ctx, cfg.jobs, threads);
    println!();

    let total_diffs = preflight_diffs + kernel_diffs;
    if total_diffs == 0 {
        println!("Parity summary: PASS (0 diffs across Stage A + Stage B)");
    } else {
        eprintln!(
            "Parity summary: FAIL ({total_diffs} total diffs: Stage A={preflight_diffs}, Stage B={kernel_diffs})"
        );
        std::process::exit(1);
    }
}
