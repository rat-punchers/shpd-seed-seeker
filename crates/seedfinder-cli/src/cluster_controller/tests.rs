use super::{Event, Input, SeedRecipe, Snapshot, next_event, status::INVITE_TIMEOUT, write_recipe};
use serde_json::json;
use shpd_seedfinder_core::{catalog::ItemId, seed::DungeonSeed};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn helper_controls_keep_other_settings_and_status_omits_links() {
    let view: Snapshot = serde_json::from_value(json!({
        "state":"online", "hosting":true, "origin":"http://127.0.0.1:46003", "local":true,
        "waiting":false, "tested":0, "matches":0, "rate":0.0, "localRate":0.0, "peers":[]
    }))
    .unwrap();
    assert!(
        view.summary()
            .starts_with("Hosting on http://127.0.0.1:46003")
    );

    let view: Snapshot = serde_json::from_value(json!({
        "state":"online", "origin":"http://localhost", "local":false, "waiting":true,
        "tested":10,"matches":1,"rate":3.5,"localRate":0,
        "invite":{"link":"http://localhost/join#join=private"},
        "peers":[{"id":"ab","name":"Desk","workers":2,"enabled":false,"capacity":3,
            "active":0,"online":false,"rate":0,"tested":10,"matches":1}]
    }))
    .unwrap();
    let status = view.summary();
    assert!(!status.contains("private"));
    assert!(status.contains("waiting for workers"));
    assert!(status.contains("3.5 seeds/s"));
    assert!(status.contains("Helper ab · Desk · offline · disabled"));
    assert_eq!(
        view.action("enable ab").unwrap(),
        json!({"type":"configure","id":"ab","enabled":true})
    );
    assert_eq!(
        view.action("workers ab 3").unwrap(),
        json!({"type":"configure","id":"ab","workers":3})
    );
    assert_eq!(
        view.action("disable ab").unwrap(),
        json!({"type":"configure","id":"ab","enabled":false})
    );
    assert_eq!(
        view.action("forget ab").unwrap(),
        json!({"type":"forget","id":"ab"})
    );
    assert_eq!(
        view.action("disable local").unwrap(),
        json!({"type":"local","enabled":false})
    );
    for cmd in [
        "workers ab 0",
        "workers ab 4",
        "enable missing",
        "forget",
        "invite extra",
    ] {
        assert!(view.action(cmd).is_err());
    }
}

#[test]
fn local_worker_errors_are_visible_without_ending_the_controller() {
    let mut data = json!({
        "state":"online", "local":true, "waiting":false, "error":"No progress",
        "tested":10,"matches":1,"rate":3.5,"localRate":0,
        "peers":[{"id":"ab","name":"Desk","workers":1,"enabled":true,"capacity":1,
            "active":1,"online":true,"rate":3.5,"tested":10,"matches":1}]
    });
    for state in ["online", "reconnecting"] {
        data["state"] = json!(state);
        let view = Snapshot::decode(data.to_string().as_bytes()).unwrap();
        let text = view.summary();
        assert!(text.contains("local worker: No progress"));
        assert!(text.contains("Helper ab · Desk · online · enabled"));
        assert!(view.action("disable local").is_ok());
    }
    data["state"] = json!("error");
    data["error"] = json!("Controller displaced");
    assert_eq!(
        Snapshot::decode(data.to_string().as_bytes())
            .err()
            .as_deref(),
        Some("Controller displaced")
    );
}

#[test]
fn prints_only_the_code_and_any_selected_trinket_id() {
    let mut out = vec![];
    for trinket in [None, Some(ItemId::MossyClump)] {
        write_recipe(
            &mut out,
            SeedRecipe {
                seed: DungeonSeed::MIN,
                trinket,
            },
        )
        .unwrap();
    }
    assert_eq!(out, b"AAA-AAA-AAA\nAAA-AAA-AAA\tmossy_clump\n");
}

#[test]
fn stop_flag_preempts_early_and_buffered_commands() {
    let (sender, events) = mpsc::sync_channel(8);
    let stopped = Arc::new(AtomicBool::new(false));
    for _ in 0..8 {
        sender
            .try_send(Event::Line(Ok("invite\n".to_owned())))
            .unwrap();
    }
    let input = Input::for_test(events, sender, Arc::clone(&stopped));
    let mut early = VecDeque::from([Event::Line(Ok("start\n".to_owned()))]);
    stopped.store(true, Ordering::Release);

    assert!(matches!(
        next_event(&input, true, &mut early, None, Duration::from_secs(10)),
        Ok(Some(Event::Stop))
    ));
    assert_eq!(early.len(), 1);
    let mut empty = VecDeque::new();
    assert!(matches!(
        next_event(&input, true, &mut empty, None, Duration::from_secs(10)),
        Ok(Some(Event::Stop))
    ));
}

#[test]
fn invite_pending_clears_on_timeout_and_peer_limit() {
    let base = json!({
        "state":"online", "local":true, "waiting":false,
        "tested":0,"matches":0,"rate":0.0,"localRate":0.0,
        "peers":[]
    });
    let view: Snapshot = serde_json::from_value(base.clone()).unwrap();
    let start = Instant::now();
    let mut requested = Some(start);
    assert_eq!(
        view.poll_invite(
            &mut requested,
            start + (INVITE_TIMEOUT.saturating_sub(Duration::from_millis(1)))
        ),
        None
    );
    assert!(requested.is_some());
    assert_eq!(
        view.poll_invite(&mut requested, start + INVITE_TIMEOUT),
        Some("Invitation request timed out.".to_owned())
    );
    assert!(requested.is_none());

    let peers: Vec<_> = (0..16)
        .map(|i| {
            json!({
                "id": format!("p{i}"), "name": "Desk", "workers": 1, "enabled": true,
                "capacity": 1, "active": 0, "online": true, "rate": 0.0, "tested": 0, "matches": 0
            })
        })
        .collect();
    let mut full = base;
    full["peers"] = json!(peers);
    let full_view: Snapshot = serde_json::from_value(full).unwrap();
    assert!(full_view.action("invite").is_err());
    let mut requested = Some(start);
    assert_eq!(
        full_view.poll_invite(&mut requested, start + Duration::from_millis(100)),
        Some("Forget a helper before inviting another.".to_owned())
    );
    assert!(requested.is_none());
}
