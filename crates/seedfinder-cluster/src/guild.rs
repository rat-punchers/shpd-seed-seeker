//! Process-wide Seed Guild volunteer lifecycle shared by all native apps and `serve`.

use crate::pool::{self, PoolSettings, PoolStats};
use crate::schedule::{LocalWallClock, VolunteerSchedule};
use crate::wire;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{self, Thread};

/// Live Seed Guild volunteer snapshot exposed to all native frontends and `serve`.
///
/// Match counts are intentionally omitted because pool work includes hidden test
/// packets whose matches would be misleading to display.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildSnapshot {
    pub state: &'static str,
    pub origin: String,
    pub workers: usize,
    pub volunteers: usize,
    pub searches: usize,
    pub tested: u64,
    pub packets: u64,
    pub rate: f64,
    pub schedule: VolunteerSchedule,
    pub next_window: Option<String>,
    pub error: Option<String>,
}

impl GuildSnapshot {
    #[must_use]
    pub fn idle() -> Self {
        Self {
            state: "idle",
            origin: String::new(),
            workers: 0,
            volunteers: 0,
            searches: 0,
            tested: 0,
            packets: 0,
            rate: 0.0,
            schedule: VolunteerSchedule::default(),
            next_window: None,
            error: None,
        }
    }

    pub(crate) fn error(message: impl Into<String>) -> Self {
        Self {
            state: "error",
            error: Some(message.into()),
            ..Self::idle()
        }
    }

    fn apply(&mut self, s: &PoolStats) {
        (self.state, self.workers, self.volunteers, self.searches) =
            (s.state, s.workers, s.volunteers, s.searches);
        (self.tested, self.packets, self.rate) = (s.tested, s.packets, s.rate);
        self.schedule = s.schedule.clone();
        self.next_window.clone_from(&s.next_window);
        self.error.clone_from(&s.error);
    }
}

pub(crate) struct GuildControl {
    stopped: AtomicBool,
    settings: Arc<Mutex<PoolSettings>>,
    view: Mutex<GuildSnapshot>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl GuildControl {
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    pub(crate) fn view(&self) -> MutexGuard<'_, GuildSnapshot> {
        lock(&self.view)
    }
}

pub(crate) struct GuildVolunteer {
    control: Arc<GuildControl>,
    stop: Arc<AtomicBool>,
    thread: Thread,
}

impl GuildVolunteer {
    pub(crate) fn active(&self) -> bool {
        !matches!(self.control.view().state, "idle" | "error")
    }

