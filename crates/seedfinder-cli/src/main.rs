#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod cli_update;
mod cluster_controller;
mod cluster_input;
mod cluster_worker;
mod gpu_config;
#[cfg(feature = "gpu")]
mod gpu_eval;
#[cfg(feature = "gpu")]
mod gpu_screen;
mod gpu_search;
#[cfg(feature = "gpu")]
mod gpu_window;
mod json_output;
mod picker;
mod pool_volunteer;
mod scout;
mod serve;
mod terminal;

use terminal::Palette;

use std::cell::Cell;
use std::collections::hash_map::RandomState;
use std::env;
use std::fs;
use std::hash::BuildHasher as _;
use std::io::{self, IsTerminal as _, Write as _};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use shpd_seedfinder_core::SHPD_VERSION;
use shpd_seedfinder_core::catalog::{ItemId, ItemKind};
use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::main_world::CanonicalMainWorldGenerator;
use shpd_seedfinder_core::query::{
    EffectRequirement, Requirement, SearchQuery, TierRequirement, UpgradeRequirement,
};
use shpd_seedfinder_core::search::{SearchOptions, SearchProgress, search_parallel};
use shpd_seedfinder_core::seed::{DungeonSeed, TOTAL_SEEDS};

use gpu_config::{GpuMode, GpuOptions};
use gpu_search::PreparedGpuPreflight;

const DEFAULT_BENCHMARK_SEEDS: u64 = 10_000;
const SEARCH_CHUNK_SIZE: usize = 4;
const SEARCH_WINDOW_SEEDS: u64 = 4_096;
const MAX_SEARCH_WINDOW_SEEDS: u64 = 1 << 26;

#[derive(Clone, Debug, Eq, PartialEq)]
struct BenchmarkOptions {
    seeds: u64,
    workers: Option<NonZeroUsize>,
    items: Option<PathBuf>,
    random_start: bool,
    gpu: GpuOptions,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Command {
    Benchmark(BenchmarkOptions),
    ClusterController(cluster_controller::Options),
    ClusterWorker(cluster_worker::Options),
    Serve(serve::Options),
    Volunteer(pool_volunteer::Options),
    Search {
        items: PathBuf,
        workers: Option<NonZeroUsize>,
        output: Option<PathBuf>,
        json: bool,
        random_start: bool,
        gpu: GpuOptions,
    },
    Scout {
        seed: shpd_seedfinder_core::seed::DungeonSeed,
        items: Option<PathBuf>,
        output: Option<PathBuf>,
    },
    GpuInfo,
    Update {
        check_only: bool,
    },
    Help,
    Version,
}

#[derive(Debug)]
struct SearchStatistics {
    elapsed: Duration,
    seeds: u64,
    matches: usize,
}

impl SearchStatistics {
    #[allow(clippy::cast_precision_loss)] // A display-only rate does not need integer precision.
    fn report(&self, palette: Palette) -> String {
        let elapsed = self.elapsed.as_secs_f64();
        let seeds_per_second = if self.elapsed.is_zero() {
            0.0
        } else {
            self.seeds as f64 / elapsed
        };
        let Palette {
            title,
            label,
            value,
            shattered,
            reset,
            ..
        } = palette;
        format!(
            concat!(
                "\n{title}Search session statistics{reset}\n",
                "{label}Time spent:{reset} {value}{elapsed:.3} s{reset}\n",
                "{label}Average seeds/second:{reset} {value}{seeds_per_second:.2}{reset}\n",
                "{label}Seeds searched:{reset} {value}{seeds}{reset}\n",
                "{label}Matches found:{reset} {shattered}{matches}{reset}",
            ),
            title = title,
            label = label,
            value = value,
            shattered = shattered,
            reset = reset,
            elapsed = elapsed,
            seeds_per_second = seeds_per_second,
            seeds = format_seed_count(self.seeds),
            matches = self.matches,
        )
    }
}

fn format_seed_count(seeds: u64) -> String {
    if seeds < 100_000 {
        return seeds.to_string();
    }
    let (divisor, suffix) = if seeds >= 1_000_000_000 {
        (1_000_000_000, "B")
    } else if seeds >= 1_000_000 {
        (1_000_000, "M")
    } else {
        (1_000, "K")
    };
    let whole = seeds / divisor;
    // Keep up to three decimals without rounding the searched count up.
    let fraction = (seeds % divisor) * 1_000 / divisor;
    if fraction == 0 {
        format!("{whole} {suffix}")
    } else {
        let fraction = format!("{fraction:03}");
        format!("{whole}.{} {suffix}", fraction.trim_end_matches('0'))
    }
}

fn is_interactive_terminal() -> bool {
    io::stdout().is_terminal()
        && io::stderr().is_terminal()
        && !env::var("TERM").is_ok_and(|term| term == "dumb")
}

fn print_search_preamble(query: &SearchQuery) {
    if is_interactive_terminal() {
        let requirements =
            query.slot_count() + query.floor_requirements.len() + usize::from(query.needs_resin());
        let Palette {
            shattered, reset, ..
        } = Palette::stderr();
        eprintln!("{shattered}Searching for {requirements} requirements...{reset}");
    }
}

fn main() -> ExitCode {
    let command = match parse_args(env::args().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            terminal::error(error);
            eprintln!("\n{}", Palette::stderr().help(help()));
            return ExitCode::from(2);
        }
    };
    let progress = Arc::new(SearchProgress::default());
    if matches!(command, Command::Search { .. } | Command::Benchmark(_)) {
        let shutdown = Arc::clone(&progress);
        if let Err(error) = ctrlc::set_handler(move || shutdown.cancel()) {
            terminal::error(format_args!("could not install shutdown handler: {error}"));
            return ExitCode::FAILURE;
        }
    }

    match command {
        Command::Update { check_only } => cli_update::run(check_only),
        Command::Benchmark(options) => match benchmark_command(&options, &progress) {
            Ok(report) => {
                if progress.is_cancelled() {
                    println!();
                }
                println!("{}", Palette::stdout().report(&report));
                ExitCode::SUCCESS
            }
            Err(error) => {
                terminal::error(format_args!("benchmark failed: {error}"));
                ExitCode::FAILURE
            }
        },
        Command::ClusterController(options) => {
            cluster_exit("controller", cluster_controller::run(&options))
        }
        Command::ClusterWorker(options) => cluster_exit("worker", cluster_worker::run(&options)),
        Command::Serve(options) => match serve::run(options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                terminal::error(format_args!("serve: {error}"));
                ExitCode::FAILURE
            }
        },
        Command::Volunteer(options) => cluster_exit("volunteer", pool_volunteer::run(&options)),
        Command::Search {
            items,
            workers,
            output,
            json,
            random_start,
            gpu,
        } => match search_command(
            &items,
            workers,
            output.as_deref(),
            json,
            random_start,
            gpu,
            &progress,
        ) {
            Ok(statistics) => {
                eprintln!("{}", statistics.report(Palette::stderr()));
                ExitCode::SUCCESS
            }
            Err(error) => {
                terminal::error(format_args!("search failed: {error}"));
                ExitCode::FAILURE
            }
        },
        Command::Scout {
            seed,
            items,
            output,
        } => match scout::run(seed, items.as_deref(), output.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                terminal::error(format_args!("scout failed: {error}"));
                ExitCode::FAILURE
            }
        },
        Command::GpuInfo => match gpu_config::format_gpu_info() {
            Ok(report) => {
                print!("{}", Palette::stdout().report(&report));
                ExitCode::SUCCESS
            }
            Err(error) => {
                terminal::error(format_args!("gpu-info failed: {error}"));
                ExitCode::FAILURE
            }
        },
        Command::Help => {
            print!("{}", Palette::stdout().help(help()));
            ExitCode::SUCCESS
        }
        Command::Version => {
            println!("{}", Palette::stdout().version());
            ExitCode::SUCCESS
        }
    }
}

