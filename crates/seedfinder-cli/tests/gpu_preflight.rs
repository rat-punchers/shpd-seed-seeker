//! End-to-end CLI tests for Stage-A GPU preflight ergonomics and CPU parity.

use std::fs;
use std::process::Command;

use shpd_seedfinder_core::results_export;

fn cli_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
}

fn hardware_gpu_available() -> bool {
    #[cfg(feature = "gpu")]
    {
        use std::sync::OnceLock;
        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        *AVAILABLE.get_or_init(|| {
            shpd_seedfinder_gpu::GpuContext::try_new()
                .ok()
                .flatten()
                .is_some()
        })
    }
    #[cfg(not(feature = "gpu"))]
    {
        false
    }
}

fn require_gpu_env() -> bool {
    std::env::var("SEEDFINDER_REQUIRE_GPU")
        .is_ok_and(|val| val == "1" || val.eq_ignore_ascii_case("true"))
}

fn parse_benchmark_metric(stdout: &str, prefix: &str) -> u64 {
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("missing `{prefix}` in:\n{stdout}"))
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("invalid integer for `{prefix}` in:\n{stdout}"))
}

#[test]
fn gpu_info_exits_cleanly_and_reports_diagnostics() {
    let out = cli_cmd().arg("--gpu-info").output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "stderr: {stderr}");
    assert!(stdout.contains("GPU preflight diagnostics"), "{stdout}");
    assert!(stdout.contains("GPU feature :"), "{stdout}");
    if hardware_gpu_available() {
        assert!(stdout.contains("Selected    :"), "{stdout}");
        assert!(!stdout.contains("CPU fallback active"), "{stdout}");
    } else if require_gpu_env() {
        panic!("SEEDFINDER_REQUIRE_GPU=1 set, but no hardware GPU was selected:\n{stdout}");
    }
}

