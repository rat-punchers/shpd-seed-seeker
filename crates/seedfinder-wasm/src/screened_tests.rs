//! Unit tests for [`SearchSession::advance_screened`].

#![allow(clippy::cast_precision_loss)]

use serde_json::Value;
use shpd_seedfinder_core::feasibility::QueryPlan;
use shpd_seedfinder_core::flat_abi::{FlatSeedBatchHeader, U64LoHi};
use shpd_seedfinder_core::json_query;
use shpd_seedfinder_core::search::FloorGate as _;

use super::{MAX_RESULTS, SearchSession};

fn parse(json: &str) -> Value {
    serde_json::from_str(json).expect("valid AdvanceOutput JSON")
}

fn match_values(out: &Value) -> Vec<u64> {
    out["matches"]
        .as_array()
        .expect("matches array")
        .iter()
        .map(|entry| entry["value"].as_u64().expect("seed value"))
        .collect()
}

fn screen_cpu(query_json: &str, start: u64, count: u32) -> Vec<u32> {
    let query = json_query::decode(query_json).expect("valid query");
    let plan = QueryPlan::analyze(&query);
    let compiled = plan.compile_flat_preflight();
    let header = FlatSeedBatchHeader {
        start_seed: U64LoHi::from_u64(start),
        count,
        max_depth: u32::from(plan.generation_depth()),
        challenges: u32::from(query.challenges.bits()),
        flags: u32::from(plan.wants_vault_treasure()),
        ..FlatSeedBatchHeader::default()
    };
    let mut survivors = Vec::new();
    let _ = header.eval_preflight_cpu(&compiled, &mut survivors);
    survivors
}

#[test]
fn advance_screened_matches_advance_across_non_aligned_windows() {
    let query_json = r#"{
        "max_depth": 9,
        "requirements": [
            {"item": "mimic_tooth"},
            {"item": "wand_fireblast", "upgrade": {"at_least": 1}}
        ]
    }"#;
    let total = 512_u64;

    let mut plain = SearchSession::new_impl(query_json, 0.0, total as f64).unwrap();
    let mut plain_matches = Vec::new();
    loop {
        let out = parse(&plain.advance(97));
        plain_matches.extend(match_values(&out));
        if out["state"] == "completed" {
            assert_eq!(out["tested"], total);
            break;
        }
    }
    assert!(!plain_matches.is_empty());

    let mut screened = SearchSession::new_impl(query_json, 0.0, total as f64).unwrap();
    let mut screened_matches = Vec::new();
    let mut cursor = 0_u64;
    for window in [1_u32, 7, 50, 113, 300, 100] {
        if cursor >= total {
            break;
        }
        let step = u64::from(window).min(total - cursor);
        let offsets = screen_cpu(query_json, cursor, u32::try_from(step).unwrap());
        let out = parse(&screened.advance_screened(&offsets, window));
        screened_matches.extend(match_values(&out));
        cursor += step;
        assert_eq!(out["tested"], cursor);
        assert_eq!(
            out["state"],
            if cursor == total {
                "completed"
            } else {
                "running"
            }
        );
    }
    assert_eq!(screened_matches, plain_matches);
    assert_eq!(screened.cursor, total);
}

#[test]
fn empty_offsets_advances_cursor_and_clamps_to_end() {
    let query_json = r#"{"max_depth": 4, "requirements": [{"item": "mimic_tooth"}]}"#;
    let mut session = SearchSession::new_impl(query_json, 100.0, 250.0).unwrap();

    let first = parse(&session.advance_screened(&[], 60));
    assert_eq!(first["state"], "running");
    assert_eq!(first["tested"], 60);
    assert!(match_values(&first).is_empty());
    assert_eq!(session.cursor, 160);

    let zero = parse(&session.advance_screened(&[], 0));
    assert_eq!(zero["state"], "running");
    assert_eq!(zero["tested"], 60);
    assert_eq!(session.cursor, 160);

    // Asking for more than remaining clamps cleanly to end_seed_exclusive.
    let tail = parse(&session.advance_screened(&[], 500));
    assert_eq!(tail["state"], "completed");
    assert_eq!(tail["tested"], 150);
    assert!(match_values(&tail).is_empty());
    assert_eq!(session.cursor, 250);

    // Calling again after completion is a no-op.
    let after = parse(&session.advance_screened(&[0, 1], 10));
    assert_eq!(after["state"], "completed");
    assert_eq!(after["tested"], 150);
    assert!(match_values(&after).is_empty());
    assert_eq!(session.cursor, 250);
}

