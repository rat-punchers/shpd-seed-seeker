use std::time::Duration;

use shpd_seedfinder_gpu::{
    GpuPreflightPipeline, PIPE_FAST, PIPE_QUESTS_COMPACT, PIPE_QUESTS_DIRECT, PIPE_VAULT,
    require_gpu_env,
};

use super::self_check::{SELF_CHECK_SEEDS, TAIL_READBACK_THRESHOLD, cases_for_pipeline};
use super::tests_mock::{GpuTestGuard, run_session};
use super::*;

#[test]
fn self_check_cases_cover_pipelines_and_target_survival_bands() {
    for bit in [
        PIPE_FAST,
        PIPE_QUESTS_DIRECT,
        PIPE_QUESTS_COMPACT,
        PIPE_VAULT,
    ] {
        let cases = cases_for_pipeline(bit);
        assert!(
            !cases.is_empty(),
            "pipeline bit {bit:#x} has no self-check cases"
        );
        for case in cases {
            let mask = GpuPreflightPipeline::required_pipeline_mask(&case.query);
            assert_ne!(
                mask & bit,
                0,
                "self-check case {} did not require pipeline bit {bit:#x} (mask={mask:#x})",
                case.name
            );
            let mut cpu = Vec::new();
            let _ = case.header().eval_preflight_cpu(&case.query, &mut cpu);
            if case.count == SELF_CHECK_SEEDS {
                let pct =
                    f64::from(u32::try_from(cpu.len()).unwrap()) * 100.0 / f64::from(case.count);
                assert!(
                    (10.0..=50.0).contains(&pct),
                    "self-check case {} kept {} / {} ({pct:.1}%), expected 10..=50%",
                    case.name,
                    cpu.len(),
                    case.count
                );
            } else {
                assert!(
                    cpu.len() > TAIL_READBACK_THRESHOLD,
                    "tail case {} kept only {} survivors (expected > {TAIL_READBACK_THRESHOLD})",
                    case.name,
                    cpu.len()
                );
            }
        }
    }
}

#[test]
fn real_gpu_auto_vs_off_parity_across_filter_families() {
    let _g = GpuTestGuard::acquire(None, Duration::from_secs(30), Duration::from_secs(5), None);
    configure(None, GpuMode::Auto);
    let probed = info();
    if probed.state != GpuState::Idle {
        assert!(
            !require_gpu_env(),
            "SEEDFINDER_REQUIRE_GPU=1 set, but GPU probe returned {probed:?}"
        );
        return;
    }

    // One eligible query per filter family (capped at <= 1,024 seeds per AGENTS.md).
    let queries: &[(&str, &str)] = &[
        (
            "trinket",
            r#"{"requirements":[{"item":"mimic_tooth"},{"item":"eye_of_newt"},{"item":"mossy_clump"}]}"#,
        ),
        (
            "deck",
            r#"{"requirements":[{"item":"ring_haste","max_depth":1},{"item":"ethereal_chains","max_depth":1}]}"#,
        ),
        (
            "feeling",
            r#"{"requirements":[],"floor_requirements":[{"depth":2,"feeling":"secrets"},{"depth":3,"feeling":"secrets"}]}"#,
        ),
        (
            "wandmaker",
            r#"{"wandmaker_quest":"corpse_dust","requirements":[{"item":"mimic_tooth"},{"item":"eye_of_newt"}]}"#,
        ),
        (
            "blacksmith",
            r#"{"require_blacksmith":true,"max_depth":12,"requirements":[{"item":"mimic_tooth"},{"item":"eye_of_newt"}]}"#,
        ),
        (
            "vault",
            r#"{"requirements":[{"item":"ring_haste","upgrade":{"at_least":3},"source":"vault_treasure"}]}"#,
        ),
    ];

    for &(family, query_json) in queries {
        assert!(set_mode(GpuMode::Off));
        let (off_seeds, off_st, off_gpu) = run_session(query_json, 4_096, 1_024);
        assert_eq!(off_st[0], crate::STATE_COMPLETED);
        assert_eq!(off_gpu.state, GpuState::Off);

        assert!(set_mode(GpuMode::Auto));
        let (auto_seeds, auto_st, auto_gpu) = run_session(query_json, 4_096, 1_024);
        assert_eq!(auto_st[0], crate::STATE_COMPLETED);
        assert_ne!(
            auto_gpu.state,
            GpuState::Failed,
            "GPU failed on family {family}: {auto_gpu:?}"
        );
        assert_eq!(
            auto_seeds, off_seeds,
            "auto vs off mismatch for family {family}"
        );
    }
}
