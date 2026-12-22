//! Empirical benchmark and 100% bit-exact parity verifier for raw seed generation.

#![allow(clippy::cast_precision_loss)]

#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::hint::black_box;
use std::time::Instant;

use shpd_seedfinder_core::{
    auto_trinkets,
    challenges::Challenges,
    feasibility::QueryPlan,
    flat_engine::{
        BATCH_K, FlatFloorError, Tier1Pool, generate_batch_flat, generate_batch_flat_out,
    },
    json_query,
    level_map::{generate_level_map, generate_level_map_in_branch},
    main_world::{CanonicalMainWorldGenerator, generate_main_world, generate_main_world_gated},
    model::WorldItem,
    quests::QuestSummary,
    search::FloorGate,
    seed::DungeonSeed,
};

struct NoVaultGate;

impl FloorGate for NoVaultGate {
    fn continue_after_floor(&self, _: u8, _: &[WorldItem], _: &QuestSummary) -> bool {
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
    let (mut h24, mut h19) = (DefaultHasher::new(), DefaultHasher::new());
    let (mut ht2, mut hv) = (DefaultHasher::new(), DefaultHasher::new());
    let mut rec = |tag: &str, s: u64, d: u64, h: &mut DefaultHasher| {
        d.hash(h);
        lines.push(format!("{tag}:{s}:{d:016x}"));
    };
    for s in 0..t1_seeds {
        let seed = DungeonSeed::new(s).expect("seed in range");
        let w24 = generate_main_world(seed, 24).expect("full24");
        rec("full24_t1", s, hash_debug(&w24), &mut h24);
        let w19 = generate_main_world_gated(seed, 19, &NoVaultGate)
            .expect("19")
            .expect("open");
        rec("full19nv_t1", s, hash_debug(&w19), &mut h19);
        if s < t2_seeds {
            let m = generate_level_map(seed, 24, Challenges::NONE, None).expect("t2 map24");
            rec("full24_t2", s, hash_debug(&m), &mut ht2);
        }
        if s < vault_seeds {
            if let Some(imp) = w24.quests.imp {
                let vm = generate_level_map_in_branch(seed, imp.depth, 1, Challenges::NONE, None)
                    .expect("t2 vault map");
                rec("vault_t2", s, hash_debug(&vm), &mut hv);
            }
        }
    }
    println!(
        "DIGESTS full24_t1({t1_seeds})={:016x} full19nv_t1({t1_seeds})={:016x} full24_t2({t2_seeds})={:016x} vault_t2({vault_seeds})={:016x}",
        h24.finish(),
        h19.finish(),
        ht2.finish(),
        hv.finish(),
    );
    lines
}

fn run_verify(args: &[String]) {
    let (mut write_path, mut check_path, mut i) = (None, None, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--write" => write_path = Some(&args[i + 1]),
            "--check" => check_path = Some(&args[i + 1]),
            other => panic!("unknown verify arg: {other}"),
        }
        i += 2;
    }
    let t0 = Instant::now();
    let lines = compute_reference_lines(1024, 256, 64);
    println!("verify computed in {:.2}s", t0.elapsed().as_secs_f64());
    if let Some(path) = write_path {
        fs::write(path, lines.join("\n")).expect("write reference file");
        println!("wrote {} lines to {path}", lines.len());
    }
    if let Some(path) = check_path {
        let expected_text = fs::read_to_string(path).expect("read reference file");
        let expected: Vec<&str> = expected_text.lines().collect();
        assert_eq!(expected.len(), lines.len(), "line count mismatch");
        let mut mismatches = 0usize;
        for (exp, act) in expected.iter().zip(&lines) {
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

fn bench_range<F: Fn(u64, u64) -> usize + Sync>(
    name: &str,
    threads: usize,
    n: u64,
    runs: usize,
    off: u64,
    work_range: F,
) {
    black_box(work_range(off, (threads as u64) * 8));
    let (mut rates, mut us) = (Vec::with_capacity(runs), Vec::with_capacity(runs));
    for r in 0..runs {
        let base = off + (r as u64 + 1) * 100_000;
        let t0 = Instant::now();
        let total = if threads == 1 {
            work_range(base, n)
        } else {
            let (chunk, rem, f) = (n / threads as u64, n % threads as u64, &work_range);
            std::thread::scope(|s| {
                let mut start = 0u64;
                let hs: Vec<_> = (0..threads)
                    .map(|t| {
                        let cnt = chunk + u64::from((t as u64) < rem);
                        let s0 = base + start;
                        start += cnt;
                        s.spawn(move || f(s0, cnt))
                    })
                    .collect();
                hs.into_iter()
                    .fold(0usize, |a, h| a.wrapping_add(h.join().unwrap()))
            })
        };
        let dt = t0.elapsed().as_secs_f64();
        black_box(total);
        rates.push(n as f64 / dt);
        us.push(dt * 1e6 / n as f64);
    }
    let (mut sr, mut su) = (rates.clone(), us);
    sr.sort_by(f64::total_cmp);
    su.sort_by(f64::total_cmp);
    let runs_str: Vec<String> = rates.iter().map(|r| format!("{r:.1}")).collect();
    println!(
        "BENCH {name:<18} {threads}T  median={:8.1} s/s  ({:7.1} us/seed)  runs=[{}]",
        sr[runs / 2],
        su[runs / 2],
        runs_str.join(", ")
    );
}

fn bench_seed<F: Fn(DungeonSeed) -> usize + Sync>(
    name: &str,
    th: usize,
    n: u64,
    runs: usize,
    off: u64,
    work: F,
) {
    bench_range(name, th, n, runs, off, |s0, count| {
        (0..count).fold(0usize, |a, i| {
            a.wrapping_add(work(DungeonSeed::new(s0 + i).unwrap()))
        })
    });
}

fn parse_runs_scale(args: &[String]) -> (usize, u64) {
    let (mut runs, mut scale, mut i) = (3usize, 1u64, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--runs" => runs = args[i + 1].parse().expect("runs"),
            "--scale" => scale = args[i + 1].parse().expect("scale"),
            other => panic!("unknown bench arg: {other}"),
        }
        i += 2;
    }
    (runs, scale)
}

fn run_bench(args: &[String]) {
    let (runs, scale) = parse_runs_scale(args);
    let full24 = |s| {
        let w = generate_main_world(s, 24).expect("full24");
        w.items.len() ^ w.feelings.len()
    };
    let full19 = |s| {
        let w = generate_main_world_gated(s, 19, &NoVaultGate)
            .expect("19")
            .expect("open");
        w.items.len() ^ w.feelings.len()
    };
    bench_seed("full24", 1, 1000 * scale, runs, 10_000, full24);
    bench_seed("full24", 8, 8000 * scale, runs, 20_000, full24);
    bench_seed("full19_novault", 1, 1500 * scale, runs, 30_000, full19);
    bench_seed("full19_novault", 8, 12_000 * scale, runs, 40_000, full19);
}

fn run_batch32(args: &[String]) {
    let (runs, scale) = parse_runs_scale(args);
    let specs: &[(&str, usize, u64, u64, u8, bool, bool)] = &[
        ("batch32_full24_out", 1, 1024, 10_000, 24, true, false),
        ("batch32_full24_out", 8, 8192, 20_000, 24, true, false),
        ("batch32_full24", 1, 1024, 10_000, 24, true, true),
        ("batch32_full24", 8, 8192, 20_000, 24, true, true),
        ("batch32_19nv_out", 1, 1536, 30_000, 19, false, false),
        ("batch32_19nv_out", 8, 12_288, 40_000, 19, false, false),
    ];
    let ch = Challenges::NONE;
    for &(name, th, n, off, d, v, mat) in specs {
        bench_range(name, th, n * scale, runs, off, move |s0, count| {
            let mut pool = Tier1Pool::new();
            let mut seeds = [DungeonSeed::new(0).unwrap(); BATCH_K];
            let mut outs = vec![Err(FlatFloorError::InvalidDepth(0)); BATCH_K];
            let (mut acc, mut done) = (0usize, 0u64);
            while done < count {
                let k = usize::try_from((count - done).min(BATCH_K as u64)).unwrap();
                for (i, slot) in seeds[..k].iter_mut().enumerate() {
                    *slot = DungeonSeed::new(s0 + done + i as u64).unwrap();
                }
                if mat {
                    for r in generate_batch_flat(&seeds[..k], d, ch, None, v, &mut pool) {
                        let w = r.expect("batch32");
                        acc = acc.wrapping_add(w.items.len() ^ w.feelings.len());
                    }
                } else {
                    generate_batch_flat_out(&seeds[..k], d, ch, None, v, &mut pool, &mut outs[..k]);
                    for r in &outs[..k] {
                        let o = r.as_ref().expect("batch32_out");
                        acc = acc.wrapping_add(
                            o.item_count as usize ^ o.artifact_dropped_count as usize,
                        );
                    }
                }
                done += k as u64;
            }
            acc
        });
    }
}

fn run_vault_preflight_bench(runs: usize) {
    let cases = [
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
    let wgen = CanonicalMainWorldGenerator;
    for (name, doc) in cases {
        let query = json_query::decode(doc).expect("query");
        let plan = QueryPlan::analyze(&query);
        bench_seed(name, 1, 1024, runs, 50_000, |s| {
            usize::from(auto_trinkets::search_batch(&wgen, &query, &plan, &[s])[0].is_some())
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("verify") => run_verify(&args[1..]),
        Some("bench") => run_bench(&args[1..]),
        Some("batch32") => run_batch32(&args[1..]),
        Some("vault-preflight") => run_vault_preflight_bench(3),
        _ => panic!(
            "usage: raw_seed_bench <verify [--write|--check PATH] | bench [--runs N] [--scale K] | batch32 [--runs N] [--scale K] | vault-preflight>"
        ),
    }
}
