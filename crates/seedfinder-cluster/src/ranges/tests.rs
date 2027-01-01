use super::{DungeonSeed, Instant, Lease, Outcome, Ranges, SeedRecipe, TOTAL_SEEDS, Value};
use serde_json::json;
use shpd_seedfinder_core::catalog::ItemId;
use std::time::Duration;

fn progress(job: i64, from: u64, to: u64, matches: Value) -> Value {
    let mut report = json!({"type":"progress", "job":job, "from":from, "to":to});
    report["matches"] = matches;
    report
}

fn advance(ranges: &mut Ranges, lease: &Lease, to: u64) -> Lease {
    let report = progress(lease.job, lease.cursor, to, json!([]));
    let now = lease.updated + Duration::from_secs(1);
    let Outcome::Progress {
        lease: updated,
        tested,
        matches,
    } = ranges.commit(&lease.id, &report, now, 1, |_| true)
    else {
        panic!("expected progress");
    };
    assert_eq!(tested, to - lease.cursor);
    assert!(matches.is_empty());
    assert_eq!((updated.job, updated.slot), (lease.job, lease.slot));
    assert_eq!((updated.start, updated.end), (lease.start, lease.end));
    assert_eq!((updated.started, updated.updated), (lease.started, now));
    assert_eq!(updated.cursor, to);
    updated
}

#[test]
fn empty_and_full_rotations_have_unambiguous_checkpoints() {
    let now = Instant::now();
    let mut empty = Ranges::new(42, 0);
    assert!(empty.take("a", 0, 1, now).is_none());
    assert_eq!(empty.prefix(), 0);

    let mut ranges = Ranges::new(42, TOTAL_SEEDS);
    assert!(ranges.take("a", 0, 0, now).is_none());
    let first = ranges.take("a", 0, u64::MAX, now).unwrap();
    let second = ranges.take("b", 0, u64::MAX, now).unwrap();
    assert_eq!((first.start, first.end), (42, TOTAL_SEEDS));
    assert_eq!((second.start, second.end), (0, 42));
    assert!(ranges.take("c", 0, 1, now).is_none());
    assert_eq!(ranges.prefix(), 0);
    advance(&mut ranges, &first, TOTAL_SEEDS);
    assert_eq!(ranges.prefix(), TOTAL_SEEDS - 42);
    advance(&mut ranges, &second, 42);
    assert_eq!(ranges.prefix(), TOTAL_SEEDS);
    assert_eq!(ranges.active().count(), 0);
}

#[test]
fn cancellation_keeps_the_earliest_gap_across_wrap_and_out_of_order_releases() {
    let now = Instant::now();
    let mut ranges = Ranges::new(TOTAL_SEEDS - 3, 15);
    let first = ranges.take("a", 0, 4, now).unwrap();
    let middle = ranges.take("b", 0, 4, now).unwrap();
    let last = ranges.take("b", 1, 4, now).unwrap();
    assert_eq!(first.end, TOTAL_SEEDS);
    assert_eq!((middle.start, middle.end), (0, 4));
    assert_eq!((last.start, last.end), (4, 8));
    let first = advance(&mut ranges, &first, TOTAL_SEEDS - 1);
    advance(&mut ranges, &middle, 1);
    advance(&mut ranges, &last, 7);
    ranges.release(middle.job);
    ranges.release(last.job);
    assert_eq!(ranges.prefix(), 2);
    advance(&mut ranges, &first, first.end);
    assert_eq!(ranges.prefix(), 4);

    let retry = ranges.take("a", 0, 16, now).unwrap();
    assert_eq!((retry.start, retry.end), (7, 8));
    advance(&mut ranges, &retry, retry.end);
    assert_eq!(ranges.prefix(), 4);
    let gap = ranges.take("a", 1, 16, now).unwrap();
    assert_eq!((gap.start, gap.end), (1, 4));
    advance(&mut ranges, &gap, gap.end);
    assert_eq!(ranges.prefix(), 11);
    let rest = ranges.take("a", 2, 16, now).unwrap();
    assert_eq!((rest.start, rest.end), (8, 12));
    advance(&mut ranges, &rest, rest.end);
    assert_eq!(ranges.prefix(), 15);
}