fn cluster_exit(role: &str, result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            terminal::error(format_args!("cluster {role}: {error}"));
            ExitCode::FAILURE
        }
    }
}

#[allow(clippy::too_many_lines)] // Linear option dispatch keeps argument conflicts together.
fn parse_args(arguments: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let arguments = arguments.into_iter().collect::<Vec<_>>();
    // The general parser quotes unknown arguments. Never echo a misplaced link.
    if arguments
        .iter()
        .any(|arg| arg.contains("#host=") || arg.starts_with("--cluster-controller="))
    {
        return Err("pass the controller link on stdin to --cluster-controller".to_owned());
    }
    if arguments
        .iter()
        .any(|arg| arg.starts_with("--cluster-worker="))
    {
        return Err("use --cluster-worker [--host ADDRESS]".to_owned());
    }
    if arguments.first().is_some_and(|arg| arg == "serve") {
        if arguments[1..] == ["--help"] {
            return Ok(Command::Help);
        }
        return serve::parse(&arguments[1..]).map(Command::Serve);
    }
    if arguments
        .first()
        .is_some_and(|arg| arg == "volunteer" || arg == "--volunteer")
    {
        return pool_volunteer::parse(&arguments).map(Command::Volunteer);
    }
    if arguments.first().is_some_and(|arg| arg == "update") {
        return match &arguments[1..] {
            [] => Ok(Command::Update { check_only: false }),
            [flag] if flag == "--check" => Ok(Command::Update { check_only: true }),
            [flag] if flag == "--help" || flag == "-h" => Ok(Command::Help),
            _ => Err("use seed-seeker update [--check]".to_owned()),
        };
    }
    if arguments.iter().any(|arg| arg == "--cluster-worker") {
        return cluster_worker::parse(&arguments).map(Command::ClusterWorker);
    }
    if arguments.iter().any(|arg| arg == "--cluster-controller") {
        return cluster_controller::parse(&arguments).map(Command::ClusterController);
    }
    if arguments.len() <= 1 {
        match arguments.first().map(String::as_str) {
            None | Some("--help" | "-h") => return Ok(Command::Help),
            Some("--version" | "-V") => return Ok(Command::Version),
            Some("--gpu-info") => return Ok(Command::GpuInfo),
            _ => {}
        }
    }

    let mut scout_seed = None;
    let mut benchmark_seeds = None;
    let mut workers = None;
    let mut items = None;
    let mut output = None;
    let mut json = false;
    let mut random_start = false;
    let mut gpu = GpuOptions::default();
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--daily" | "--scout" => {
                if scout_seed.is_some() {
                    return Err("specify only one of --daily or --scout".to_owned());
                }
                let daily = arguments[index] == "--daily";
                let value = arguments.get(index + 1).filter(|arg| !arg.starts_with('-'));
                if value.is_some() {
                    index += 1;
                }
                let seed = scout::parse_seed(value.map(String::as_str), daily)?;
                scout_seed = Some(seed);
            }
            "--benchmark" | "-b" => {
                if benchmark_seeds.is_some() {
                    return Err("benchmark may only be specified once".to_owned());
                }
                let mut seeds = DEFAULT_BENCHMARK_SEEDS;
                if arguments
                    .get(index + 1)
                    .is_some_and(|argument| !argument.starts_with('-'))
                {
                    index += 1;
                    seeds = parse_seed_count(&arguments[index])?;
                }
                benchmark_seeds = Some(seeds);
            }
            "--workers" => {
                if workers.is_some() {
                    return Err("--workers may only be specified once".to_owned());
                }
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| "--workers requires a positive integer".to_owned())?;
                workers = Some(parse_worker_count(value)?);
            }
            "--items" | "-i" => {
                if items.is_some() {
                    return Err("--items may only be specified once".to_owned());
                }
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| "--items requires a JSON file path".to_owned())?;
                items = Some(PathBuf::from(value));
            }
            "--output" | "-o" => {
                if output.is_some() {
                    return Err("--output may only be specified once".to_owned());
                }
                index += 1;
                let value = arguments
                    .get(index)
                    .filter(|value| !value.is_empty() && !value.starts_with('-'))
                    .ok_or_else(|| {
                        "--output requires a file path (stdout is not supported)".to_owned()
                    })?;
                output = Some(PathBuf::from(value));
            }
            "--json" => parse_flag(&mut json, "--json")?,
            "--random-start" => parse_flag(&mut random_start, "--random-start")?,
            "--no-gpu" => {
                if gpu.mode.is_some() {
                    return Err("--gpu and --no-gpu may only be specified once".to_owned());
                }
                gpu.mode = Some(GpuMode::Off);
            }
            "--gpu" => {
                if gpu.mode.is_some() {
                    return Err("--gpu and --no-gpu may only be specified once".to_owned());
                }
                let mode = if arguments
                    .get(index + 1)
                    .is_some_and(|arg| !arg.starts_with('-'))
                {
                    index += 1;
                    GpuMode::parse(&arguments[index])?
                } else {
                    GpuMode::On
                };
                gpu.mode = Some(mode);
            }
            arg if arg.starts_with("--gpu=") => {
                if gpu.mode.is_some() {
                    return Err("--gpu and --no-gpu may only be specified once".to_owned());
                }
                gpu.mode = Some(GpuMode::parse(&arg["--gpu=".len()..])?);
            }
            "--gpu-batch" => {
                if gpu.batch_size.is_some() {
                    return Err("--gpu-batch may only be specified once".to_owned());
                }
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| "--gpu-batch requires a positive integer".to_owned())?;
                gpu.batch_size = Some(gpu_config::parse_gpu_batch(value)?);
            }
            arg if arg.starts_with("--gpu-batch=") => {
                if gpu.batch_size.is_some() {
                    return Err("--gpu-batch may only be specified once".to_owned());
                }
                gpu.batch_size = Some(gpu_config::parse_gpu_batch(&arg["--gpu-batch=".len()..])?);
            }
            "--gpu-info" => {
                return Err("--gpu-info cannot be combined with other options".to_owned());
            }
            "--name" => return Err("--name requires --cluster-worker".to_owned()),
            "--help" | "-h" | "--version" | "-V" => {
                return Err("help and version cannot be combined with other options".to_owned());
            }
            argument => return Err(format!("unknown option '{argument}'")),
        }
        index += 1;
    }

    if let Some(seed) = scout_seed {
        if benchmark_seeds.is_some()
            || workers.is_some()
            || json
            || random_start
            || gpu != GpuOptions::default()
        {
            return Err(
                "--daily and --scout cannot be combined with --benchmark, --workers, --json, --random-start or --gpu options"
                    .to_owned(),
            );
        }
        return Ok(Command::Scout {
            seed,
            items,
            output,
        });
    }
    if json && output.is_none() {
        return Err("--json requires --output FILE".to_owned());
    }
    if output.is_some() && (benchmark_seeds.is_some() || items.is_none()) {
        return Err("--output and --json require an --items search without --benchmark".to_owned());
    }
    if let Some(seeds) = benchmark_seeds {
        return Ok(Command::Benchmark(BenchmarkOptions {
            seeds,
            workers,
            items,
            random_start,
            gpu,
        }));
    }
    if let Some(items) = items {
        return Ok(Command::Search {
            items,
            workers,
            output,
            json,
            random_start,
            gpu,
        });
    }
    if workers.is_some() && !random_start && gpu == GpuOptions::default() {
        return Err(
            "--workers requires --benchmark, --items, --cluster-controller or --cluster-worker"
                .to_owned(),
        );
    }
    Err("--random-start and --gpu options require --benchmark or --items".to_owned())
}

