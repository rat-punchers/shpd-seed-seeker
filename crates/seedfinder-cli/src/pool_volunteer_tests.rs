use super::{Options, Palette, PoolStats, status};
use crate::gpu_config::{GpuMode, GpuOptions};
use crate::{Command, help, parse_args};
use shpd_seedfinder_cluster::schedule::{DayOfWeek, VolunteerSchedule};

#[test]
fn volunteer_output_sanitizes_remote_errors_and_formats_scheduled_state() {
    let mut stats = PoolStats {
        state: "standby",
        volunteers: 1,
        matches: 1, // Guild test packets can produce a match.
        ..Default::default()
    };
    assert_eq!(
        status(&stats, Palette::default()),
        "Seed Guild · standby · 1 volunteer · 0.0 seeds/s · 0 tested"
    );
    assert!(!status(&stats, Palette::new(true)).contains("match"));

    let paused = PoolStats {
        state: "scheduled",
        tested: 42,
        next_window: Some("22:00".to_owned()),
        ..Default::default()
    };
    assert_eq!(
        status(&paused, Palette::default()),
        "Seed Guild · scheduled · resumes 22:00 local · 42 tested"
    );
    assert!(!status(&paused, Palette::new(true)).contains("match"));

    stats.error = Some("\x1b[31mOffline\x1b[0m".into());
    let text = status(&stats, Palette::new(true));
    assert!(!text.contains("\x1b[31m"));
    assert!(text.contains("reconnecting"));
    assert!(text.contains("Offline"));
}

fn parse(args: &[&str]) -> Result<Command, String> {
    parse_args(args.iter().copied().map(str::to_owned))
}

#[test]
fn parses_volunteer_defaults_and_schedule_options() {
    let Command::Volunteer(opts) = parse(&["volunteer", "--workers", "4"]).unwrap() else {
        panic!("expected volunteer command");
    };
    assert_eq!(
        opts,
        Options {
            origin: shpd_seedfinder_cluster::pool::DEFAULT_ORIGIN.to_owned(),
            workers: 4,
            schedule: VolunteerSchedule::default(),
            gpu: GpuOptions::default(),
        }
    );

    let Command::Volunteer(overnight) = parse(&[
        "volunteer",
        "--url",
        "http://127.0.0.1:46000",
        "--workers",
        "2",
        "--days",
        "mon-fri",
        "--hours",
        "22-6",
    ])
    .unwrap() else {
        panic!("expected scheduled volunteer command");
    };
    assert_eq!(overnight.origin, "http://127.0.0.1:46000");
    assert_eq!(overnight.workers, 2);
    assert!(overnight.schedule.enabled && overnight.schedule.days == DayOfWeek::WEEKDAYS);
    assert_eq!(
        (
            overnight.schedule.start.as_str(),
            overnight.schedule.end.as_str()
        ),
        ("22:00", "06:00")
    );

    let Command::Volunteer(days_only) = parse(&["volunteer", "--days", "weekends"]).unwrap() else {
        panic!("expected days-only schedule");
    };
    assert!(days_only.schedule.enabled && days_only.schedule.days == DayOfWeek::WEEKENDS);
    assert_eq!(
        (
            days_only.schedule.start.as_str(),
            days_only.schedule.end.as_str()
        ),
        ("00:00", "00:00")
    );

    let Command::Volunteer(hours_only) = parse(&["volunteer", "--hours", "09:30-17:00"]).unwrap()
    else {
        panic!("expected hours-only schedule");
    };
    assert!(hours_only.schedule.enabled && hours_only.schedule.days == DayOfWeek::ALL);
    assert_eq!(
        (
            hours_only.schedule.start.as_str(),
            hours_only.schedule.end.as_str()
        ),
        ("09:30", "17:00")
    );
    assert!(
        help().contains("seed-seeker volunteer")
            && help().contains("--days")
            && help().contains("--hours")
    );
}

#[test]
fn volunteers_and_room_helpers_take_the_gpu_flags_of_a_search() {
    for (args, mode) in [
        (&[][..], None),
        (&["--no-gpu"], Some(GpuMode::Off)),
        (&["--gpu"], Some(GpuMode::On)),
        (&["--gpu", "off"], Some(GpuMode::Off)),
        (&["--gpu=metal"], Some(GpuMode::Metal)),
        (&["--gpu", "--workers", "1"], Some(GpuMode::On)),
    ] {
        for command in ["volunteer", "--cluster-worker"] {
            let all = [&[command], args].concat();
            let gpu = match parse(&all).unwrap() {
                Command::Volunteer(options) => options.gpu,
                Command::ClusterWorker(options) => options.gpu,
                other => panic!("unexpected {other:?}"),
            };
            assert_eq!(gpu.mode, mode, "{all:?}");
        }
    }
    for args in [&["--gpu", "--no-gpu"][..], &["--gpu", "fast"]] {
        for command in ["volunteer", "--cluster-worker"] {
            assert!(parse(&[&[command], args].concat()).is_err());
        }
    }
}

#[test]
fn rejects_invalid_volunteer_args() {
    assert!(parse(&["volunteer", "--workers", "0"]).is_err());
    assert!(parse(&["volunteer", "--url", "http://example.com"]).is_err());
    assert!(parse(&["volunteer", "--days", "funday"]).is_err());
    assert!(parse(&["volunteer", "--days", "mon", "--days", "tue"]).is_err());
    assert!(parse(&["volunteer", "--hours", "25:00-06:00"]).is_err());
    assert!(parse(&["volunteer", "--hours", "22:00-06:00", "--hours", "1-2"]).is_err());
    assert!(parse(&["volunteer", "--unknown"]).is_err());
}
