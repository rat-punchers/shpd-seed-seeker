//! Isolate the process-wide controller from the standalone session tests.

use serde_json::{Value, json};
use shpd_seedfinder_cluster::command;
use shpd_seedfinder_core::{
    auto_trinkets::SeedRecipe,
    catalog::ItemId,
    main_world::CanonicalMainWorldGenerator,
    search::SearchOptions,
    seed::{DungeonSeed, TOTAL_SEEDS},
    wire::{decode_query, encode_recipe_results},
};
use shpd_seedfinder_session::{
    NativeSession, STATE_CANCELLED, STATE_COMPLETED, STATE_RUNNING, SearchError, StartSessionError,
};
use std::{
    net::TcpListener,
    num::NonZeroUsize,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const RING: &[u8] = br#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#;
const GRIM: &[u8] = br#"{"max_depth":19,"auto_apply_trinket":true,"requirements":[{"kind":"weapon","effect":"Grim"}]}"#;

fn controller(request: &Value) -> Value {
    serde_json::from_slice(&command(request.to_string().as_bytes())).unwrap()
}

fn wait_for_match(session: &NativeSession) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while session.status()[1] == 0 {
        assert!(Instant::now() < deadline, "status {:?}", session.status());
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(&session.status()[..3], &[STATE_RUNNING, 1, 1]);
    assert!(session.drain_recipes(0).unwrap().is_empty());
}

#[test]
fn find_and_resume_use_the_controller_while_injected_searches_stay_local() {
    // Withhold the handshake. The controller can still use its own CPU
    // slots while connecting, so no real host or helper is required.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let link = format!(
        "http://{}/#host={}",
        listener.local_addr().unwrap(),
        "a".repeat(32)
    );
    assert_eq!(
        controller(&json!({"type":"control","link":link}))["state"],
        "connecting"
    );
    assert_eq!(
        controller(&json!({"type":"local","enabled":false}))["local"],
        false
    );

    let find = NativeSession::production_from_packet(RING, Some(NonZeroUsize::MIN)).unwrap();
    assert_eq!(controller(&json!({"type":"controller"}))["searching"], true);
    assert_eq!(find.status()[0], STATE_RUNNING);
    assert_eq!(find.status()[2], i64::try_from(TOTAL_SEEDS).unwrap());
    assert!(matches!(
        NativeSession::production_resumed_from_packet(RING, 510, 1, None),
        Err(StartSessionError::Spawn(SearchError::AlreadyJoined))
    ));
    let injected = NativeSession::start(
        &Arc::new(CanonicalMainWorldGenerator),
        decode_query(RING).unwrap(),
        SearchOptions {
            start_seed: 510,
            end_seed_exclusive: 511,
            workers: NonZeroUsize::MIN,
            chunk_size: NonZeroUsize::MIN,
            max_results: NonZeroUsize::MIN,
        },
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    let packet = loop {
        let packet = injected.poll(1).unwrap();
        if packet != b"SSR1\0\0" {
            break packet;
        }
        assert!(Instant::now() < deadline, "status {:?}", injected.status());
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(packet, b"SSR1\0\x01\x0bAAA-AAA-ATQ");
    find.cancel();
    assert_eq!(find.status()[0], STATE_CANCELLED);
    assert_eq!(find.resume_hint()[1], i64::try_from(TOTAL_SEEDS).unwrap());

    let resumed =
        NativeSession::production_resumed_from_packet(RING, 510, 1, Some(NonZeroUsize::MIN))
            .unwrap();
    assert_eq!(resumed.status()[4], injected.status()[4]);
    assert_eq!(resumed.gpu_status(), injected.gpu_status());
    controller(&json!({"type":"local","enabled":true}));
    wait_for_match(&resumed);
    let snapshot = controller(&json!({"type":"controller"}));
    assert_eq!(snapshot["tested"], 1);
    assert_eq!(snapshot["localTested"], 1);
    assert_eq!(snapshot["localMatches"], 1);
    assert_eq!(resumed.poll(1).unwrap(), packet);
    assert_eq!(resumed.status()[0], STATE_COMPLETED);
    assert_eq!(resumed.resume_hint(), [511, 0]);

    check_trinket_results();
    controller(&json!({"type":"local","enabled":false}));
    let pending = NativeSession::production_resumed_from_packet(RING, 510, 1, None).unwrap();
    controller(&json!({"type":"disconnect"}));
    assert_eq!(pending.status()[0], STATE_CANCELLED);
    assert_eq!(pending.resume_hint(), [510, 1]);
}

fn check_trinket_results() {
    for (code, trinket) in [
        ("SRU-YSU-QHS", Some(ItemId::ParchmentScrap)),
        ("EYY-RUL-LQG", None),
    ] {
        let seed = DungeonSeed::from_code(code).unwrap();
        let recipe = SeedRecipe { seed, trinket };
        let search = || {
            let session = NativeSession::production_resumed_from_packet(
                GRIM,
                seed.value(),
                1,
                Some(NonZeroUsize::MIN),
            )
            .unwrap();
            wait_for_match(&session);
            session
        };
        assert_eq!(
            search().poll(1).unwrap(),
            encode_recipe_results(&[recipe]).unwrap()
        );
        assert_eq!(search().drain_recipes(1).unwrap(), [recipe]);
        let matches = search().drain_matches(1).unwrap();
        assert_eq!(matches[0].recipe, recipe);
        assert!(decode_query(GRIM).unwrap().matches(&matches[0].world));
        assert_eq!(search().drain_worlds(1)[0], matches[0].world);
    }
}