#[test]
fn stale_owners_jobs_and_replays_never_move_the_cursor() {
    let now = Instant::now();
    let mut ranges = Ranges::new(10, 10);
    let original = ranges.take("a", 2, 10, now).unwrap();
    assert!((-9_007_199_254_740_991..0).contains(&original.job));
    let report = progress(original.job, 10, 13, json!([]));
    assert!(matches!(
        ranges.commit("b", &report, now, 1, |_| true),
        Outcome::Stale
    ));
    let failed = json!({"type":"failed", "job":original.job});
    assert!(matches!(
        ranges.commit("b", &failed, now, 1, |_| true),
        Outcome::Stale
    ));
    assert!(matches!(
        ranges.commit("a", &failed, now, 1, |_| true),
        Outcome::Failed
    ));
    assert_eq!(ranges.prefix(), 0);
    advance(&mut ranges, &original, 13);
    assert_eq!(original.cursor, 10);
    assert!(matches!(
        ranges.commit("a", &report, now, 1, |_| true),
        Outcome::Invalid
    ));
    ranges.release(original.job);
    ranges.release(original.job);
    let retry = ranges.take("a", 2, 10, now).unwrap();
    assert_ne!(retry.job, original.job);
    assert_eq!((retry.start, retry.end), (13, 20));
    let old = progress(original.job, 13, 20, json!([]));
    assert!(matches!(
        ranges.commit("a", &old, now, 1, |_| true),
        Outcome::Stale
    ));
    assert_eq!(ranges.prefix(), 3);
    advance(&mut ranges, &retry, 20);
    let done = progress(retry.job, 13, 20, json!([]));
    assert!(matches!(
        ranges.commit("a", &done, now, 1, |_| true),
        Outcome::Stale
    ));
    ranges.release(retry.job);
    assert!(ranges.take("a", 2, 10, now).is_none());

    let mut restarted = Ranges::new(13, 7);
    let fresh = restarted.take("a", 2, 7, now).unwrap();
    assert_ne!(fresh.job, retry.job);
    assert!(matches!(
        restarted.commit("a", &done, now, 1, |_| true),
        Outcome::Stale
    ));
}

#[test]
fn malformed_reports_leave_both_the_checkpoint_and_timeout_unchanged() {
    let now = Instant::now();
    let mut ranges = Ranges::new(5, 15);
    let job = ranges.take("a", 0, 10, now).unwrap().job;
    let seven = json!({"code":"AAA-AAA-AAH", "value":7, "selectedTrinket":null});
    let eight = json!({"code":"AAA-AAA-AAI", "value":8, "selectedTrinket":null});
    let r = |code: &str, value: Value, trinket: Value| json!([{"code": code, "value": value, "selectedTrinket": trinket}]);
    for (key, value) in [
        ("type", json!("unknown")),
        ("from", json!(4)),
        ("from", json!(6)),
        ("from", json!(null)),
        ("to", json!(5)),
        ("to", json!(5.5)),
        ("to", json!(16)),
        ("matches", json!({})),
        ("matches", json!([null])),
        ("matches", json!([seven, seven])),
        ("matches", json!([eight, seven])),
        ("matches", r("AAA-AAA-AAE", json!(4), json!(null))),
        ("matches", r("AAA-AAA-AAK", json!(10), json!(null))),
        ("matches", r("aaa-aaa-aah", json!(7), json!(null))),
        ("matches", r("AAA-AAA-AAH", json!(8), json!(null))),
        ("matches", r("AAA-AAA-AAH", json!(7.1), json!(null))),
        ("matches", json!([{"code":"AAA-AAA-AAH", "value":7}])),
        ("matches", r("AAA-AAA-AAH", json!(7), json!(false))),
        ("matches", r("AAA-AAA-AAH", json!(7), json!("mimic_tooth"))),
        (
            "matches",
            json!([seven, {"code":"AAA-AAA-AAI", "value":8, "selectedTrinket":"bogus"}]),
        ),
    ] {
        let mut report = progress(job, 5, 10, json!([seven]));
        report[key] = value;
        let outcome = ranges.commit("a", &report, now + Duration::from_secs(1), 1, |_| true);
        assert!(matches!(outcome, Outcome::Invalid), "{report}");
        let lease = ranges.active().next().unwrap();
        assert_eq!((lease.cursor, lease.updated), (5, now));
        assert_eq!(ranges.prefix(), 0);
    }
}