fn parse_flag(flag: &mut bool, name: &str) -> Result<(), String> {
    if *flag {
        return Err(format!("{name} may only be specified once"));
    }
    *flag = true;
    Ok(())
}

fn parse_seed_count(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|seeds| (1..=TOTAL_SEEDS).contains(seeds))
        .ok_or_else(|| format!("benchmark seed count must be between 1 and {TOTAL_SEEDS}"))
}

fn parse_worker_count(value: &str) -> Result<NonZeroUsize, String> {
    value
        .parse::<usize>()
        .ok()
        .and_then(NonZeroUsize::new)
        .ok_or_else(|| "--workers requires a positive integer".to_owned())
}

fn help() -> &'static str {
    concat!(
        "Seed Seeker command-line tools\n\n",
        "Usage:\n",
        "  seed-seeker --items FILE [--gpu [MODE]] [--random-start] [--workers WORKERS] [--output FILE [--json]]\n",
        "  seed-seeker [--items FILE] --benchmark [SEEDS] [--gpu [MODE]] [--random-start] [--workers WORKERS]\n",
        "  seed-seeker update [--check]\n",
        "      Check GitHub for a newer release and install it on Linux and macOS.\n",
        "      Use --check to report availability without changing files.\n",
        "  seed-seeker --daily [YYYY-MM-DD] [--items FILE] [--output FILE]\n",
        "  seed-seeker --scout CODE [--items FILE] [--output FILE]\n",
        "  seed-seeker --cluster-controller --items FILE [--workers WORKERS] [--seeds N] [--remote-only]\n",
        "  seed-seeker --cluster-controller --host <IPv4> [--port <PORT>] --items <FILE> [--workers WORKERS] [--seeds N] [--remote-only]\n",
        "  seed-seeker --cluster-worker [--host ADDRESS] [--name LABEL] [--workers WORKERS] [--interactive]\n",
        "  seed-seeker serve [--non-interactive | -i] [--cluster [PORT] | --no-cluster] [--local | --lan | --host IP] [--port PORT] [--workers N] [--no-gpu]\n",
        "      Guided setup in a terminal. --non-interactive starts immediately.\n",
        "      -i, --interactive  Force the device picker (also available for --cluster-worker).\n",
        "      Native web UI on localhost, LAN and Tailnet (46004). Use --local for SSH only.\n",
        "      Trusted networks only. Helpers can join on 46003 and receive cluster queries.\n",
        "      --no-cluster skips hosting. --host IP or --lan (all IPv4) requires --cluster for helpers.\n",
        "  seed-seeker volunteer [--workers WORKERS] [--url URL]\n",
        "  seed-seeker --gpu-info\n\n",
        "Options:\n",
        "      --cluster-controller  Host or control a cluster; type start to search\n",
        "                            Without --host, paste an external controller link on stdin\n",
        "                            Prints seed codes and optional tab-separated trinket IDs\n",
        "                            Stops at 1024 matches, Ctrl+C or stdin EOF\n",
        "      --host <ADDR>         Controller bind IPv4 (0.0.0.0 for LAN+Tailnet) or worker target\n",
        "      --port <PORT>         Port for controller --host [default: 46003; 0 picks a free port]\n",
        "      --seeds N             Controller scan length from AAA-AAA-AAA [default: all]\n",
        "      --remote-only         Disable local scanning in controller mode\n",
        "      --cluster-worker      Auto-discover a LAN/Tailnet controller and help until Ctrl+C\n",
        "                            Or pass --host ADDRESS (or pipe an address or cloud link on stdin)\n",
        "      --name LABEL          Helper name [default: Seed Seeker]\n",
        "      --daily [YYYY-MM-DD]  Scout a daily run [default: today in UTC]\n",
        "      --scout CODE          Scout a nine-letter seed code\n",
        "  -b, --benchmark [SEEDS]  Benchmark a seed search\n",
        "                            [default: 10000]\n",
        "  -i, --items FILE          Read search requirements from a JSON file\n",
        "      --workers WORKERS     Number of search workers [default: available CPUs]\n",
        "                            Helpers default to 1 and use at most 32 available CPUs\n",
        "      --gpu [MODE]          Stage-A GPU preflight: auto, on, off, metal, vulkan, dx12\n",
        "                            [default: auto; bare --gpu means on; env: SEEDFINDER_GPU]\n",
        "      --no-gpu              Disable GPU preflight (alias for --gpu off)\n",
        "      --gpu-batch SEEDS     Seeds per GPU dispatch [default: 524288 iGPU / 1048576 dGPU,\n",
        "                            up to 4194240 when batches finish in under 4 ms]\n",
        "      --gpu-info            List detected Metal/Vulkan/DX12 GPU adapters and exit\n",
        "      --random-start        Start at a random seed [default: AAA-AAA-AAA]\n",
        "                            Advance by 1, wrapping after ZZZ-ZZZ-ZZZ\n",
        "  -o, --output FILE         Write matching seeds to a file (replaces existing)\n",
        "      --json                Export app-importable JSON; requires --output FILE\n",
        "                            Keeps the file valid; stops at 1024 matches\n",
        "  -h, --help                Print help\n",
        "  -V, --version             Print version\n",
        "\nCtrl+C stops gracefully and prints session statistics.\n",
    )
}

