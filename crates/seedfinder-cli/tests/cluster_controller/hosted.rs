use super::{Process, WAIT, wait_for};
use serde_json::json;
use shpd_seedfinder_core::{
    auto_trinkets,
    catalog::item,
    feasibility::QueryPlan,
    json_query,
    main_world::CanonicalMainWorldGenerator,
    search::{SearchOptions, SearchProgress, search_parallel},
};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

fn expected_recipes(query_text: &str, seeds: u64) -> Vec<String> {
    let query = json_query::decode(query_text).unwrap();
    let plan = QueryPlan::analyze(&query);
    let generator = CanonicalMainWorldGenerator::with_challenges(query.challenges);
    let outcome = search_parallel(
        &generator,
        &query,
        SearchOptions {
            start_seed: 0,
            end_seed_exclusive: seeds,
            workers: NonZeroUsize::MIN,
            chunk_size: NonZeroUsize::new(4).unwrap(),
            max_results: NonZeroUsize::MAX,
        },
        &SearchProgress::default(),
    )
    .unwrap();
    let mut lines: Vec<String> =
        auto_trinkets::finish_matches(&generator, &query, &plan, outcome.worlds)
            .into_iter()
            .map(|found| match found.recipe.trinket {
                Some(id) => format!("{}\t{}", found.recipe.seed, item(id).stable_id),
                None => found.recipe.seed.to_string(),
            })
            .collect();
    lines.sort();
    lines
}

fn wait_line(rx: &mpsc::Receiver<String>, mut pred: impl FnMut(&str) -> bool) -> String {
    let deadline = Instant::now() + WAIT;
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .expect("timed out waiting for controller stderr line");
        let line = rx
            .recv_timeout(remaining)
            .expect("controller stderr ended before expected line");
        if pred(&line) {
            return line;
        }
    }
}

fn spawn_hosted_controller(query_path: &Path) -> Process {
    Process(
        Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args([
                "--cluster-controller",
                "--host",
                "127.0.0.1",
                "--port",
                "0",
                "--remote-only",
                "--seeds",
                "64",
                "--items",
            ])
            .arg(query_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    )
}

fn spawn_native_worker(link: &str) -> Process {
    let mut worker = Process(
        Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args(["--cluster-worker", "--name", "NativeTest", "--workers", "1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    writeln!(worker.0.stdin.take().unwrap(), "{link}").unwrap();
    worker
}

fn stop_worker_cleanly(worker: &mut Process) {
    #[cfg(unix)]
    {
        let pid = worker.0.id().to_string();
        assert!(
            Command::new("kill")
                .args(["-INT", &pid])
                .status()
                .unwrap()
                .success()
        );
        let worker_status = wait_for(|| worker.0.try_wait().unwrap());
        assert_eq!(worker_status.code(), Some(0));
        let mut worker_stdout = String::new();
        worker
            .0
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut worker_stdout)
            .unwrap();
        assert!(worker_stdout.is_empty());
    }
    #[cfg(not(unix))]
    let _ = worker;
}

#[test]
fn hosted_controller_and_native_worker_complete_remote_only_search() {
    let query_text = json!({
        "max_depth": 3,
        "requirements": [{
            "any_of": [
                {"item": "mimic_tooth", "select_trinket": true},
                {"kind": "armor", "max_depth": 1}
            ]
        }]
    })
    .to_string();
    let expected = expected_recipes(&query_text, 64);
    assert!(!expected.is_empty());
    assert!(expected.iter().any(|line| line.contains('\t')));

    let mut query_file = tempfile::NamedTempFile::new().unwrap();
    query_file.write_all(query_text.as_bytes()).unwrap();

    let mut controller = spawn_hosted_controller(query_file.path());
    let stderr = controller.0.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let stderr_reader = thread::spawn(move || {
        let mut all = String::new();
        for line in BufReader::new(stderr).lines() {
            let line = line.unwrap();
            let _ = tx.send(line.clone());
            all.push_str(&line);
            all.push('\n');
        }
        all
    });

    let ctrl_in = controller.0.stdin.as_mut().unwrap();
    writeln!(ctrl_in, "invite").unwrap();
    ctrl_in.flush().unwrap();

    let hosting_line = wait_line(&rx, |line| line.starts_with("Hosting on http://127.0.0.1:"));
    let origin = hosting_line
        .strip_prefix("Hosting on ")
        .unwrap()
        .split(" · ")
        .next()
        .unwrap()
        .to_owned();
    let invitation = wait_line(&rx, |line| line.starts_with("Invitation: "));
    let link = invitation.strip_prefix("Invitation: ").unwrap().to_owned();
    assert!(link.starts_with(&format!("{origin}/join#join=")));

    let mut worker = spawn_native_worker(&link);
    wait_line(&rx, |line| {
        line.contains("NativeTest") && line.contains("online")
    });

    let ctrl_in = controller.0.stdin.as_mut().unwrap();
    writeln!(ctrl_in, "start").unwrap();
    ctrl_in.flush().unwrap();

    let ctrl_status = wait_for(|| controller.0.try_wait().unwrap());
    assert_eq!(ctrl_status.code(), Some(0));

    let mut stdout = String::new();
    controller
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    let mut actual: Vec<String> = stdout.lines().map(str::to_owned).collect();
    actual.sort();
    assert_eq!(actual, expected);

    let ctrl_stderr = stderr_reader.join().unwrap();
    assert!(ctrl_stderr.contains("Seeds searched: 64"));
    assert!(ctrl_stderr.contains(&format!("Matches found: {}", expected.len())));

    stop_worker_cleanly(&mut worker);
}