    pub(crate) fn stop(&self) {
        self.control.stopped.store(true, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
        self.thread.unpark();
    }
}

fn check_workers(workers: usize) -> Result<(), String> {
    if (1..=wire::MAX_WORKERS).contains(&workers) {
        Ok(())
    } else {
        Err(format!(
            "Workers must be between 1 and {}.",
            wire::MAX_WORKERS
        ))
    }
}

/// Start volunteering for the Seed Guild pool. Mutually exclusive with room
/// helping and controller roles.
#[must_use]
pub fn start(
    origin: Option<&str>,
    workers: usize,
    schedule: Option<VolunteerSchedule>,
) -> GuildSnapshot {
    start_with_clock(origin, workers, schedule, LocalWallClock::now)
}

pub(crate) fn start_with_clock(
    origin: Option<&str>,
    workers: usize,
    schedule: Option<VolunteerSchedule>,
    clock: impl FnMut() -> LocalWallClock + Send + 'static,
) -> GuildSnapshot {
    start_inner(origin, workers, schedule, clock).unwrap_or_else(GuildSnapshot::error)
}

fn start_inner(
    origin: Option<&str>,
    workers: usize,
    schedule: Option<VolunteerSchedule>,
    mut clock: impl FnMut() -> LocalWallClock + Send + 'static,
) -> Result<GuildSnapshot, String> {
    let mut current = crate::current();
    if current
        .controller
        .as_ref()
        .is_some_and(crate::controller::Controller::active)
    {
        return Err("Disconnect the controller before volunteering for Seed Guild.".into());
    }
    if current
        .active
        .as_ref()
        .is_some_and(|h| h.control.view().state != "error")
    {
        return Err("Stop helping the current room before volunteering for Seed Guild.".into());
    }
    if let Some(view) = current.guild.as_ref().map(|g| g.control.view())
        && view.state != "error"
    {
        return Ok(view.clone());
    }
    check_workers(workers)?;
    let origin = origin
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(pool::DEFAULT_ORIGIN)
        .to_owned();
    pool::pool_ws_url(&origin).map_err(str::to_owned)?;
    let schedule = schedule.unwrap_or_default().validated()?;
    let settings = Arc::new(Mutex::new(PoolSettings {
        workers,
        schedule: schedule.clone(),
    }));
    let now = clock();
    let active_now = schedule.is_active_at(now);
    let view = GuildSnapshot {
        state: if active_now {
            "connecting"
        } else {
            "scheduled"
        },
        origin: origin.clone(),
        workers,
        next_window: (!active_now)
            .then(|| schedule.next_open_label_at(now))
            .flatten(),
        schedule,
        ..GuildSnapshot::idle()
    };
    let control = Arc::new(GuildControl {
        stopped: AtomicBool::new(false),
        settings: Arc::clone(&settings),
        view: Mutex::new(view.clone()),
    });
    let stop = Arc::new(AtomicBool::new(false));
    let (done, finished) = mpsc::channel();
    let (shared, stop_flag) = (Arc::clone(&control), Arc::clone(&stop));
    let handle = thread::Builder::new()
        .name("seed-guild".into())
        .spawn(move || {
            let shared_run = Arc::clone(&shared);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                pool::run_volunteer_controlled(
                    &origin,
                    None,
                    &settings,
                    &stop_flag,
                    clock,
                    |stats| {
                        if !shared_run.stopped() {
                            shared_run.view().apply(stats);
                        }
                    },
                )
            }));
            if !shared.stopped()
                && let Some(error) = match outcome {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(pool::sanitize_remote_text(&error, 200)),
                    Err(_) => Some("Seed Guild volunteer stopped unexpectedly.".to_owned()),
                }
            {
                let mut view = shared.view();
                (view.state, view.error, view.rate, view.next_window) =
                    ("error", Some(error), 0.0, None);
            }
            let _ = done.send(());
        })
        .map_err(|_| "Could not start the Seed Guild volunteer thread.".to_owned())?;
    (current.controller, current.active) = (None, None);
    current.guild = Some(GuildVolunteer {
        control,
        stop,
        thread: handle.thread().clone(),
    });
    current.finished = Some(finished);
    Ok(view)
}

/// Update worker count and/or schedule while Seed Guild volunteering is active.
#[must_use]
pub fn configure(workers: Option<usize>, schedule: Option<VolunteerSchedule>) -> GuildSnapshot {
    let current = crate::current();
    let Some(guild) = &current.guild else {
        return GuildSnapshot::idle();
    };
    if !guild.active() {
        return guild.control.view().clone();
    }
    if let Some(count) = workers
        && let Err(err) = check_workers(count)
    {
        return GuildSnapshot::error(err);
    }
    let validated = match schedule.map(VolunteerSchedule::validated).transpose() {
        Ok(schedule) => schedule,
        Err(message) => return GuildSnapshot::error(message),
    };
    let (new_workers, new_schedule) = {
        let mut settings = lock(&guild.control.settings);
        if let Some(count) = workers {
            settings.workers = count;
        }
        if let Some(sched) = validated {
            settings.schedule = sched;
        }
        (settings.workers, settings.schedule.clone())
    };
    let snapshot = {
        let mut view = guild.control.view();
        (view.workers, view.schedule) = (new_workers, new_schedule);
        view.clone()
    };
    guild.thread.unpark();
    snapshot
}

/// Read the current Seed Guild volunteer snapshot without waiting for the network.
#[must_use]
pub fn status() -> GuildSnapshot {
    crate::current()
        .guild
        .as_ref()
        .map_or_else(GuildSnapshot::idle, |guild| guild.control.view().clone())
}

/// Stop Seed Guild volunteering without blocking a UI thread.
#[must_use]
pub fn stop() -> GuildSnapshot {
    crate::current().stop_guild();
    GuildSnapshot::idle()
}