#[test]
fn invalid_gpu_flags_exit_with_code_2() {
    for args in [
        &["--gpu", "cuda", "-b", "16"][..],
        &["--gpu-batch", "0", "-b", "16"][..],
        &["--gpu", "--no-gpu", "-b", "16"][..],
        &["--gpu-info", "--benchmark"][..],
    ] {
        let out = cli_cmd().args(args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {args:?}, got {:?}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn plain_query_without_stage_a_filters_runs_on_cpu_cleanly() {
    let out = cli_cmd()
        .args(["--benchmark", "16", "--workers", "1", "--gpu", "auto"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "stderr: {stderr}");
    assert_eq!(parse_benchmark_metric(&stdout, "Seeds tested:"), 16);
    assert!(!stdout.contains("Preflight: GPU"), "{stdout}");
}

#[test]
fn explicit_gpu_mode_fails_closed_when_no_gpu_is_present() {
    if hardware_gpu_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let query = dir.path().join("trinket.json");
    fs::write(
        &query,
        r#"{"max_depth":4,"requirements":[{"item":"mimic_tooth","select_trinket":true}]}"#,
    )
    .unwrap();
    let out = cli_cmd()
        .args(["-i"])
        .arg(&query)
        .args(["-b", "64", "--gpu", "on"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "expected failure without GPU");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("--gpu-info") || stderr.contains("compiled without GPU"),
        "expected actionable error message, got:\n{stderr}"
    );
}

#[cfg(feature = "gpu")]
#[test]
fn auto_mode_still_rejects_an_unknown_backend_name() {
    let dir = tempfile::tempdir().unwrap();
    let query = dir.path().join("trinket.json");
    fs::write(
        &query,
        r#"{"max_depth":4,"requirements":[{"item":"mimic_tooth","select_trinket":true}]}"#,
    )
    .unwrap();
    let out = cli_cmd()
        .env("SEEDFINDER_GPU_BACKEND", "cuda")
        .env_remove("SEEDFINDER_GPU")
        .arg("-i")
        .arg(&query)
        .args(["-b", "16"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "expected an error");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("invalid GPU backend"), "{stderr}");
}

#[test]
fn gpu_and_cpu_benchmarks_have_bit_exact_match_parity_across_filters() {
    let has_gpu = hardware_gpu_available();
    if !has_gpu {
        assert!(
            !require_gpu_env(),
            "SEEDFINDER_REQUIRE_GPU=1 set, but no hardware GPU is available"
        );
        return;
    }

    // Cover every Stage-A filter family: trinket, early deck, feeling,
    // Wandmaker + Blacksmith quests, challenges, and Vault-24 superset.
    let cases = [
        (
            "trinket_deck_feeling",
            r#"{
                "max_depth": 4,
                "floor_requirements": [{"depth": 4, "feeling": "grass"}],
                "requirements": [
                    {"item": "mimic_tooth", "select_trinket": true},
                    {"item": "ring_wealth", "max_depth": 1}
                ]
            }"#,
        ),
        (
            "quests_and_challenges",
            r#"{
                "max_depth": 13,
                "challenges": ["into_darkness", "forbidden_runes"],
                "wandmaker_quest": "rotberry",
                "require_blacksmith": true,
                "requirements": [{"item": "ring_haste", "max_depth": 1}]
            }"#,
        ),
        (
            "vault24_superset",
            r#"{
                "max_depth": 24,
                "requirements": [
                    {"item": "ring_wealth", "max_depth": 1},
                    {"kind": "weapon", "upgrade": 3, "source": "vault_treasure"}
                ]
            }"#,
        ),
    ];

    let dir = tempfile::tempdir().unwrap();
    for (name, json) in cases {
        let query_path = dir.path().join(format!("{name}.json"));
        fs::write(&query_path, json).unwrap();

        let cpu = cli_cmd()
            .args(["-i"])
            .arg(&query_path)
            .args(["-b", "512", "--workers", "2", "--no-gpu"])
            .output()
            .unwrap();
        let cpu_out = String::from_utf8(cpu.stdout).unwrap();
        assert!(
            cpu.status.success(),
            "CPU failed for {name}: {}",
            String::from_utf8_lossy(&cpu.stderr)
        );

        let gpu = cli_cmd()
            .args(["-i"])
            .arg(&query_path)
            .args([
                "-b",
                "512",
                "--workers",
                "2",
                "--gpu",
                "on",
                "--gpu-batch",
                "128",
            ])
            .output()
            .unwrap();
        let gpu_out = String::from_utf8(gpu.stdout).unwrap();
        assert!(
            gpu.status.success(),
            "GPU failed for {name}: {}",
            String::from_utf8_lossy(&gpu.stderr)
        );

        assert!(
            gpu_out.contains("Preflight: GPU"),
            "expected GPU preflight banner for {name}:\n{gpu_out}"
        );
        assert_eq!(
            parse_benchmark_metric(&gpu_out, "Seeds tested:"),
            512,
            "{name} tested count mismatch"
        );
        assert_eq!(
            parse_benchmark_metric(&gpu_out, "Matches:"),
            parse_benchmark_metric(&cpu_out, "Matches:"),
            "{name} match count mismatch!\nCPU:\n{cpu_out}\nGPU:\n{gpu_out}"
        );
    }
}

#[test]
fn gpu_json_export_reaches_exact_parity_on_initial_matches() {
    if !hardware_gpu_available() {
        assert!(
            !require_gpu_env(),
            "SEEDFINDER_REQUIRE_GPU=1 set, but no hardware GPU is available"
        );
        return;
    }

    // Trinket on depth 3 matches ~27% of seeds, reaching the 1024-seed JSON
    // export cap in ~3,800 seeds while exercising multi-batch GPU preflight,
    // parallel CPU wave verification, and exact 1024-match truncation.
    let dir = tempfile::tempdir().unwrap();
    let query_path = dir.path().join("trinket_export.json");
    let cpu_json = dir.path().join("cpu.json");
    let gpu_json = dir.path().join("gpu.json");
    fs::write(
        &query_path,
        r#"{"max_depth":3,"requirements":[{"item":"mimic_tooth","select_trinket":true}]}"#,
    )
    .unwrap();

    // Use 1 CPU worker so streaming CPU export visits seeds in strict ascending
    // order, matching GPU's deterministic sorted-survivor order.
    let cpu = cli_cmd()
        .args(["-i"])
        .arg(&query_path)
        .args(["--workers", "1", "--no-gpu", "--json", "-o"])
        .arg(&cpu_json)
        .output()
        .unwrap();
    assert!(
        cpu.status.success(),
        "CPU export failed: {}",
        String::from_utf8_lossy(&cpu.stderr)
    );

    let gpu = cli_cmd()
        .args(["-i"])
        .arg(&query_path)
        .args([
            "--workers",
            "2",
            "--gpu",
            "on",
            "--gpu-batch",
            "1024",
            "--json",
            "-o",
        ])
        .arg(&gpu_json)
        .output()
        .unwrap();
    let gpu_err = String::from_utf8(gpu.stderr).unwrap();
    assert!(gpu.status.success(), "GPU export failed: {gpu_err}");
    assert!(gpu_err.contains("GPU preflight:"), "{gpu_err}");

    let cpu_doc = results_export::decode(&fs::read_to_string(&cpu_json).unwrap()).unwrap();
    let gpu_doc = results_export::decode(&fs::read_to_string(&gpu_json).unwrap()).unwrap();
    assert_eq!(cpu_doc.seeds.len(), 1024);
    assert_eq!(
        gpu_doc.seeds, cpu_doc.seeds,
        "GPU JSON export seeds diverged from CPU!"
    );
}
