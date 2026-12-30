use super::{MAX_PACKET_MATCHES, MAX_POOL_PACKET_SEEDS, execute_packet};
use crate::pool::{DEFAULT_ORIGIN, PoolConfig, pool_ws_url, run_volunteer};
use crate::pool_cache::QueryCache;
use crate::wire;
use serde_json::json;
use std::net::TcpListener;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;
use tungstenite::{Message, accept};

#[test]
fn pool_ws_url_accepts_https_and_local_http_only() {
    assert_eq!(
        pool_ws_url(DEFAULT_ORIGIN).unwrap().as_str(),
        "wss://seedseeker.nerdcoder.xyz/cluster/pool"
    );
    assert_eq!(
        pool_ws_url("http://127.0.0.1:46000").unwrap().as_str(),
        "ws://127.0.0.1:46000/cluster/pool"
    );
    assert!(pool_ws_url("http://example.com").is_err());
    assert!(pool_ws_url("https://user:pass@seedseeker.nerdcoder.xyz").is_err());
}

#[test]
fn execute_packet_enforces_range_cap_match_cap_and_watchdog() {
    let cancel = AtomicBool::new(false);
    let query = r#"{"max_depth":1,"requirements":[{"kind":"weapon"}]}"#;
    // Range exceeding MAX_POOL_PACKET_SEEDS is rejected immediately.
    assert!(
        execute_packet(
            query,
            0,
            MAX_POOL_PACKET_SEEDS + 1,
            2,
            &cancel,
            Duration::from_secs(5),
        )
        .is_err()
    );
    // Dense match query caps matches at MAX_PACKET_MATCHES (256) and returns
    // the exact contiguous scanned prefix without silently dropping matches.
    let (scanned_to, hits) =
        execute_packet(query, 0, 500, 2, &cancel, Duration::from_secs(10)).unwrap();
    assert_eq!(hits.len(), MAX_PACKET_MATCHES);
    assert!(scanned_to > 0 && scanned_to < 500);
    assert!(hits.windows(2).all(|w| w[0].value < w[1].value));
    assert!(hits.last().unwrap().value < scanned_to);
    // Re-scanning [0, scanned_to) single-threaded must yield the exact same hits.
    let (recheck_to, recheck_hits) =
        execute_packet(query, 0, scanned_to, 1, &cancel, Duration::from_secs(10)).unwrap();
    assert_eq!(recheck_to, scanned_to);
    assert_eq!(
        recheck_hits.iter().map(|m| m.value).collect::<Vec<_>>(),
        hits.iter().map(|m| m.value).collect::<Vec<_>>()
    );
    // Zero watchdog fails cleanly instead of reporting partial work.
    assert!(execute_packet(query, 0, 128, 2, &cancel, Duration::ZERO).is_err());
}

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
fn native_volunteer_passes_canary_and_stops_cleanly() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_server = Arc::clone(&stop);
    let server = thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        let mut ws = accept(tcp).unwrap();
        let hello: serde_json::Value =
            serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(hello["type"], "volunteer");
        assert_eq!(hello["nativeEngine"], wire::engine());
        ws.send(Message::Text(
            json!({"type":"welcome","volunteers":1,"searches":1})
                .to_string()
                .into(),
        ))
        .unwrap();
        ws.send(Message::Text(
            json!({
                "type":"work","jobId":"canary","leaseId":1,
                "startSeed":0,"endSeedExclusive":4,
                "queryJson":"{\"max_depth\":1,\"requirements\":[{\"item\":\"throwing_spear\",\"upgrade\":{\"at_least\":2}}]}"
            })
            .to_string()
            .into(),
        ))
        .unwrap();
        let done: serde_json::Value =
            serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(done["type"], "done");
        assert_eq!(done["matches"][0]["value"], 0);
        assert_eq!(done["matches"][0]["code"], "AAA-AAA-AAA");
        stop_server.store(true, Ordering::Relaxed);
    });
    let cfg = PoolConfig {
        origin: format!("http://{addr}"),
        workers: 2,
        proof: None,
    };
    run_volunteer(&cfg, &stop, |_| {}).unwrap();
    server.join().unwrap();
}

