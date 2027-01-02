use super::{
    Duration, Event, Input, Options, Snapshot, cluster, totals, valid_name, wait_for_stop,
};
use crate::{Command, help, parse_args};
use std::sync::{Arc, atomic::AtomicBool, mpsc};

fn parse(args: &[&str]) -> Result<Command, String> {
    parse_args(args.iter().copied().map(str::to_owned))
}

#[test]
fn reports_short_scans_before_the_first_rate_sample() {
    let plain = crate::Palette::default();
    let mut view = Snapshot {
        state: "ready",
        name: "Desk".to_owned(),
        workers: 1,
        capacity: 2,
        active: 0,
        tested: 132,
        matches: 6,
        rate: 0.0,
        error: None,
    };
    assert_eq!(
        totals(plain, &view, 100, Duration::from_secs(2)),
        "16.0 seeds/s · 132 tested · 6 matches"
    );
    view.rate = 19.5;
    assert!(totals(plain, &view, 100, Duration::from_secs(2)).starts_with("19.5 seeds/s"));
    view.state = "disabled";
    view.rate = 0.0;
    assert!(totals(plain, &view, 100, Duration::from_secs(2)).starts_with("0.0 seeds/s"));
}

#[test]
fn defaults_to_one_worker_and_accepts_options_in_any_order() {
    let Ok(Command::ClusterWorker(default)) = parse(&["--cluster-worker"]) else {
        panic!("expected a cluster worker");
    };
    assert_eq!(default.capacity, 1);
    assert_eq!(default.host, None);
    assert!(valid_name(&default.name));
    let capacity = cluster::MAX_WORKERS;
    let label = "🌱".repeat(20);
    assert_eq!(
        parse(&[
            "--workers",
            &capacity.to_string(),
            "--host",
            "192.168.1.20:46003",
            "--cluster-worker",
            "--name",
            &format!(" {label} ")
        ]),
        Ok(Command::ClusterWorker(Options {
            host: Some("192.168.1.20:46003".to_owned()),
            interactive: false,
            name: label,
            capacity,
            gpu: crate::gpu_config::GpuOptions::default(),
        }))
    );
    assert!(help().contains("--cluster-worker"));
    assert!(help().contains("--name LABEL"));
}

#[test]
fn rejects_invalid_labels_counts_and_conflicting_modes() {
    assert!(parse(&["--name", "Desk"]).is_err());
    for args in [
        &["--cluster-worker"][..],
        &["--host"],
        &["--interactive", "--host", "127.0.0.1"],
        &["--host", "127.0.0.1", "-i"],
        &["--host", ""],
        &["--host", "127.0.0.1", "--host", "127.0.0.2"],
        &["--name"],
        &["--name", "   "],
        &["--name", "two\nlines"],
        &["--name", &"🌱".repeat(21)],
        &["--name", "a", "--name", "b"],
        &["--workers"],
        &["--workers", "0"],
        &["--workers", "+1"],
        &["--workers", "1.5"],
        &["--workers", "1025"],
        &["--workers", "1", "--workers", "2"],
        &["--daily"],
        &["--scout", "ABC-DEF-GHI"],
        &["--items", "query.json"],
        &["--benchmark"],
        &["--output", "file"],
        &["--json"],
        &["--random-start"],
        &["--gpu", "--no-gpu"],
        &["--gpu-batch", "1"],
        &["--gpu-info"],
        &["-h"],
        &["-V"],
    ] {
        let args = [&["--cluster-worker"][..], args].concat();
        assert!(parse(&args).is_err(), "{args:?}");
    }
}

#[test]
fn stop_flag_preempts_worker_wait() {
    let (sender, events) = mpsc::sync_channel(1);
    sender
        .try_send(Event::Line(Ok("ignored\n".to_owned())))
        .unwrap();
    let stopped = Arc::new(AtomicBool::new(true));
    let input = Input::for_test(events, sender, stopped);
    assert!(wait_for_stop(&input, Duration::from_secs(10)));
    assert!(input.stopped());
}
