use super::{DayOfWeek, LocalWallClock, VolunteerSchedule, parse_days_spec, parse_hours_spec};

fn clock(day: DayOfWeek, hour: u16, minute: u16) -> LocalWallClock {
    LocalWallClock {
        day,
        minute: hour * 60 + minute,
    }
}

#[test]
fn disabled_schedule_is_always_active() {
    let schedule = VolunteerSchedule::default();
    assert!(!schedule.enabled);
    assert!(schedule.is_active_at(clock(DayOfWeek::Wed, 14, 30)));
    assert_eq!(schedule.next_open_at(clock(DayOfWeek::Wed, 14, 30)), None);
    assert_eq!(schedule.summary(), "Always on");
}

#[test]
fn daytime_window_checks_bounds_and_next_open() {
    let schedule = VolunteerSchedule {
        enabled: true,
        days: DayOfWeek::WEEKDAYS.to_vec(),
        start: "09:00".into(),
        end: "17:00".into(),
    }
    .validated()
    .unwrap();

    assert!(!schedule.is_active_at(clock(DayOfWeek::Mon, 8, 59)));
    assert!(schedule.is_active_at(clock(DayOfWeek::Mon, 9, 0)));
    assert!(schedule.is_active_at(clock(DayOfWeek::Fri, 16, 59)));
    assert!(!schedule.is_active_at(clock(DayOfWeek::Fri, 17, 0)));
    assert!(!schedule.is_active_at(clock(DayOfWeek::Sat, 12, 0)));

    assert_eq!(
        schedule.next_open_label_at(clock(DayOfWeek::Mon, 8, 15)),
        Some("09:00".into())
    );
    assert_eq!(
        schedule.next_open_label_at(clock(DayOfWeek::Fri, 17, 0)),
        Some("Mon 09:00".into())
    );
    assert_eq!(schedule.summary(), "Mon–Fri · 09:00–17:00");
}

#[test]
fn overnight_window_wraps_into_next_morning_only_after_selected_days() {
    let schedule = VolunteerSchedule {
        enabled: true,
        days: DayOfWeek::WEEKDAYS.to_vec(),
        start: "22:00".into(),
        end: "06:00".into(),
    }
    .validated()
    .unwrap();

    // Sunday night is NOT selected, so Monday 03:00 is inactive.
    assert!(!schedule.is_active_at(clock(DayOfWeek::Mon, 3, 0)));
    assert_eq!(
        schedule.next_open_label_at(clock(DayOfWeek::Mon, 3, 0)),
        Some("22:00".into())
    );

    // Monday 22:00 opens, spills into Tuesday 05:59, closes at Tuesday 06:00.
    assert!(schedule.is_active_at(clock(DayOfWeek::Mon, 22, 0)));
    assert!(schedule.is_active_at(clock(DayOfWeek::Tue, 5, 59)));
    assert!(!schedule.is_active_at(clock(DayOfWeek::Tue, 6, 0)));

    // Friday 22:00 spills into Saturday 05:59, closes at Saturday 06:00.
    assert!(schedule.is_active_at(clock(DayOfWeek::Sat, 3, 0)));
    assert!(!schedule.is_active_at(clock(DayOfWeek::Sat, 6, 0)));
    assert!(!schedule.is_active_at(clock(DayOfWeek::Sat, 23, 0)));
    assert_eq!(
        schedule.next_open_label_at(clock(DayOfWeek::Sat, 6, 0)),
        Some("Mon 22:00".into())
    );
}

#[test]
fn equal_start_and_end_means_all_day_on_selected_days() {
    let schedule = VolunteerSchedule {
        enabled: true,
        days: DayOfWeek::WEEKENDS.to_vec(),
        start: "00:00".into(),
        end: "00:00".into(),
    }
    .validated()
    .unwrap();

    assert!(!schedule.is_active_at(clock(DayOfWeek::Fri, 23, 59)));
    assert!(schedule.is_active_at(clock(DayOfWeek::Sat, 0, 0)));
    assert!(schedule.is_active_at(clock(DayOfWeek::Sun, 23, 59)));
    assert_eq!(
        schedule.next_open_label_at(clock(DayOfWeek::Fri, 10, 0)),
        Some("Sat 00:00".into())
    );
    assert_eq!(schedule.summary(), "Sat–Sun · all day");

    let non_midnight = VolunteerSchedule {
        enabled: true,
        days: vec![DayOfWeek::Sat],
        start: "19:30".into(),
        end: "19:30".into(),
    }
    .validated()
    .unwrap();
    assert_eq!(
        non_midnight.next_open_label_at(clock(DayOfWeek::Fri, 10, 0)),
        Some("Sat 00:00".into())
    );

    let single_day = VolunteerSchedule {
        enabled: true,
        days: vec![DayOfWeek::Mon],
        start: "09:00".into(),
        end: "17:00".into(),
    }
    .validated()
    .unwrap();
    assert_eq!(
        single_day.next_open_label_at(clock(DayOfWeek::Mon, 18, 0)),
        Some("Mon 09:00".into())
    );
}

#[test]
fn validation_deduplicates_days_and_rejects_bad_inputs() {
    let valid = VolunteerSchedule {
        enabled: true,
        days: vec![DayOfWeek::Fri, DayOfWeek::Mon, DayOfWeek::Fri],
        start: "22:00".into(),
        end: "06:30".into(),
    }
    .validated()
    .unwrap();
    assert_eq!(valid.days, vec![DayOfWeek::Mon, DayOfWeek::Fri]);

    assert!(
        VolunteerSchedule {
            enabled: true,
            days: vec![],
            start: "22:00".into(),
            end: "06:00".into(),
        }
        .validated()
        .is_err()
    );
    assert!(
        VolunteerSchedule {
            enabled: true,
            days: vec![DayOfWeek::Mon],
            start: "24:00".into(),
            end: "06:00".into(),
        }
        .validated()
        .is_err()
    );
}

#[test]
fn parses_cli_day_and_hour_specs() {
    assert_eq!(parse_days_spec("mon-fri").unwrap(), DayOfWeek::WEEKDAYS);
    assert_eq!(parse_days_spec("weekends").unwrap(), DayOfWeek::WEEKENDS);
    assert_eq!(parse_days_spec("all").unwrap(), DayOfWeek::ALL);
    assert_eq!(
        parse_days_spec("fri-mon").unwrap(),
        vec![
            DayOfWeek::Mon,
            DayOfWeek::Fri,
            DayOfWeek::Sat,
            DayOfWeek::Sun
        ]
    );
    assert_eq!(
        parse_days_spec("Wednesday, Mon").unwrap(),
        vec![DayOfWeek::Mon, DayOfWeek::Wed]
    );
    assert!(parse_days_spec("").is_err());
    assert!(parse_days_spec("funday").is_err());

    assert_eq!(
        parse_hours_spec("22:00-06:00").unwrap(),
        ("22:00".to_owned(), "06:00".to_owned())
    );
    assert_eq!(
        parse_hours_spec("22-6").unwrap(),
        ("22:00".to_owned(), "06:00".to_owned())
    );
    assert_eq!(
        parse_hours_spec("9:30-17:45").unwrap(),
        ("09:30".to_owned(), "17:45".to_owned())
    );
    assert!(parse_hours_spec("25:00-06:00").is_err());
    assert!(parse_hours_spec("22:00").is_err());
    assert!(parse_hours_spec("22:00-06:00-08:00").is_err());
}