#[test]
fn verified_floor_one_canaries_match_expected_seeds() {
    let cancel = AtomicBool::new(false);
    let cases = [
        (
            r#"{"max_depth":1,"requirements":[{"item":"ring_wealth","upgrade":{"at_least":2}}]}"#,
            339_u64,
            "AAA-AAA-ANB",
        ),
        (
            r#"{"max_depth":1,"requirements":[{"item":"wand_fireblast","upgrade":{"at_least":2}}]}"#,
            3478_u64,
            "AAA-AAA-FDU",
        ),
        (
            r#"{"max_depth":1,"requirements":[{"item":"ethereal_chains"}]}"#,
            22_u64,
            "AAA-AAA-AAW",
        ),
        (
            r#"{"max_depth":1,"requirements":[{"item":"leather_armor","upgrade":{"at_least":2}}]}"#,
            8_u64,
            "AAA-AAA-AAI",
        ),
        (
            r#"{"max_depth":1,"requirements":[{"item":"dirk","upgrade":{"at_least":2}}]}"#,
            907_u64,
            "AAA-AAA-BIX",
        ),
        (
            r#"{"max_depth":1,"requirements":[{"kind":"weapon","effect":"Grim"}]}"#,
            167_u64,
            "AAA-AAA-AGL",
        ),
    ];
    for (query, seed, code) in cases {
        let (to, hits) =
            execute_packet(query, seed, seed + 1, 1, &cancel, Duration::from_secs(5)).unwrap();
        assert_eq!(to, seed + 1);
        assert_eq!(hits.len(), 1, "expected canary match for {query}");
        assert_eq!(hits[0].value, seed);
        assert_eq!(hits[0].code, code);
    }
}

#[test]
fn volunteer_rejects_oversized_query_and_zeroes_rate_on_cancel() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_server = Arc::clone(&stop);
    let server = thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        let mut ws = accept(tcp).unwrap();
        let _ = ws.read().unwrap();
        ws.send(Message::Text(
            json!({"type":"welcome","volunteers":1,"searches":1})
                .to_string()
                .into(),
        ))
        .unwrap();
        let big = format!(
            r#"{{"max_depth":1,"requirements":[{{"kind":"ring"}}]{}}}"#,
            " ".repeat(super::MAX_QUERY_BYTES + 1)
        );
        ws.send(Message::Text(
            json!({"type":"work","jobId":"big","leaseId":1,"startSeed":0,"endSeedExclusive":4,"queryJson":big})
                .to_string()
                .into(),
        ))
        .unwrap();
        let failed: serde_json::Value =
            serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(failed["type"], "failed");
        assert_eq!(failed["jobId"], "big");
        // Now run a tiny valid job, then send Cancel and ensure stats.rate is zeroed.
        ws.send(Message::Text(
            json!({
                "type":"work","jobId":"j1","leaseId":2,"startSeed":0,"endSeedExclusive":4,
                "queryJson":"{\"max_depth\":1,\"requirements\":[{\"item\":\"throwing_spear\",\"upgrade\":{\"at_least\":2}}]}"
            })
            .to_string()
            .into(),
        ))
        .unwrap();
        let done: serde_json::Value =
            serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(done["type"], "done");
        ws.send(Message::Text(
            json!({"type":"cancel","jobId":"j1"}).to_string().into(),
        ))
        .unwrap();
        thread::sleep(Duration::from_millis(100));
        stop_server.store(true, Ordering::Relaxed);
    });
    let mut rates = Vec::new();
    let cfg = PoolConfig {
        origin: format!("http://{addr}"),
        workers: 1,
        proof: None,
    };
    run_volunteer(&cfg, &stop, |s| rates.push(s.rate)).unwrap();
    server.join().unwrap();
    assert!(rates.iter().any(|&r| r > 0.0));
    assert_eq!(rates.last().copied(), Some(0.0));
}
