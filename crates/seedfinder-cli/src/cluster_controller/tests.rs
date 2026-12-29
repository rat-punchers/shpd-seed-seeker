use super::{Options, SearchOptions, SeedRecipe, Snapshot, TOTAL_SEEDS, write_recipe};
use crate::{Command, help, parse_args};
use serde_json::json;
use shpd_seedfinder_core::{catalog::ItemId, seed::DungeonSeed};

fn parse(args: &[&str]) -> Result<Command, String> {
    parse_args(args.iter().copied().map(str::to_owned))
}

#[test]
fn controller_is_a_distinct_search_mode() {
    let base = ["--cluster-controller", "--items", "q.json"];
    assert_eq!(
        parse(&base),
        Ok(Command::ClusterController(Options {
            items: "q.json".into(),
            workers: SearchOptions::available_parallelism().get(),
            seeds: TOTAL_SEEDS,
            remote_only: false,
        }))
    );
    assert_eq!(
        parse(&[
            "--seeds",
            "8",
            "-i",
            "q.json",
            "--remote-only",
            "--cluster-controller",
            "--workers",
            "2"
        ]),
        Ok(Command::ClusterController(Options {
            items: "q.json".into(),
            workers: 2,
            seeds: 8,
            remote_only: true,
        }))
    );
    assert!(help().contains("--cluster-controller --items FILE"));
    for extra in [
        &["--cluster-worker"][..],
        &["--cluster-controller"],
        &["--name", "Desk"],
        &["--benchmark"],
        &["--scout", "AAA-AAA-AAA"],
        &["--gpu"],
        &["--no-gpu"],
        &["--daily"],
        &["--random-start"],
        &["--json"],
        &["-o", "out"],
        &["-i", "q"],
        &["--workers", "0"],
        &["--workers", "1", "--workers", "2"],
        &["--workers"],
        &["--seeds", "0"],
        &["--seeds", &(TOTAL_SEEDS + 1).to_string()],
        &["--seeds", "1", "--seeds", "1"],
        &["--seeds"],
        &["--remote-only", "--remote-only"],
    ] {
        assert!(parse(&[&base[..], extra].concat()).is_err(), "{extra:?}");
    }
    for args in [
        &["--cluster-controller"][..],
        &["--cluster-controller", "-i", "--remote-only"],
        &["--items", "q", "--remote-only"],
        &["--items", "q", "--seeds", "2"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}

#[test]
fn misplaced_controller_links_are_never_quoted() {
    let link = "http://127.0.0.1/#host=private";
    for args in [
        &[link][..],
        &["--cluster-worker", "--name", link],
        &["--cluster-controller=private"],
        &["--cluster-controller", "--items", link],
        &["--cluster-controller", "--seeds", link],
    ] {
        assert!(!parse(args).unwrap_err().contains("private"));
    }
}

#[test]
fn helper_controls_keep_other_settings_and_status_omits_links() {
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