fn benchmark_command(
    benchmark: &BenchmarkOptions,
    progress: &SearchProgress,
) -> Result<String, String> {
    let query = benchmark
        .items
        .as_deref()
        .map(load_query)
        .transpose()?
        .unwrap_or_else(benchmark_query);
    let workers = benchmark
        .workers
        .unwrap_or_else(SearchOptions::available_parallelism);
    let start_seed = search_start(benchmark.random_start);
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let plan = QueryPlan::analyze(&query);
    if let Some(gpu) =
        PreparedGpuPreflight::prepare(&plan, query.challenges, benchmark.gpu, workers)?
    {
        let stats = gpu.run_search(
            &generator,
            &query,
            &plan,
            workers,
            start_seed,
            benchmark.seeds,
            usize::MAX,
            progress,
            |_| Ok(()),
        )?;
        #[allow(clippy::cast_precision_loss)]
        let throughput = if stats.elapsed.is_zero() {
            0.0
        } else {
            stats.tested as f64 / stats.elapsed.as_secs_f64()
        };
        return Ok(format!(
            concat!(
                "Seed Seeker benchmark (Shattered Pixel Dungeon {shpd_version})\n",
                "Workers: {workers}\n",
                "Preflight: GPU · {gpu_summary} · {pruned:.1}% pruned\n",
                "Seeds tested: {tested}\n",
                "Matches: {matches}\n",
                "Elapsed: {elapsed:.3} s\n",
                "Throughput: {throughput:.0} seeds/s",
            ),
            shpd_version = SHPD_VERSION,
            workers = workers,
            gpu_summary = gpu.summary_line(),
            pruned = stats.pruned_percent(),
            tested = stats.tested,
            matches = stats.matches,
            elapsed = stats.elapsed.as_secs_f64(),
            throughput = throughput,
        ));
    }

    let mut matches = 0;
    let mut elapsed = std::time::Duration::ZERO;
    for range in search_ranges(start_seed, benchmark.seeds, TOTAL_SEEDS)
        .take_while(|_| !progress.is_cancelled())
    {
        let outcome = search_parallel(
            &generator,
            &query,
            SearchOptions {
                start_seed: range.start,
                end_seed_exclusive: range.end,
                workers,
                chunk_size: NonZeroUsize::new(SEARCH_CHUNK_SIZE).expect("chunk size is non-zero"),
                max_results: NonZeroUsize::MAX,
            },
            progress,
        )
        .map_err(|error| format!("{error:?}"))?;
        matches += outcome.worlds.len();
        elapsed += outcome.elapsed;
    }
    // SearchProgress is cumulative across the ranges on either side of a wrap.
    let tested = progress.tested();
    #[allow(clippy::cast_precision_loss)] // Display-only throughput.
    let throughput = if elapsed.is_zero() {
        0.0
    } else {
        tested as f64 / elapsed.as_secs_f64()
    };

    Ok(format!(
        concat!(
            "Seed Seeker benchmark (Shattered Pixel Dungeon {shpd_version})\n",
            "Workers: {workers}\n",
            "Seeds tested: {tested}\n",
            "Matches: {matches}\n",
            "Elapsed: {elapsed:.3} s\n",
            "Throughput: {throughput:.0} seeds/s",
        ),
        shpd_version = SHPD_VERSION,
        workers = workers,
        tested = tested,
        matches = matches,
        elapsed = elapsed.as_secs_f64(),
        throughput = throughput,
    ))
}

fn search_command(
    items: &Path,
    workers: Option<NonZeroUsize>,
    output: Option<&Path>,
    json: bool,
    random_start: bool,
    gpu_options: GpuOptions,
    progress: &SearchProgress,
) -> Result<SearchStatistics, String> {
    let query = load_query(items)?;
    if let Some(path) = output {
        if fs::canonicalize(path).ok() == fs::canonicalize(items).ok() {
            return Err("--output must be different from the --items file".to_owned());
        }
    }
    let workers = workers.unwrap_or_else(SearchOptions::available_parallelism);
    if is_interactive_terminal() {
        let Palette { title, reset, .. } = Palette::stderr();
        eprintln!("{title}Seed Seeker v{}{reset}", env!("CARGO_PKG_VERSION"));
    }
    let plan = QueryPlan::analyze(&query);
    let gpu = PreparedGpuPreflight::prepare(&plan, query.challenges, gpu_options, workers)?;
    let start_seed = search_start(random_start);
    if json {
        let path = output.ok_or("--json requires --output FILE")?;
        let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
        return if let Some(gpu) = gpu {
            json_output::search_gpu(
                &gpu, &generator, &query, &plan, workers, path, start_seed, progress,
            )
        } else {
            json_output::search(
                &Arc::new(generator),
                &query,
                workers,
                path,
                start_seed,
                progress,
            )
        };
    }
    let started = Instant::now();
    let colors = output.map_or_else(Palette::stdout, |_| Palette::default());
    let stdout = io::stdout();
    let mut output: Box<dyn io::Write> = match output {
        Some(path) => Box::new(io::BufWriter::new(
            fs::File::create(path)
                .map_err(|error| format!("could not create '{}': {error}", path.display()))?,
        )),
        None => Box::new(io::BufWriter::new(stdout.lock())),
    };
    if plan.is_unsatisfiable() {
        crate::terminal::warn(format_args!(
            "seed-seeker: no seed can satisfy this query within depth {}; nothing to search",
            query.max_depth
        ));
        return Ok(SearchStatistics {
            elapsed: started.elapsed(),
            seeds: 0,
            matches: 0,
        });
    }
    print_search_preamble(&query);
    if let Some(gpu) = gpu {
        return run_gpu_text_search(
            &gpu,
            &query,
            &plan,
            workers,
            start_seed,
            &mut *output,
            colors,
            started,
            progress,
        );
    }
    let mut matches = 0;
    let window = Cell::new(SEARCH_WINDOW_SEEDS);
    for range in search_ranges_sized(start_seed, TOTAL_SEEDS, || window.get())
        .take_while(|_| !progress.is_cancelled())
    {
        let outcome = search_parallel(
            &CanonicalMainWorldGenerator::with_challenges(query.challenges),
            &query,
            SearchOptions {
                start_seed: range.start,
                end_seed_exclusive: range.end,
                workers,
                chunk_size: NonZeroUsize::new(SEARCH_CHUNK_SIZE).expect("chunk size is non-zero"),
                max_results: NonZeroUsize::MAX,
            },
            progress,
        )
        .map_err(|error| format!("{error:?}"))?;
        window.set(next_search_window(window.get(), outcome.elapsed));
        matches += outcome.worlds.len();
        for world in outcome.worlds {
            writeln!(output, "{}{}{}", colors.shattered, world.seed, colors.reset)
                .map_err(|error| format!("could not write matching seed: {error}"))?;
        }
        output
            .flush()
            .map_err(|error| format!("could not flush matching seeds: {error}"))?;
    }
    Ok(SearchStatistics {
        elapsed: started.elapsed(),
        // The same progress object spans every window; its count is cumulative.
        seeds: progress.tested(),
        matches,
    })
}

