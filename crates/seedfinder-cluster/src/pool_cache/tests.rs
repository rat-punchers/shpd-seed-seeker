use super::{MAX_CACHE_BYTES, MAX_CACHED_QUERIES, QueryCache, ServerEvent, Work, valid_job_id};
use crate::pool_scan::MAX_POOL_PACKET_SEEDS;
use crate::wire::MAX_QUERY_JSON_BYTES;
use shpd_seedfinder_core::seed::TOTAL_SEEDS;

#[test]
fn query_cache_evicts_oldest_without_dropping_active_job() {
    let mut cache = QueryCache::new(3);
    cache.insert("j1".into(), "q1".into(), None);
    cache.insert("j2".into(), "q2".into(), None);
    cache.insert("j3".into(), "q3".into(), None);
    // Protect j1 (oldest) while inserting j4: j2 must be evicted instead of j1.
    cache.insert("j4".into(), "q4".into(), Some("j1"));
    assert_eq!(cache.get("j1").as_deref(), Some("q1"));
    assert_eq!(cache.get("j2"), None);
    assert_eq!(cache.get("j3").as_deref(), Some("q3"));
    assert_eq!(cache.get("j4").as_deref(), Some("q4"));
}

#[test]
fn invalid_entries_are_rejected_without_evicting_or_replacing_good_entries() {
    let mut cache = QueryCache::new(1);
    assert!(cache.insert("good".into(), "original".into(), None));
    assert!(valid_job_id("aZ.0-_"));
    assert!(valid_job_id(&"x".repeat(64)));
    for id in ["", "a b", "a/b", "é", "\n", "\u{202e}", &"x".repeat(65)] {
        assert!(!valid_job_id(id));
        assert!(!cache.insert(id.into(), "bad".into(), None));
    }
    for query in [String::new(), "é".repeat(MAX_QUERY_JSON_BYTES / 2 + 1)] {
        assert!(!cache.insert("good".into(), query, None));
    }
    assert!(!cache.insert("other".into(), "new".into(), Some("good")));
    assert_eq!(cache.get("good").as_deref(), Some("original"));
    assert_eq!(cache.bytes, 12);
    assert_eq!(cache.entries.len(), 1);
}

#[test]
fn cache_budgets_count_keys_and_queries_and_evict_by_recent_use() {
    let mut cache = QueryCache::new(usize::MAX);
    let query = "x".repeat(MAX_QUERY_JSON_BYTES - 2);
    for i in 0..64 {
        assert!(cache.insert(format!("{i:02}"), query.clone(), None));
    }
    assert_eq!(cache.bytes, MAX_CACHE_BYTES);
    assert!(cache.get("00").is_some()); // Promote the oldest entry.
    // This entry is two bytes larger than each old entry and needs two evictions.
    assert!(cache.insert("64".into(), "x".repeat(MAX_QUERY_JSON_BYTES), Some("01")));
    assert_eq!(cache.get("02"), None);
    assert_eq!(cache.get("03"), None);
    assert!(cache.get("01").is_some());
    assert!(cache.get("00").is_some());
    assert_eq!(cache.bytes, MAX_CACHE_BYTES - MAX_QUERY_JSON_BYTES + 2);
    assert!(cache.insert("64".into(), "a".into(), None));
    assert_eq!(cache.bytes, MAX_CACHE_BYTES - 2 * MAX_QUERY_JSON_BYTES + 3);
    cache.remove("64");
    cache.clear();
    assert_eq!(cache.bytes, 0);
    assert!(cache.entries.is_empty());
    assert_eq!(cache.get("00"), None);
    for i in 0..=MAX_CACHED_QUERIES {
        assert!(cache.insert(i.to_string(), "x".into(), None));
    }
    assert_eq!(cache.entries.len(), MAX_CACHED_QUERIES);
    assert_eq!(cache.get("0"), None);
}

#[test]
fn invalid_work_cannot_overwrite_or_reuse_a_cached_query() {
    let mut cache = QueryCache::new(2);
    let mut work = Work {
        job_id: "__canary__".into(),
        lease_id: 1,
        start_seed: TOTAL_SEEDS - MAX_POOL_PACKET_SEEDS,
        end_seed_exclusive: TOTAL_SEEDS,
        query_json: Some("good".into()),
    };
    assert_eq!(cache.resolve(&mut work, None).as_deref(), Some("good"));
    for (id, lease, from, to) in [
        ("bad id", 1, 0, 1),
        ("__canary__", 0, 0, 1),
        ("__canary__", 1, 7, 7),
        ("__canary__", 1, u64::MAX, 1),
        ("__canary__", 1, TOTAL_SEEDS, TOTAL_SEEDS + 1),
        ("__canary__", 1, 0, MAX_POOL_PACKET_SEEDS + 1),
    ] {
        let mut invalid = Work {
            job_id: id.into(),
            lease_id: lease,
            start_seed: from,
            end_seed_exclusive: to,
            query_json: Some("bad".into()),
        };
        assert_eq!(cache.resolve(&mut invalid, None), None);
        invalid.query_json = None;
        assert_eq!(cache.resolve(&mut invalid, None), None);
    }
    work.query_json = Some(String::new());
    assert_eq!(cache.resolve(&mut work, None), None);
    assert_eq!(cache.resolve(&mut work, None).as_deref(), Some("good"));
    assert_eq!(cache.entries.len(), 1);
    let null = r#"{"type":"work","jobId":"j","leaseId":1,"startSeed":0,"endSeedExclusive":1,"queryJson":null}"#;
    assert!(serde_json::from_str::<ServerEvent>(null).is_err());
}
