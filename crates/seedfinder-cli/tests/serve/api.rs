//! Integration tests for native engine HTTP endpoints, incremental polling,
//! GPU controls, and `--web-dir` static hosting.

use std::fs;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use shpd_seedfinder_core::engine_info;
use shpd_seedfinder_core::seed::DungeonSeed;

use super::{raw_request, request, spawn_serve};

#[test]
fn native_engine_endpoints_match_core_contracts() {
    let (_server, addr, token) = spawn_serve(&[]);
    let post = |path: &str, body: &str| -> Value {
        serde_json::from_str(&request(&addr, &token, path, body, 200)).unwrap()
    };

    assert_eq!(post("/api/engine-info", ""), engine_info::document());

    let query = r#"{"requirements":[{"item":"wand_fireblast","upgrade":{"at_least":2}}]}"#;
    let analysis = post("/api/analyze-query", query);
    assert_eq!(analysis["valid"], true);
    assert_eq!(analysis["impossible"], false);
    assert!(analysis["probability"].as_f64().is_some());

    let invalid_analysis = post("/api/analyze-query", "not json");
    assert_eq!(invalid_analysis["valid"], false);
    assert!(invalid_analysis["error"].is_string());

    let odds = post("/api/floor-odds", query);
    let rows = odds.as_array().unwrap();
    assert_eq!(rows.len(), 5);
    assert_eq!(
        rows.iter()
            .map(|r| r["depth"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![4, 9, 14, 19, 24]
    );
    assert!(rows.iter().all(|r| r["valid"] == true));
    request(&addr, &token, "/api/floor-odds", "{}", 400);

    let report = post("/api/seed-report", r#"{"seed":"AAA-AAA-AAA"}"#);
    assert_eq!(report["seed"]["code"], "AAA-AAA-AAA");

    let map = post("/api/level-map", r#"{"seed":"AAA-AAA-AAA","depth":4}"#);
    assert_eq!(map["depth"], 4);

    raw_request(&addr, "GET", "", "/api/level-map-asset/water0.png", "", 401);
    raw_request(
        &addr,
        "GET",
        &token,
        "/api/level-map-asset/missing.png",
        "",
        404,
    );
    let (headers, png) = raw_request(
        &addr,
        "GET",
        &token,
        "/api/level-map-asset/water0.png",
        "",
        200,
    );
    assert!(headers.to_ascii_lowercase().contains("image/png"));
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let parsed = post("/api/parse-seed", " aaa-aaa-aab ");
    assert_eq!(parsed, json!({"code": "AAA-AAA-AAB", "value": 1}));
    request(&addr, &token, "/api/parse-seed", "AAA-AAA-AA0", 400);

    let link = post("/api/encode-share-link", query);
    let decoded_query = post("/api/decode-share-text", link.as_str().unwrap());
    assert!(decoded_query.as_str().unwrap().contains("wand_fireblast"));

    let encoded_query = post("/api/encode-query", query);
    assert!(encoded_query.as_str().unwrap().contains("wand_fireblast"));

    let export_req = json!({
        "query": serde_json::from_str::<Value>(query).unwrap(),
        "seeds": ["AAA-AAA-AAA", "AAA-AAA-AAB"],
        "app_version": "test"
    })
    .to_string();
    let encoded_results = post("/api/encode-results", &export_req);
    let decoded_results = post("/api/decode-results", encoded_results.as_str().unwrap());
    assert_eq!(
        decoded_results["seeds"],
        json!(["AAA-AAA-AAA", "AAA-AAA-AAB"])
    );
    assert_eq!(decoded_results["bare_query"], false);

    // Filter seeds with trinket reapplication via baseQuery.
    let base = r#"{"auto_apply_trinket":true,"max_depth":19,"requirements":[{"item":"runic_blade","upgrade":1,"effect":"Grim"}]}"#;
    let refined = r#"{"auto_apply_trinket":true,"max_depth":19,"requirements":[{"item":"runic_blade","upgrade":1,"effect":"Grim"},{"item":"whip","effect":"Venomous"}]}"#;
    let seed = DungeonSeed::from_code("EYY-RUL-LQG").unwrap();
    let filter_req = json!({
        "query": refined,
        "seeds": [seed.value(), 0],
        "trinkets": [null, null],
        "baseQuery": base,
    })
    .to_string();
    let filtered = post("/api/filter-seeds", &filter_req);
    let items = filtered.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["code"], "EYY-RUL-LQG");
    assert_eq!(items[0]["selectedTrinket"], "parchment_scrap");

    // GPU endpoints honor --no-gpu lock.
    let probe = post("/api/gpu-probe", "");
    assert_eq!(probe["state"], "unavailable");
    assert_eq!(probe["lockedOff"], true);
    request(&addr, &token, "/api/gpu-mode", r#"{"mode":"auto"}"#, 400);
    assert_eq!(post("/api/gpu-mode", r#"{"mode":"off"}"#)["mode"], "off");
    request(&addr, &token, "/api/gpu-retry", "", 400);
}

#[test]
fn incremental_status_and_retained_resume_start_work() {
    let (_server, addr, token) = spawn_serve(&[]);
    let post = |path: &str, body: &str| -> Value {
        serde_json::from_str(&request(&addr, &token, path, body, 200)).unwrap()
    };

    // High-match query so we quickly collect multiple matches.
    let query = json!({"requirements": [{"kind": "weapon"}], "max_depth": 4});
    let start = json!({
        "query": query,
        "workers": 1,
        "resumeFrom": 0,
        "scanLen": 128,
    })
    .to_string();
    let started = post("/api/start", &start);
    let session_id = started["sessionId"].as_u64().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut final_snap = started;
    while final_snap["running"] == true {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(30));
        final_snap = post("/api/status", "");
    }
    assert_eq!(final_snap["state"], "Complete");
    let total_results = final_snap["resultCount"].as_u64().unwrap();
    assert!(total_results >= 2);
    assert_eq!(final_snap["incremental"], false);
    assert!(final_snap["matches"].is_array());
    assert!(final_snap["gpuDetail"]["state"].is_string());

    // Incremental poll with matching sessionId + after returns only the tail and omits `matches`.
    let after = 1_usize;
    let inc = post(
        "/api/status",
        &json!({"sessionId": session_id, "after": after}).to_string(),
    );
    assert_eq!(inc["incremental"], true);
    assert!(inc.get("matches").is_none());
    assert_eq!(inc["resultCount"], total_results);
    assert_eq!(
        inc["results"].as_array().unwrap().len(),
        usize::try_from(total_results).unwrap() - after
    );

    // Mismatched sessionId forces full snapshot.
    let reset = post(
        "/api/status",
        &json!({"sessionId": session_id + 99, "after": after}).to_string(),
    );
    assert_eq!(reset["incremental"], false);
    assert_eq!(
        reset["results"].as_array().unwrap().len(),
        usize::try_from(total_results).unwrap()
    );

    // Envelope start with retained results + scanLen=0 completes immediately.
    let first = &final_snap["results"][0];
    let resumed = post(
        "/api/start",
        &json!({
            "query": query,
            "resumeFrom": 128,
            "scanLen": 0,
            "retained": [first, first],
            "initialTested": 128,
            "initialElapsedMs": 420,
        })
        .to_string(),
    );
    assert_eq!(resumed["running"], false);
    assert_eq!(resumed["state"], "Complete");
    assert_eq!(resumed["tested"], 128);
    assert_eq!(resumed["elapsedMs"], 420);
    assert_eq!(resumed["resultCount"], 1);
    assert_eq!(resumed["results"][0]["value"], first["value"]);
}

#[test]
fn serves_web_dir_with_spa_routing_csp_and_traversal_protection() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(
        root.join("index.html"),
        "<!doctype html><html><head><title>Index</title></head><body>home</body></html>",
    )
    .unwrap();
    fs::write(
        root.join("find.html"),
        "<!doctype html><html><head><title>Find</title></head><body>find</body></html>",
    )
    .unwrap();
    fs::write(root.join("assets/app-123.js"), "console.log('ok');").unwrap();
    fs::write(
        root.join("_headers"),
        "/*\n  Content-Security-Policy: default-src 'self'; script-src 'self' 'sha256-abc=' https://static.cloudflareinsights.com; connect-src 'self' https://api.github.com; img-src 'self' data:;\n",
    )
    .unwrap();

    let (_server, addr, token) = spawn_serve(&["--web-dir", root.to_str().unwrap()]);
    let (hdr, body) = raw_request(&addr, "GET", "", "/", "", 200);
    let html = String::from_utf8(body).unwrap();
    assert!(
        html.contains(r#"<head><meta name="seed-native-host" content="1"><title>Index</title>"#)
    );
    assert!(!html.contains(&token));
    assert!(hdr.contains("connect-src 'self'"));
    assert!(hdr.contains("'sha256-abc='"));
    assert!(hdr.contains("img-src 'self' data: blob:"));
    assert!(!hdr.contains("cloudflareinsights"));
    assert!(hdr.to_ascii_lowercase().contains("cache-control: no-store"));

    let find_html = request(&addr, "", "/find", "", 200);
    assert!(find_html.contains("<title>Find</title>"));
    assert!(find_html.contains("seed-native-host"));

    // Missing shell falls back to index.html.
    let analyze_html = request(&addr, "", "/analyze", "", 200);
    assert!(analyze_html.contains("<title>Index</title>"));

    let (js_hdr, js_body) = raw_request(&addr, "GET", "", "/assets/app-123.js", "", 200);
    assert_eq!(js_body, b"console.log('ok');");
    assert!(js_hdr.contains("max-age=31536000, immutable"));

    raw_request(&addr, "GET", "", "/_headers", "", 404);
    raw_request(&addr, "GET", "", "/../Cargo.toml", "", 404);
    raw_request(&addr, "GET", "", "/assets/..%2f_headers", "", 404);
}