/// Matches print once per window and every window starts its own workers, so
/// keep each one long enough to hide that cost and short enough to feel live.
fn next_search_window(current: u64, elapsed: Duration) -> u64 {
    if elapsed < Duration::from_millis(50) {
        (current * 4).min(MAX_SEARCH_WINDOW_SEEDS)
    } else if elapsed > Duration::from_millis(400) {
        (current / 4).max(SEARCH_WINDOW_SEEDS)
    } else {
        current
    }
}

#[allow(clippy::too_many_arguments)]
fn run_gpu_text_search(
    gpu: &PreparedGpuPreflight,
    query: &SearchQuery,
    plan: &QueryPlan,
    workers: NonZeroUsize,
    start_seed: DungeonSeed,
    output: &mut dyn io::Write,
    colors: Palette,
    started: Instant,
    progress: &SearchProgress,
) -> Result<SearchStatistics, String> {
    crate::terminal::preflight(gpu.summary_line());
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let stats = gpu.run_search(
        &generator,
        query,
        plan,
        workers,
        start_seed,
        TOTAL_SEEDS,
        usize::MAX,
        progress,
        |seeds| {
            for seed in seeds {
                writeln!(output, "{}{seed}{}", colors.shattered, colors.reset)
                    .map_err(|error| format!("could not write matching seed: {error}"))?;
            }
            output
                .flush()
                .map_err(|error| format!("could not flush matching seeds: {error}"))
        },
    )?;
    Ok(SearchStatistics {
        elapsed: started.elapsed(),
        seeds: stats.tested,
        matches: stats.matches,
    })
}

fn search_start(random_start: bool) -> DungeonSeed {
    if !random_start {
        return DungeonSeed::MIN;
    }
    // Match the native apps' initial traversal start. Each CLI invocation is
    // a fresh search, so it does not need the apps' between-search stride.
    let value = RandomState::new().hash_one(0_u8) % TOTAL_SEEDS;
    let seed = DungeonSeed::new(value).expect("random start is inside the seed space");
    let Palette { title, reset, .. } = Palette::stderr();
    eprintln!("Starting at {title}{seed}{reset}");
    seed
}

/// Splits a consecutive traversal into bounded numeric ranges, wrapping once
/// at the end of the seed space. `count` is the number of seeds to visit, not
/// an absolute end seed, so a full search also covers the seeds before its start.
fn search_ranges(
    start_seed: DungeonSeed,
    count: u64,
    window_seeds: u64,
) -> impl Iterator<Item = Range<u64>> {
    search_ranges_sized(start_seed, count, move || window_seeds)
}

/// [`search_ranges`] that asks for the window size before each range.
fn search_ranges_sized(
    start_seed: DungeonSeed,
    mut count: u64,
    window_seeds: impl Fn() -> u64,
) -> impl Iterator<Item = Range<u64>> {
    debug_assert!(count <= TOTAL_SEEDS);
    let mut start = start_seed.value();
    std::iter::from_fn(move || {
        if count == 0 {
            return None;
        }
        let window_seeds = window_seeds();
        debug_assert!(window_seeds > 0);
        let len = count.min(window_seeds).min(TOTAL_SEEDS - start);
        let range = start..start + len;
        count -= len;
        start = range.end % TOTAL_SEEDS;
        Some(range)
    })
}

fn load_query(path: &Path) -> Result<SearchQuery, String> {
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("could not read '{}': {error}", path.display()))?;
    shpd_seedfinder_core::json_query::decode(&contents)
        .map_err(|error| format!("could not parse '{}': {error}", path.display()))
}

/// The canonical benchmark: a +5 Runic Blade anywhere in the first 19 floors.
///
/// A tier-4 weapon among the Imp's reward options is the only thing in v4.0.0
/// that reaches +5, so the plan runs to the Imp's depth-19 deadline and no
/// quest window can end it sooner: every seed is generated through the City.
/// The vault sub-level is not built — its treasure stops at +4 — which keeps
/// the workload the plain cost of nineteen floors. Numbers published against
/// the older engine, or against the +3 Wand of Fireblast workload used before
/// it, are not comparable with current ones.
fn benchmark_query() -> SearchQuery {
    SearchQuery {
        floor_requirements: Vec::new(),
        auto_apply_trinket: false,
        arcane_resin_filter: shpd_seedfinder_core::query::ArcaneResinFilter::default(),
        arcane_resin_auto: false,
        arcane_resin: 0,
        requirements: vec![Requirement {
            kind: ItemKind::Weapon,
            weapon_category: None,
            item: Some(ItemId::RunicBlade),
            tier: TierRequirement::Any,
            upgrade: UpgradeRequirement::Exact(5),
            effect: EffectRequirement::Any,
            require_uncursed: false,
            select_trinket: false,
            trinket_transmutations: 0,
            artifact_transmutations: 0,
            blanket: false,
            allow_extra_copies: false,
            exclude_resin: false,
            source: None,
            identity_group: None,
            max_depth: None,
            alternative_group: None,
            level_sum: None,
        }],
        max_depth: 19,
        challenges: Challenges::NONE,
        require_blacksmith: false,
        exclude_blacksmith_rewards: false,
        wandmaker_quest: None,
    }
}

#[cfg(test)]
mod tests {
    use crate::Palette;
    use std::num::NonZeroUsize;
    use std::path::PathBuf;
    use std::time::Duration;

    use shpd_seedfinder_core::search::SearchProgress;
    use shpd_seedfinder_core::seed::{DungeonSeed, TOTAL_SEEDS};

    use super::{
        BenchmarkOptions, Command, GpuMode, GpuOptions, MAX_SEARCH_WINDOW_SEEDS,
        SEARCH_WINDOW_SEEDS, SearchStatistics, help, next_search_window, parse_args, search_ranges,
        search_ranges_sized, search_start,
    };

    fn benchmark(seeds: u64, workers: Option<usize>) -> Command {
        Command::Benchmark(BenchmarkOptions {
            seeds,
            workers: workers.and_then(NonZeroUsize::new),
            items: None,
            random_start: false,
            gpu: GpuOptions::default(),
        })
    }

    #[test]
    fn accepts_both_benchmark_flags_with_an_optional_seed_count() {
        assert_eq!(
            parse_args(["--benchmark".to_owned()]),
            Ok(benchmark(10_000, None))
        );
        assert_eq!(
            parse_args(["-b".to_owned(), "1000".to_owned()]),
            Ok(benchmark(1_000, None))
        );
    }

    #[test]
    fn accepts_a_worker_count_before_or_after_the_benchmark() {
        assert_eq!(
            parse_args([
                "--benchmark".to_owned(),
                "1000".to_owned(),
                "--workers".to_owned(),
                "4".to_owned(),
            ]),
            Ok(benchmark(1_000, Some(4)))
        );
        assert_eq!(
            parse_args(["--workers".to_owned(), "2".to_owned(), "-b".to_owned(),]),
            Ok(benchmark(10_000, Some(2)))
        );
    }

