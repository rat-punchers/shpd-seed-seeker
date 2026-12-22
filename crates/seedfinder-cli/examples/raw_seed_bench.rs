//! Empirical benchmark and 100% bit-exact parity verifier for raw seed generation.

#![allow(clippy::cast_precision_loss)]

#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::hint::black_box;
use std::time::Instant;

use shpd_seedfinder_core::auto_trinkets;
use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::level_map::{generate_level_map, generate_level_map_in_branch};
use shpd_seedfinder_core::main_world::{
    CanonicalMainWorldGenerator, generate_main_world, generate_main_world_gated,
};
use shpd_seedfinder_core::model::WorldItem;
use shpd_seedfinder_core::quests::QuestSummary;
use shpd_seedfinder_core::search::FloorGate;
use shpd_seedfinder_core::seed::DungeonSeed;

struct NoVaultGate;

impl FloorGate for NoVaultGate {
    fn continue_after_floor(
        &self,
        _depth: u8,
        _items: &[WorldItem],
        _quests: &QuestSummary,
    ) -> bool {
        true
    }

    fn wants_vault_treasure(&self) -> bool {
        false
    }
}

fn hash_debug<T: std::fmt::Debug>(value: &T) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{value:?}").hash(&mut h);
    h.finish()
}

fn compute_reference_lines(t1_seeds: u64, t2_seeds: u64, vault_seeds: u64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut h_full24 = DefaultHasher::new();
    let mut h_full19nv = DefaultHasher::new();
    let mut h_t2 = DefaultHasher::new();
    let mut h_vault = DefaultHasher::new();

    for s in 0..t1_seeds {
        let seed = DungeonSeed::new(s).expect("seed in range");
        let w24 = generate_main_world(seed, 24).expect("full24");
        let d24 = hash_debug(&w24);
        d24.hash(&mut h_full24);
        lines.push(format!("full24_t1:{s}:{d24:016x}"));

        let w19 = generate_main_world_gated(seed, 19, &NoVaultGate)
            .expect("full19_novault")
            .expect("open gate");
        let d19 = hash_debug(&w19);
        d19.hash(&mut h_full19nv);
        lines.push(format!("full19nv_t1:{s}:{d19:016x}"));

        if s < t2_seeds {
            let map24 = generate_level_map(seed, 24, Challenges::NONE, None).expect("t2 map24");
            let dt2 = hash_debug(&map24);
            dt2.hash(&mut h_t2);
            lines.push(format!("full24_t2:{s}:{dt2:016x}"));
        }
        if s < vault_seeds {
            if let Some(imp) = w24.quests.imp {
                let vmap = generate_level_map_in_branch(seed, imp.depth, 1, Challenges::NONE, None)
                    .expect("t2 vault map");
                let dv = hash_debug(&vmap);
                dv.hash(&mut h_vault);
                lines.push(format!("vault_t2:{s}:{dv:016x}"));
            }
        }
    }

    println!(
        "DIGESTS full24_t1({t1_seeds})={:016x} full19nv_t1({t1_seeds})={:016x} full24_t2({t2_seeds})={:016x} vault_t2({vault_seeds})={:016x}",
        h_full24.finish(),
        h_full19nv.finish(),
        h_t2.finish(),
        h_vault.finish(),
    );
    lines
}

fn run_verify(args: &[String]) {
    let mut write_path: Option<String> = None;
    let mut check_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--write" => {
                i += 1;
                write_path = Some(args[i].clone());
            }
            "--check" => {
                i += 1;
                check_path = Some(args[i].clone());
            }
            other => panic!("unknown verify arg: {other}"),
        }
        i += 1;
    }

    let t0 = Instant::now();
    let lines = compute_reference_lines(1024, 256, 64);
    println!("verify computed in {:.2}s", t0.elapsed().as_secs_f64());

    if let Some(path) = write_path {
        fs::write(&path, lines.join("\n")).expect("write reference file");
        println!("wrote {} lines to {path}", lines.len());
    }
    if let Some(path) = check_path {
        let expected_text = fs::read_to_string(&path).expect("read reference file");
        let expected: Vec<&str> = expected_text.lines().collect();
        assert_eq!(expected.len(), lines.len(), "line count mismatch");
        let mut mismatches = 0usize;
        for (exp, act) in expected.iter().zip(lines.iter()) {
            if exp != act {
                if mismatches < 10 {
                    eprintln!("MISMATCH: expected {exp}, got {act}");
                }
                mismatches += 1;
            }
        }
        assert_eq!(mismatches, 0, "found {mismatches} bit-exact mismatches!");
        println!("VERIFY PASS: 0 mismatches across {} checks", lines.len());
    }
}

