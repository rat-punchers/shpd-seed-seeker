use super::{connect, listen, receive, send, session};
use crate::{DayOfWeek, LocalWallClock, VolunteerSchedule, command, guild, join, shutdown};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(8);

fn wait_guild_state(expected: &str) -> crate::GuildSnapshot {
    let start = Instant::now();
    loop {
        let snap = guild::status();
        if snap.state == expected {
            return snap;
        }
        assert!(start.elapsed() < WAIT, "expected {expected}, got {snap:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn guild_pauses_outside_schedule_connects_when_window_opens_and_disconnects_on_close() {
    let _session = session();
    let (listener, origin) = listen();
    // Schedule: Mon–Fri 22:00–06:00 (overnight).
    let schedule = VolunteerSchedule {
        enabled: true,
        days: DayOfWeek::WEEKDAYS.to_vec(),
        start: "22:00".into(),
        end: "06:00".into(),
    };
    let clock = Arc::new(Mutex::new(LocalWallClock {
        day: DayOfWeek::Mon,
        minute: 21 * 60 + 55, // 21:55 — outside window
    }));
    let clock_reader = Arc::clone(&clock);
    let initial = guild::start_with_clock(Some(&origin), 2, Some(schedule), move || {
        *clock_reader.lock().unwrap()
    });
    assert_eq!(initial.state, "scheduled");
    assert_eq!(initial.next_window.as_deref(), Some("22:00"));
    assert_eq!(initial.workers, 2);

    // Must not open any socket while paused outside the schedule window.
    thread::sleep(Duration::from_millis(80));
    assert!(listener.accept().is_err());

    // Mutual exclusion: room join and controller are rejected while guild is active (even scheduled).
    assert_eq!(join(&origin, "Desk", 1).state, "error");
    let ctrl = serde_json::from_slice::<Value>(&command(
        br#"{"type":"host","host":"127.0.0.1","port":0}"#,
    ))
    .unwrap();
    assert_eq!(ctrl["state"], "error");

    // Advance clock to Mon 22:00 -> opens window and connects immediately on next tick.
    clock.lock().unwrap().minute = 22 * 60;
    let mut ws = connect(&listener);
    let hello = receive(&mut ws);
    assert_eq!(hello["type"], "volunteer");
    assert_eq!(hello["cores"], 2);
    send(
        &mut ws,
        &json!({"type":"welcome","volunteers":3,"searches":0}),
    );
    let standby = wait_guild_state("standby");
    assert_eq!(standby.volunteers, 3);
    assert_eq!(standby.next_window, None);

    // Live worker update during consecutive assignments finishes the active packet,
    // does not start a second queued packet on the old connection, and reconnects
    // with the updated worker count.
    send(
        &mut ws,
        &json!({
            "type": "work",
            "jobId": "job-reconfig",
            "leaseId": 1,
            "startSeed": 0,
            "endSeedExclusive": 64,
            "queryJson": "{\"max_depth\":1,\"requirements\":[{\"item\":\"throwing_spear\",\"upgrade\":{\"at_least\":2}}]}"
        }),
    );
    let reconfigured = guild::configure(Some(4), None);
    assert_eq!(reconfigured.workers, 4);
    let done = receive(&mut ws);
    assert_eq!(done["type"], "done");
    assert_eq!(done["leaseId"], 1);
    let _ = ws.send(tungstenite::Message::Text(
        json!({
            "type": "work",
            "jobId": "job-reconfig",
            "leaseId": 2,
            "startSeed": 64,
            "endSeedExclusive": 128
        })
        .to_string()
        .into(),
    ));
    let mut ws2 = connect(&listener);
    let hello2 = receive(&mut ws2);
    assert_eq!(hello2["cores"], 4);
    send(
        &mut ws2,
        &json!({"type":"welcome","volunteers":4,"searches":1}),
    );
    let working = wait_guild_state("working");
    assert_eq!(working.workers, 4);
    assert_eq!(working.searches, 1);

    // Advance clock to Tue 06:00 -> closes overnight window, disconnects, enters scheduled state.
    {
        let mut c = clock.lock().unwrap();
        c.day = DayOfWeek::Tue;
        c.minute = 6 * 60;
    }
    let paused = wait_guild_state("scheduled");
    assert_eq!(paused.next_window.as_deref(), Some("22:00"));
    assert_eq!(paused.rate, 0.0);

    // Live schedule update disabling the schedule resumes immediately.
    let _ = guild::configure(
        None,
        Some(VolunteerSchedule {
            enabled: false,
            ..VolunteerSchedule::default()
        }),
    );
    let mut ws3 = connect(&listener);
    assert_eq!(receive(&mut ws3)["type"], "volunteer");
    send(
        &mut ws3,
        &json!({"type":"welcome","volunteers":1,"searches":0}),
    );
    wait_guild_state("standby");

    assert_eq!(shutdown().state, "idle");
    assert_eq!(guild::status().state, "idle");
}

#[test]
fn command_json_validates_guild_requests() {
    let _session = session();
    let bad =
        serde_json::from_slice::<Value>(&command(br#"{"type":"guildStart","workers":0}"#)).unwrap();
    assert_eq!(bad["state"], "error");

    let empty_days = serde_json::from_slice::<Value>(&command(
        br#"{"type":"guildStart","workers":1,"schedule":{"enabled":true,"days":[],"start":"22:00","end":"06:00"}}"#,
    ))
    .unwrap();
    assert_eq!(empty_days["state"], "error");

    let status = serde_json::from_slice::<Value>(&command(br#"{"type":"guildStatus"}"#)).unwrap();
    assert_eq!(status["state"], "idle");

    let stop = serde_json::from_slice::<Value>(&command(br#"{"type":"guildStop"}"#)).unwrap();
    assert_eq!(stop["state"], "idle");
}