    #[test]
    fn defaults_to_help_and_accepts_standard_information_flags() {
        assert_eq!(parse_args([]), Ok(Command::Help));
        assert_eq!(parse_args(["--help".to_owned()]), Ok(Command::Help));
        assert_eq!(parse_args(["-h".to_owned()]), Ok(Command::Help));
        assert_eq!(parse_args(["--version".to_owned()]), Ok(Command::Version));
        assert_eq!(parse_args(["-V".to_owned()]), Ok(Command::Version));
    }

    #[test]
    fn items_file_starts_a_search_without_the_benchmark_flag() {
        assert_eq!(
            parse_args([
                "--items".to_owned(),
                "requirements.json".to_owned(),
                "--workers".to_owned(),
                "3".to_owned(),
            ]),
            Ok(Command::Search {
                items: PathBuf::from("requirements.json"),
                workers: NonZeroUsize::new(3),
                output: None,
                json: false,
                random_start: false,
                gpu: GpuOptions::default(),
            })
        );
        assert_eq!(
            parse_args(["-i".to_owned(), "requirements.json".to_owned()]),
            Ok(Command::Search {
                items: PathBuf::from("requirements.json"),
                workers: None,
                output: None,
                json: false,
                random_start: false,
                gpu: GpuOptions::default(),
            })
        );
    }

    #[test]
    fn items_file_can_customize_a_benchmark_query() {
        assert_eq!(
            parse_args([
                "-i".to_owned(),
                "requirements.json".to_owned(),
                "-b".to_owned(),
                "1000".to_owned(),
            ]),
            Ok(Command::Benchmark(BenchmarkOptions {
                seeds: 1_000,
                workers: None,
                items: Some(PathBuf::from("requirements.json")),
                random_start: false,
                gpu: GpuOptions::default(),
            }))
        );
    }

    #[test]
    fn accepts_json_and_text_output_files_in_either_option_order() {
        for arguments in [
            vec![
                "--items",
                "requirements.json",
                "--json",
                "--output",
                "results.json",
            ],
            vec!["-o", "results.json", "--json", "-i", "requirements.json"],
        ] {
            assert_eq!(
                parse_args(arguments.into_iter().map(str::to_owned)),
                Ok(Command::Search {
                    items: PathBuf::from("requirements.json"),
                    workers: None,
                    output: Some(PathBuf::from("results.json")),
                    json: true,
                    random_start: false,
                    gpu: GpuOptions::default(),
                })
            );
        }
        assert_eq!(
            parse_args(["-i", "requirements.json", "-o", "seeds.txt"].map(str::to_owned)),
            Ok(Command::Search {
                items: PathBuf::from("requirements.json"),
                workers: None,
                output: Some(PathBuf::from("seeds.txt")),
                json: false,
                random_start: false,
                gpu: GpuOptions::default(),
            })
        );
    }

    #[test]
    fn rejects_missing_duplicate_and_benchmark_output_options() {
        assert_eq!(
            parse_args(["-i", "requirements.json", "--json"].map(str::to_owned)),
            Err("--json requires --output FILE".to_owned())
        );
        for arguments in [
            vec!["--json"],
            vec!["--json", "--output", "results.json"],
            vec!["--output", "results.txt"],
            vec!["-i", "requirements.json", "--output"],
            vec!["-i", "requirements.json", "--output", "--json"],
            vec!["-i", "requirements.json", "--output", ""],
            vec!["-i", "requirements.json", "--json", "--output", "-"],
            vec![
                "-i",
                "requirements.json",
                "--json",
                "--json",
                "-o",
                "results.json",
            ],
            vec!["-i", "requirements.json", "--output", "one", "-o", "two"],
            vec!["--benchmark", "--output", "results.txt"],
            vec![
                "-i",
                "requirements.json",
                "-b",
                "--json",
                "-o",
                "results.json",
            ],
        ] {
            assert!(
                parse_args(arguments.iter().map(|value| (*value).to_owned())).is_err(),
                "{arguments:?}"
            );
        }
    }

