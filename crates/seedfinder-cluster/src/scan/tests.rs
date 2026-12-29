use super::{Duration, Instant, Pool, Task, mpsc, scan};
use crate::wire::Range;

fn task(job: i64) -> Task {
    Task {
        slot: 0,
        job,
        range: Range {
            start_seed: 0,
            end_seed_exclusive: 1,
        },
        query_json: "invalid query".into(),
    }
}

#[test]
fn a_busy_slot_keeps_only_the_latest_assignment() {
    // Drive the worker's wakeups explicitly so it cannot pick up -2 before
    // the second stop, regardless of how fast a batch runs on this machine.
    let mut pool = Pool::new(1);
    let (wake, signals) = mpsc::sync_channel(1);
    pool.slots[0].wake = Some(wake);
    pool.start(task(-1)).unwrap();
    signals.try_recv().unwrap();
    let first = pool.slots[0].pending.lock().unwrap().take().unwrap();

    pool.stop(Some(0));
    pool.start(task(-2)).unwrap();
    pool.stop(None);
    assert!(pool.slots[0].pending.lock().unwrap().is_none());
    pool.start(task(-3)).unwrap();
    assert_eq!(pool.active(), 1);

    let slot = &pool.slots[0];
    // Even an invalid query is skipped before decoding once cancelled.
    assert!(scan(&first, &slot.current, &pool.output).is_ok());
    signals.try_recv().unwrap();
    assert_eq!(slot.pending.lock().unwrap().take().unwrap().job, -3);
    assert!(signals.try_recv().is_err());
    assert!(pool.next().is_none());
}

#[test]
fn the_worker_reports_the_replacement_after_rapid_stops() {
    let mut pool = Pool::new(1);
    pool.start(task(-1)).unwrap();
    pool.stop(Some(0));
    pool.start(task(-2)).unwrap();
    pool.stop(Some(0));
    let mut replacement = task(-3);
    replacement.query_json = r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#.into();
    replacement.range = Range {
        start_seed: 510,
        end_seed_exclusive: 511,
    };
    pool.start(replacement).unwrap();

    let start = Instant::now();
    let report = loop {
        if let Some(report) = pool.next() {
            break report;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!((report.job, report.tested, report.matches), (-3, 1, 1));
    assert_eq!(pool.active(), 0);
    assert!(pool.next().is_none());
}
