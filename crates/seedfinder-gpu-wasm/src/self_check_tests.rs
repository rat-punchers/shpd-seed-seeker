//! Unit and native-GPU parity tests for the fixed Stage-A self-check suite.

use shpd_seedfinder_core::flat_abi::FlatPreflightQuery as Q;

use super::{
    PipelineCheck, SELF_CHECK_SEEDS, TAIL_CHECK_SEEDS, cases_for, eval_case_cpu, required_checks,
};

#[test]
fn reference_queries_hit_target_survival_bands() {
    for check in [
        PipelineCheck::Fast,
        PipelineCheck::QuestsDirect,
        PipelineCheck::QuestsCompact,
        PipelineCheck::Vault,
    ] {
        for case in cases_for(check) {
            assert_eq!(case.header.count, SELF_CHECK_SEEDS, "{}", case.name);
            let surv = eval_case_cpu(&case);
            let surv_u32 = u32::try_from(surv.len()).expect("survivors fit in u32");
            let pct = f64::from(surv_u32) * 100.0 / f64::from(SELF_CHECK_SEEDS);
            assert!(
                (10.0..=50.0).contains(&pct),
                "{}: expected 10..=50% survival, got {:.2}% ({}/{})",
                case.name,
                pct,
                surv.len(),
                SELF_CHECK_SEEDS
            );
        }
    }

    let tail = cases_for(PipelineCheck::TailReadback);
    assert_eq!(tail.len(), 1);
    assert_eq!(tail[0].header.count, TAIL_CHECK_SEEDS);
    let tail_surv = eval_case_cpu(&tail[0]);
    assert!(
        tail_surv.len() > 4_095 && tail_surv.len() < TAIL_CHECK_SEEDS as usize,
        "tail check must exceed 4,095 survivors and stay below count, got {}",
        tail_surv.len()
    );
}

#[test]
fn required_checks_match_dispatch_plan_routing() {
    let fast = Q {
        flags: Q::FLAG_CHECK_TRINKETS,
        ..Q::default()
    };
    assert_eq!(
        required_checks(&fast),
        vec![PipelineCheck::TailReadback, PipelineCheck::Fast]
    );

    let quests = Q {
        flags: Q::FLAG_CHECK_WANDMAKER,
        ..Q::default()
    };
    assert_eq!(
        required_checks(&quests),
        vec![PipelineCheck::TailReadback, PipelineCheck::QuestsDirect]
    );

    let combined_vault = Q {
        flags: Q::FLAG_CHECK_TRINKETS
            | Q::FLAG_CHECK_VAULT_SUPERSET
            | Q::FLAG_TRINKET_SELECTED_KNOWN,
        ..Q::default()
    };
    assert_eq!(
        required_checks(&combined_vault),
        vec![
            PipelineCheck::TailReadback,
            PipelineCheck::Fast,
            PipelineCheck::QuestsCompact,
            PipelineCheck::Vault,
        ]
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_gpu_passes_all_self_check_cases() {
    let Ok(Some(ctx)) = shpd_seedfinder_gpu::GpuContext::try_new() else {
        return;
    };
    let pipe = shpd_seedfinder_gpu::GpuPreflightPipeline::new(&ctx, &ctx.luts).unwrap();
    for check in [
        PipelineCheck::Fast,
        PipelineCheck::TailReadback,
        PipelineCheck::QuestsDirect,
        PipelineCheck::QuestsCompact,
        PipelineCheck::Vault,
    ] {
        for case in cases_for(check) {
            let cpu = eval_case_cpu(&case);
            let gpu = pipe
                .run_preflight_batch_with_options(&ctx, &case.header, &case.query, false)
                .unwrap();
            assert_eq!(gpu.survivors, cpu, "mismatch on {}", case.name);
        }
    }
}