    #[test]
    fn resin_only_search_loads_filters_and_exports_the_query() {
        let directory = tempfile::tempdir().unwrap();
        let items = directory.path().join("resin.json");
        let output = directory.path().join("results.json");
        std::fs::write(&items, r#"{"max_depth":1,"require_blacksmith":true,"requirements":[],"arcane_resin":65535,"arcane_resin_filter":{"uncursed":false,"max_depth":4,"source":"chest"}}"#).unwrap();
        let query = super::load_query(&items).unwrap();
        assert_eq!(query.arcane_resin, 65535);
        assert!(!query.arcane_resin_filter.uncursed);
        assert_eq!(
            query.arcane_resin_filter.source,
            Some(shpd_seedfinder_core::model::ItemSource::Chest)
        );
        super::search_command(
            &items,
            NonZeroUsize::new(1),
            Some(&output),
            true,
            false,
            GpuOptions::default(),
            &SearchProgress::default(),
        )
        .unwrap();
        let imported =
            shpd_seedfinder_core::results_export::decode(&std::fs::read_to_string(output).unwrap())
                .unwrap();
        assert_eq!(imported.query, query);
        assert!(imported.seeds.is_empty());
    }

    #[test]
    fn impossible_search_creates_an_importable_empty_export() {
        let directory = tempfile::tempdir().unwrap();
        let items = directory.path().join("requirements.json");
        let output = directory.path().join("results.json");
        std::fs::write(
            &items,
            r#"{"max_depth":1,"requirements":[{"item":"ring_wealth","upgrade":4}]}"#,
        )
        .unwrap();
        let statistics = super::search_command(
            &items,
            NonZeroUsize::new(1),
            Some(&output),
            true,
            true,
            GpuOptions::default(),
            &SearchProgress::default(),
        )
        .unwrap();
        assert_eq!(statistics.seeds, 0);
        assert_eq!(statistics.matches, 0);
        let imported =
            shpd_seedfinder_core::results_export::decode(&std::fs::read_to_string(output).unwrap())
                .unwrap();
        assert!(imported.seeds.is_empty());
        assert_eq!(imported.query, super::load_query(&items).unwrap());
    }

    #[test]
    fn refuses_to_overwrite_the_input_query() {
        let directory = tempfile::tempdir().unwrap();
        let items = directory.path().join("requirements.json");
        let contents = r#"{"requirements":[{"kind":"ring"}]}"#;
        std::fs::write(&items, contents).unwrap();
        for json in [false, true] {
            assert!(
                super::search_command(
                    &items,
                    NonZeroUsize::new(1),
                    Some(&items),
                    json,
                    true,
                    GpuOptions::default(),
                    &SearchProgress::default(),
                )
                .is_err()
            );
            assert_eq!(std::fs::read_to_string(&items).unwrap(), contents);
        }
    }

    #[test]
    fn rejects_unknown_or_conflicting_arguments() {
        assert_eq!(
            parse_args(["--unknown".to_owned()]),
            Err("unknown option '--unknown'".to_owned())
        );
        assert_eq!(
            parse_args(["-b".to_owned(), "--help".to_owned()]),
            Err("help and version cannot be combined with other options".to_owned())
        );
    }

    #[test]
    fn rejects_invalid_seed_and_worker_counts() {
        for value in ["0", "many", &(TOTAL_SEEDS + 1).to_string()] {
            assert!(parse_args(["-b".to_owned(), value.to_owned()]).is_err());
        }
        for value in ["0", "many"] {
            assert!(
                parse_args(["-b".to_owned(), "--workers".to_owned(), value.to_owned(),]).is_err()
            );
        }
        assert_eq!(
            parse_args(["--workers".to_owned(), "4".to_owned()]),
            Err(
                "--workers requires --benchmark, --items, --cluster-controller or --cluster-worker"
                    .to_owned()
            )
        );
    }

    #[test]
    fn daily_and_seed_scout_arguments_validate_dates_and_conflicts() {
        use shpd_seedfinder_core::seed::DungeonSeed;
        assert_eq!(
            parse_args(["--daily", "2026-09-25"].map(str::to_owned)),
            Ok(Command::Scout {
                seed: DungeonSeed::from_daily_date("2026-09-25").unwrap(),
                items: None,
                output: None,
            })
        );
        assert!(
            matches!(parse_args(["--daily".to_owned()]), Ok(Command::Scout { seed, .. }) if seed.is_daily())
        );
        assert!(
            matches!(parse_args(["--scout", "ABC-DEF-GHI"].map(str::to_owned)), Ok(Command::Scout { seed, .. }) if !seed.is_daily())
        );
        for args in [
            vec!["--daily", "2026-02-29"],
            vec!["--daily", "2026-9-25"],
            vec!["--daily", "--scout", "ABC-DEF-GHI"],
            vec!["--daily", "--benchmark"],
            vec!["--daily", "--workers", "2"],
            vec!["--daily", "--json"],
            vec!["--daily", "--random-start"],
            vec!["--random-start", "--scout", "ABC-DEF-GHI"],
            vec!["--daily", "--daily"],
            vec!["--scout"],
        ] {
            assert!(parse_args(args.into_iter().map(str::to_owned)).is_err());
        }
    }

    #[test]
    fn help_lists_benchmark_seed_and_worker_options() {
        assert!(help().contains("-b, --benchmark"));
        assert!(help().contains("-i, --items FILE"));
        assert!(help().contains("--workers WORKERS"));
        assert!(help().contains("--gpu [MODE]"));
        assert!(help().contains("--no-gpu"));
        assert!(help().contains("--gpu-batch SEEDS"));
        assert!(help().contains("--gpu-info"));
        assert!(help().contains("--output FILE"));
        assert!(help().contains("--json"));
        assert!(help().contains("Ctrl+C"));
        assert!(help().contains("--random-start"));
        assert!(help().contains("default: AAA-AAA-AAA"));
        assert!(help().contains("Advance by 1"));
    }

    #[test]
    fn session_statistics_report_average_rate_and_handle_zero_elapsed_time() {
        let statistics = SearchStatistics {
            elapsed: Duration::from_secs(2),
            seeds: 125,
            matches: 3,
        };
        assert_eq!(
            statistics.report(Palette::default()),
            concat!(
                "\nSearch session statistics\n",
                "Time spent: 2.000 s\n",
                "Average seeds/second: 62.50\n",
                "Seeds searched: 125\n",
                "Matches found: 3",
            )
        );
        let empty = SearchStatistics {
            elapsed: Duration::ZERO,
            seeds: 0,
            matches: 0,
        };
        assert!(
            empty
                .report(Palette::default())
                .contains("Average seeds/second: 0.00")
        );
    }

    #[test]
    fn benchmark_reports_requested_count_and_honors_cancellation() {
        for random_start in [false, true] {
            for cancelled in [false, true] {
                let progress = SearchProgress::default();
                if cancelled {
                    progress.cancel();
                }
                let report = super::benchmark_command(
                    &BenchmarkOptions {
                        seeds: 8,
                        workers: Some(NonZeroUsize::MIN),
                        items: None,
                        random_start,
                        gpu: GpuOptions::default(),
                    },
                    &progress,
                )
                .unwrap();
                let expected = if cancelled { 0 } else { 8 };
                assert_eq!(progress.tested(), expected);
                assert!(
                    report
                        .lines()
                        .any(|line| line == format!("Seeds tested: {expected}")),
                    "{report}"
                );
            }
        }
    }

    #[test]
    fn cancellation_before_text_search_skips_all_windows() {
        let directory = tempfile::tempdir().unwrap();
        let items = directory.path().join("requirements.json");
        let output = directory.path().join("seeds.txt");
        std::fs::write(&items, r#"{"requirements":[{"kind":"ring"}]}"#).unwrap();
        let progress = SearchProgress::default();
        progress.cancel();

        let statistics = super::search_command(
            &items,
            Some(NonZeroUsize::MIN),
            Some(&output),
            false,
            false,
            GpuOptions::default(),
            &progress,
        )
        .unwrap();

        assert_eq!(statistics.seeds, 0);
        assert_eq!(statistics.matches, 0);
        assert!(std::fs::read(output).unwrap().is_empty());
    }

    #[test]
    fn accepts_random_start_for_searches_exports_and_benchmarks_in_either_order() {
        for arguments in [
            vec!["--random-start", "--items", "requirements.json"],
            vec!["-i", "requirements.json", "--random-start"],
        ] {
            assert_eq!(
                parse_args(arguments.into_iter().map(str::to_owned)),
                Ok(Command::Search {
                    items: PathBuf::from("requirements.json"),
                    workers: None,
                    output: None,
                    json: false,
                    random_start: true,
                    gpu: GpuOptions::default(),
                })
            );
        }
        for (arguments, json) in [
            (
                vec!["--random-start", "-i", "query.json", "-o", "results.txt"],
                false,
            ),
            (
                vec![
                    "-i",
                    "query.json",
                    "--json",
                    "-o",
                    "results.json",
                    "--random-start",
                ],
                true,
            ),
        ] {
            assert!(matches!(
                parse_args(arguments.into_iter().map(str::to_owned)),
                Ok(Command::Search { random_start: true, json: actual, .. }) if actual == json
            ));
        }
        for arguments in [
            vec!["--random-start", "-b", "16", "--workers", "2"],
            vec!["--benchmark", "16", "--workers", "2", "--random-start"],
        ] {
            assert_eq!(
                parse_args(arguments.into_iter().map(str::to_owned)),
                Ok(Command::Benchmark(BenchmarkOptions {
                    seeds: 16,
                    workers: NonZeroUsize::new(2),
                    items: None,
                    random_start: true,
                    gpu: GpuOptions::default(),
                }))
            );
        }
    }

    #[test]
    fn gpu_flags_parse_modes_batches_info_and_reject_conflicts() {
        assert_eq!(parse_args(["--gpu-info".to_owned()]), Ok(Command::GpuInfo));
        assert_eq!(
            parse_args(["--gpu", "-i", "q.json", "--gpu-batch", "32768"].map(str::to_owned)),
            Ok(Command::Search {
                items: PathBuf::from("q.json"),
                workers: None,
                output: None,
                json: false,
                random_start: false,
                gpu: GpuOptions {
                    mode: Some(GpuMode::On),
                    batch_size: Some(32_768),
                },
            })
        );
        assert_eq!(
            parse_args(["-b", "64", "--gpu=vulkan", "--gpu-batch=4096"].map(str::to_owned)),
            Ok(Command::Benchmark(BenchmarkOptions {
                seeds: 64,
                workers: None,
                items: None,
                random_start: false,
                gpu: GpuOptions {
                    mode: Some(GpuMode::Vulkan),
                    batch_size: Some(4_096),
                },
            }))
        );
        assert_eq!(
            parse_args(["-i", "q.json", "--no-gpu"].map(str::to_owned)),
            Ok(Command::Search {
                items: PathBuf::from("q.json"),
                workers: None,
                output: None,
                json: false,
                random_start: false,
                gpu: GpuOptions {
                    mode: Some(GpuMode::Off),
                    batch_size: None,
                },
            })
        );
        assert_eq!(
            parse_args(["-i", "q.json", "--gpu", "metal"].map(str::to_owned)),
            Ok(Command::Search {
                items: PathBuf::from("q.json"),
                workers: None,
                output: None,
                json: false,
                random_start: false,
                gpu: GpuOptions {
                    mode: Some(GpuMode::Metal),
                    batch_size: None,
                },
            })
        );
        assert_eq!(
            parse_args(["-i", "q.json", "--gpu", "dx12"].map(str::to_owned)),
            Ok(Command::Search {
                items: PathBuf::from("q.json"),
                workers: None,
                output: None,
                json: false,
                random_start: false,
                gpu: GpuOptions {
                    mode: Some(GpuMode::Dx12),
                    batch_size: None,
                },
            })
        );
        for bad in [
            vec!["--gpu"],
            vec!["--no-gpu"],
            vec!["--gpu-batch", "4096"],
            vec!["--gpu-info", "--help"],
            vec!["--gpu-info", "-b"],
            vec!["-i", "q.json", "--gpu", "cuda"],
            vec!["-i", "q.json", "--gpu=opencl"],
            vec!["-i", "q.json", "--gpu", "--no-gpu"],
            vec!["-i", "q.json", "--no-gpu", "--no-gpu"],
            vec!["-i", "q.json", "--gpu-batch", "0"],
            vec!["-i", "q.json", "--gpu-batch=999999999"],
            vec!["-i", "q.json", "--gpu-batch"],
            vec!["--daily", "--gpu"],
            vec!["--scout", "ABC-DEF-GHI", "--no-gpu"],
        ] {
            assert!(
                parse_args(bad.iter().map(|value| (*value).to_owned())).is_err(),
                "expected error for {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_or_standalone_random_start() {
        for arguments in [
            vec!["--random-start"],
            vec!["--random-start", "--workers", "2"],
            vec!["--random-start", "--random-start", "-b", "16"],
            vec!["-i", "query.json", "--random-start", "--random-start"],
            vec!["--random-start", "--help"],
        ] {
            assert!(
                parse_args(arguments.iter().map(|value| (*value).to_owned())).is_err(),
                "{arguments:?}"
            );
        }
    }

    #[test]
    fn default_start_is_zero_and_random_starts_vary_between_searches() {
        assert_eq!(search_start(false), DungeonSeed::MIN);
        let starts = (0..16)
            .map(|_| search_start(true))
            .collect::<std::collections::HashSet<_>>();
        assert!(
            starts.len() > 1,
            "random searches must not always use the same start"
        );
    }

    #[test]
    fn search_windows_follow_speed_and_still_cover_every_seed_once() {
        let (fast, slow) = (Duration::from_millis(1), Duration::from_secs(2));
        assert_eq!(next_search_window(4_096, fast), 16_384);
        assert_eq!(next_search_window(4_096, slow), SEARCH_WINDOW_SEEDS);
        assert_eq!(next_search_window(16_384, slow), 4_096);
        assert_eq!(
            next_search_window(MAX_SEARCH_WINDOW_SEEDS, fast),
            MAX_SEARCH_WINDOW_SEEDS
        );
        assert_eq!(next_search_window(8_192, Duration::from_millis(100)), 8_192);

        let start = DungeonSeed::new(TOTAL_SEEDS - 10_000).unwrap();
        let window = std::cell::Cell::new(SEARCH_WINDOW_SEEDS);
        let mut next = start.value();
        let mut covered = 0;
        for range in search_ranges_sized(start, 200_000, || window.get()) {
            assert_eq!(range.start, next);
            next = range.end % TOTAL_SEEDS;
            covered += range.end - range.start;
            window.set(next_search_window(window.get(), fast));
        }
        assert_eq!(covered, 200_000);
    }

    #[test]
    fn consecutive_search_windows_wrap_and_stop_after_the_requested_count() {
        assert_eq!(
            search_ranges(DungeonSeed::MIN, 10, 4)
                .flatten()
                .collect::<Vec<_>>(),
            (0..10).collect::<Vec<_>>()
        );
        let start = DungeonSeed::new(TOTAL_SEEDS - 2).unwrap();
        assert_eq!(
            search_ranges(start, 8, 3).collect::<Vec<_>>(),
            vec![TOTAL_SEEDS - 2..TOTAL_SEEDS, 0..3, 3..6]
        );
        assert_eq!(
            search_ranges(start, 2, TOTAL_SEEDS).collect::<Vec<_>>(),
            vec![TOTAL_SEEDS - 2..TOTAL_SEEDS]
        );
        assert_eq!(
            search_ranges(start, 3, TOTAL_SEEDS)
                .flatten()
                .collect::<Vec<_>>(),
            vec![TOTAL_SEEDS - 2, TOTAL_SEEDS - 1, 0]
        );
    }

    #[test]
    fn full_search_covers_the_seed_space_once_including_seeds_before_the_start() {
        // Inspect interval bounds without generating or enumerating trillions of seeds.
        for start in [
            DungeonSeed::MIN,
            DungeonSeed::new(7).unwrap(),
            DungeonSeed::MAX,
        ] {
            let ranges = search_ranges(start, TOTAL_SEEDS, TOTAL_SEEDS).collect::<Vec<_>>();
            assert_eq!(ranges.first().unwrap().start, start.value());
            assert_eq!(
                ranges
                    .iter()
                    .map(|range| range.end - range.start)
                    .sum::<u64>(),
                TOTAL_SEEDS
            );
            let mut sorted = ranges;
            sorted.sort_unstable_by_key(|range| range.start);
            assert_eq!(sorted.first().unwrap().start, 0);
            assert_eq!(sorted.last().unwrap().end, TOTAL_SEEDS);
            assert!(sorted.windows(2).all(|pair| pair[0].end == pair[1].start));
        }
    }
}