fn bench_workload<F: Fn(DungeonSeed) -> usize + Sync>(
    name: &str,
    threads: usize,
    seeds_per_run: u64,
    runs: usize,
    seed_offset: u64,
    work: F,
) {
    // Warmup
    let warmup_n = (threads as u64) * 8;
    for s in 0..warmup_n {
        let seed = DungeonSeed::new(seed_offset + s).expect("seed");
        black_box(work(seed));
    }

    let mut rates = Vec::with_capacity(runs);
    let mut us_per_seed = Vec::with_capacity(runs);
    for r in 0..runs {
        let base = seed_offset + (r as u64 + 1) * 100_000;
        let t0 = Instant::now();
        let total: usize = if threads == 1 {
            let mut acc = 0usize;
            for i in 0..seeds_per_run {
                let seed = DungeonSeed::new(base + i).expect("seed");
                acc = acc.wrapping_add(work(seed));
            }
            acc
        } else {
            let chunk = seeds_per_run / threads as u64;
            let rem = seeds_per_run % threads as u64;
            let f_ref = &work;
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(threads);
                let mut start = 0u64;
                for t in 0..threads {
                    let count = chunk + u64::from((t as u64) < rem);
                    let s0 = base + start;
                    start += count;
                    handles.push(scope.spawn(move || {
                        let mut acc = 0usize;
                        for i in 0..count {
                            let seed = DungeonSeed::new(s0 + i).expect("seed");
                            acc = acc.wrapping_add(f_ref(seed));
                        }
                        acc
                    }));
                }
                handles
                    .into_iter()
                    .map(|h| h.join().expect("worker"))
                    .fold(0usize, usize::wrapping_add)
            })
        };
        let dt = t0.elapsed().as_secs_f64();
        black_box(total);
        rates.push(seeds_per_run as f64 / dt);
        us_per_seed.push(dt * 1e6 / seeds_per_run as f64);
    }

    let mut sorted_rates = rates.clone();
    sorted_rates.sort_by(f64::total_cmp);
    let mut sorted_us = us_per_seed.clone();
    sorted_us.sort_by(f64::total_cmp);
    let med_rate = sorted_rates[runs / 2];
    let med_us = sorted_us[runs / 2];
    let all_str: Vec<String> = rates.iter().map(|r| format!("{r:.1}")).collect();
    println!(
        "BENCH {name:<18} {threads}T  median={med_rate:8.1} s/s  ({med_us:7.1} us/seed)  runs=[{}]",
        all_str.join(", ")
    );
}

fn run_bench(args: &[String]) {
    let mut runs = 3usize;
    let mut scale = 1u64;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--runs" => {
                i += 1;
                runs = args[i].parse().expect("runs");
            }
            "--scale" => {
                i += 1;
                scale = args[i].parse().expect("scale");
            }
            other => panic!("unknown bench arg: {other}"),
        }
        i += 1;
    }

    bench_workload("full24", 1, 1000 * scale, runs, 10_000, |seed| {
        let w = generate_main_world(seed, 24).expect("full24");
        w.items.len() ^ w.feelings.len()
    });
    bench_workload("full24", 8, 8000 * scale, runs, 20_000, |seed| {
        let w = generate_main_world(seed, 24).expect("full24");
        w.items.len() ^ w.feelings.len()
    });
    bench_workload("full19_novault", 1, 1500 * scale, runs, 30_000, |seed| {
        let w = generate_main_world_gated(seed, 19, &NoVaultGate)
            .expect("full19nv")
            .expect("open");
        w.items.len() ^ w.feelings.len()
    });
    bench_workload("full19_novault", 8, 12_000 * scale, runs, 40_000, |seed| {
        let w = generate_main_world_gated(seed, 19, &NoVaultGate)
            .expect("full19nv")
            .expect("open");
        w.items.len() ^ w.feelings.len()
    });
}

fn run_vault_preflight_bench(runs: usize) {
    let cases: &[(&str, &str)] = &[
        (
            "vault_ring_haste_p3",
            r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"ring_haste","upgrade":3,"source":"vault_treasure"}]}"#,
        ),
        (
            "vault_greataxe_p3",
            r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"greataxe","upgrade":3,"source":"vault_treasure"}]}"#,
        ),
        (
            "vault_plate_p3_thorns",
            r#"{"max_depth":19,"auto_apply_trinket":false,"requirements":[{"item":"plate_armor","upgrade":3,"effect":["Thorns"],"source":"vault_treasure"}]}"#,
        ),
    ];
    let generator = CanonicalMainWorldGenerator;
    for &(name, doc) in cases {
        let query = json_query::decode(doc).expect("query");
        let plan = QueryPlan::analyze(&query);
        bench_workload(name, 1, 1024, runs, 50_000, |seed| {
            let out = auto_trinkets::search_batch(&generator, &query, &plan, &[seed]);
            usize::from(out[0].is_some())
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("verify") => run_verify(&args[1..]),
        Some("bench") => run_bench(&args[1..]),
        Some("vault-preflight") => run_vault_preflight_bench(3),
        _ => panic!(
            "usage: raw_seed_bench <verify [--write|--check PATH] | bench [--runs N] [--scale K] | vault-preflight>"
        ),
    }
}