#[test]
fn mid_window_result_cap_stops_tested_and_cursor_at_exact_match_seed() {
    let query_json = r#"{"max_depth": 4, "requirements": [{"item": "mimic_tooth"}]}"#;
    let base = 10_u64;
    let window = 120_u32;

    // Reference plain session with 2 result slots left.
    let mut plain = SearchSession::new_impl(query_json, base as f64, (base + 500) as f64).unwrap();
    plain.accepted = MAX_RESULTS - 2;
    let plain_out = parse(&plain.advance(window));
    assert_eq!(plain_out["state"], "completed");
    let plain_hits = match_values(&plain_out);
    assert_eq!(plain_hits.len(), 2);
    let expected_tested = (plain_hits[1] - base) + 1;
    assert_eq!(plain_out["tested"], expected_tested);
    assert!(expected_tested < u64::from(window));

    // Screened session with the exact same 2 result slots left.
    let offsets = screen_cpu(query_json, base, window);
    assert!(offsets.len() > 2, "window must hold >2 surviving seeds");
    let mut screened =
        SearchSession::new_impl(query_json, base as f64, (base + 500) as f64).unwrap();
    screened.accepted = MAX_RESULTS - 2;
    let screened_out = parse(&screened.advance_screened(&offsets, window));

    assert_eq!(screened_out["state"], "completed");
    assert_eq!(match_values(&screened_out), plain_hits);
    assert_eq!(screened_out["tested"], expected_tested);
    assert_eq!(screened.cursor, base + expected_tested);
    assert_eq!(screened.cursor, plain.cursor);

    // Further calls after hitting the cap must not advance cursor or tested.
    let after_screened = parse(&screened.advance_screened(&[0, 1], 50));
    assert_eq!(after_screened["state"], "completed");
    assert_eq!(after_screened["tested"], expected_tested);
    assert!(match_values(&after_screened).is_empty());
    let after_plain = parse(&screened.advance(50));
    assert_eq!(after_plain["state"], "completed");
    assert_eq!(after_plain["tested"], expected_tested);
}

#[test]
fn interleaved_advance_and_advance_screened_preserve_cursor_and_resume_parity() {
    let query_json = r#"{
        "max_depth": 6,
        "requirements": [
            {"item": "mimic_tooth"},
            {"kind": "ring", "upgrade": {"at_least": 1}}
        ]
    }"#;
    let start = 50_u64;
    let end = 450_u64;

    let mut plain = SearchSession::new_impl(query_json, start as f64, end as f64).unwrap();
    let plain_out = parse(&plain.advance(400));
    assert_eq!(plain_out["state"], "completed");
    assert_eq!(plain_out["tested"], 400);
    let expected = match_values(&plain_out);
    assert!(!expected.is_empty());

    // Simulate scan worker: plain advance while waiting, rebase GPU offsets,
    // advance_screened in two split chunks, then plain advance to end.
    let mut mixed = SearchSession::new_impl(query_json, start as f64, end as f64).unwrap();
    let mut got = Vec::new();

    let s1 = parse(&mixed.advance(43));
    got.extend(match_values(&s1));
    assert_eq!(mixed.cursor, start + 43);

    // GPU screened 200 seeds starting at `start + 43`; split into 90 + 110.
    let full_gpu = screen_cpu(query_json, start + 43, 200);
    let first_half: Vec<u32> = full_gpu.iter().copied().filter(|&o| o < 90).collect();
    let second_half: Vec<u32> = full_gpu
        .iter()
        .copied()
        .filter(|&o| o >= 90)
        .map(|o| o - 90)
        .collect();

    let s2 = parse(&mixed.advance_screened(&first_half, 90));
    got.extend(match_values(&s2));
    assert_eq!(mixed.cursor, start + 133);
    assert_eq!(s2["tested"], 133);

    let s3 = parse(&mixed.advance_screened(&second_half, 110));
    got.extend(match_values(&s3));
    assert_eq!(mixed.cursor, start + 243);
    assert_eq!(s3["tested"], 243);

    let s4 = parse(&mixed.advance(1000));
    got.extend(match_values(&s4));
    assert_eq!(s4["state"], "completed");
    assert_eq!(s4["tested"], 400);
    assert_eq!(mixed.cursor, end);
    assert_eq!(got, expected);
}

#[test]
fn large_offset_batch_and_out_of_range_offsets_and_unsatisfiable_query() {
    // > SEARCH_BATCH_SIZE (256) offsets in one call.
    let query_json = r#"{"max_depth": 4, "requirements": [{"item": "mimic_tooth"}]}"#;
    let all_offsets: Vec<u32> = (0..320_u32).collect();
    let mut plain = SearchSession::new_impl(query_json, 0.0, 300.0).unwrap();
    let plain_out = parse(&plain.advance(300));

    // Include offsets >= window (300..320) to confirm they are safely ignored.
    let mut screened = SearchSession::new_impl(query_json, 0.0, 300.0).unwrap();
    let screened_out = parse(&screened.advance_screened(&all_offsets, 350));
    assert_eq!(screened_out["state"], "completed");
    assert_eq!(screened_out["tested"], 300);
    assert_eq!(match_values(&screened_out), match_values(&plain_out));

    // Unsatisfiable query completes immediately with tested == 0.
    let impossible =
        r#"{"requirements":[{"kind":"ring","upgrade":4,"uncursed":true}],"max_depth":16}"#;
    let mut unsat = SearchSession::new_impl(impossible, 0.0, 100.0).unwrap();
    let out = parse(&unsat.advance_screened(&[0, 1, 2], 50));
    assert_eq!(out["state"], "completed");
    assert_eq!(out["tested"], 0);
    assert!(match_values(&out).is_empty());
}