#[test]
fn selected_and_null_recipes_survive_and_an_exact_fit_credits_the_whole_report() {
    let now = Instant::now();
    let mut ranges = Ranges::new(0, 10);
    let job = ranges.take("a", 0, 10, now).unwrap().job;
    let rows = json!([
        {"code":"AAA-AAA-AAA", "value":0, "selectedTrinket":"mimic_tooth"},
        {"code":"AAA-AAA-AAH", "value":7, "selectedTrinket":null}
    ]);
    let report = progress(job, 0, 10, rows);
    let Outcome::Progress {
        lease,
        tested,
        matches,
    } = ranges.commit("a", &report, now, 2, |_| true)
    else {
        panic!("expected both recipes");
    };
    assert_eq!((lease.cursor, tested, ranges.prefix()), (10, 10, 10));
    assert_eq!(
        matches,
        [
            SeedRecipe {
                seed: DungeonSeed::MIN,
                trinket: Some(ItemId::MimicTooth)
            },
            SeedRecipe {
                seed: DungeonSeed::new(7).unwrap(),
                trinket: None
            },
        ]
    );
    assert_eq!(ranges.active().count(), 0);
}

#[test]
fn exceeding_the_limit_only_credits_through_the_last_retained_seed() {
    let now = Instant::now();
    let mut ranges = Ranges::new(1, 12);
    let original = ranges.take("a", 0, 12, now).unwrap();
    let partial = advance(&mut ranges, &original, 5);
    let rows = json!([
        {"code":"AAA-AAA-AAH", "value":7, "selectedTrinket":null},
        {"code":"AAA-AAA-AAL", "value":11, "selectedTrinket":null}
    ]);
    let report = progress(original.job, 5, 13, rows);
    for (limit, cursor) in [(0, 5), (1, 8)] {
        let Outcome::Progress {
            lease,
            tested,
            matches,
        } = ranges.commit("a", &report, partial.updated, limit, |_| true)
        else {
            panic!("expected capped progress");
        };
        assert_eq!(matches.len(), limit);
        if let Some(first) = matches.first() {
            assert_eq!(first.seed.value(), 7);
        }
        assert_eq!(tested, cursor - 5);
        assert_eq!(lease.cursor, cursor);
        assert_eq!(ranges.prefix(), cursor - 1);
    }
    ranges.release(original.job);
    let tail = ranges.take("b", 0, 12, now).unwrap();
    assert_eq!((tail.start, tail.end), (8, 13));
}

#[test]
fn reserved_slots_follow_the_first_gap_across_wrap_and_unordered_failures() {
    let now = Instant::now();
    let mut ranges = Ranges::new(TOTAL_SEEDS - 8, 1_280);
    let first = ranges.take("slow", 0, 256, now).unwrap();
    let after_wrap = ranges.take("later", 0, 256, now).unwrap();
    let later = ranges.take("later", 1, 256, now).unwrap();
    let report = progress(later.job, later.cursor, later.end, json!([]));
    assert_eq!(ranges.match_budget(&report, 256), 0);
    assert!(!ranges.can_assign(256));

    ranges.release(first.job);
    ranges.release(later.job);
    assert!(ranges.can_assign(256));
    let retry = ranges.take("healthy", 0, 256, now).unwrap();
    assert_eq!(retry.start, first.start);
    advance(&mut ranges, &retry, retry.end);
    assert_eq!(ranges.match_budget(&report, 256), 8);
    assert!(!ranges.can_assign(248));
    advance(&mut ranges, &after_wrap, 248);
    assert_eq!(ranges.match_budget(&report, 256), 256);
    assert!(ranges.can_assign(1));
}

#[test]
fn next_lease_size_handles_one_seed_remote_lease_without_panicking() {
    let now = Instant::now();
    let mut ranges = Ranges::new(0, 1);
    let lease = ranges.take("p1", 0, 1, now).unwrap();
    assert_eq!(super::next_lease_size(false, false, &lease, now), 8);
    assert_eq!(
        super::next_lease_size(false, false, &lease, now + Duration::from_secs(10)),
        8
    );
    let cloud = ranges.take("p1", 0, 1, now);
    assert!(cloud.is_none());
    let mut big = Ranges::new(0, 10_000);
    let sample = big.take("p1", 0, 1_000, now).unwrap();
    assert_eq!(
        super::next_lease_size(false, true, &sample, now + Duration::from_secs(1)),
        4_000
    );
    assert_eq!(
        super::next_lease_size(false, false, &sample, now + Duration::from_secs(1)),
        2_000
    );
}
