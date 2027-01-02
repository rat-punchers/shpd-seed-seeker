use super::guild_opts::{self, controller, controller_online, new_run_id};
use super::{job::Job, relay, switch};
use serde::Deserialize;
use serde_json::{Value, json};
use shpd_seedfinder_cluster::{self as cluster, pool};
use std::time::{Duration, Instant};

#[derive(Default)]
pub enum Role {
    #[default]
    Local,
    Helping,
    Cluster,
    Guild,
    Hosting(Room),
}

pub struct Room {
    id: String,
    title: String,
    enabled: bool,
    listed: bool,
    sent: Option<Instant>,
    run: Option<String>,
}

#[derive(Deserialize)]
struct ShareOptions {
    enabled: bool,
    #[serde(default)]
    listed: bool,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    rotate: bool,
}

impl Room {
    pub(super) const fn new(id: String, title: String, enabled: bool, listed: bool) -> Self {
        Self {
            id,
            title,
            enabled,
            listed: enabled && listed,
            sent: None,
            run: None,
        }
    }

    /// The title, while other people can join the room.
    pub(super) fn shared_title(&self) -> Option<&str> {
        self.enabled.then_some(self.title.as_str())
    }
}

impl Role {
    pub fn change(&mut self, action: &str, input: &str, workers: usize) -> Result<Value, String> {
        if action == "leave" {
            self.leave();
        } else {
            self.ensure_idle()?;
            let next = switch::Next::prepare(action, input, workers)?;
            // Opening a room waits for the relay. Helpers may have joined.
            self.ensure_idle()?;
            self.leave();
            *self = next.start()?;
        }
        self.snapshot()
    }

    fn ensure_idle(&self) -> Result<(), String> {
        switch::blocker(self).map_or(Ok(()), Err)
    }

    fn leave(&mut self) {
        match self {
            Self::Guild => drop(cluster::guild::stop()),
            Self::Helping => drop(cluster::leave()),
            Self::Hosting(_) | Self::Cluster => drop(controller(&json!({"type":"disconnect"}))),
            Self::Local => (),
        }
        *self = Self::Local;
    }

    pub fn share(&mut self, input: &str, job: Option<&Job>) -> Result<Value, String> {
        let Self::Hosting(room) = self else {
            return Err("Open a cloud room first.".into());
        };
        let opts: ShareOptions =
            serde_json::from_str(input).map_err(|_| "Invalid room share settings.")?;
        if let Some(raw) = opts.title {
            let title = pool::sanitize_remote_text(raw.trim(), 80);
            if title.is_empty() {
                return Err("Enter a room title.".into());
            }
            room.title = title;
        }
        room.enabled = opts.enabled;
        room.listed = opts.enabled && opts.listed;
        let searching = job.is_some_and(Job::running);
        if !room.listed {
            room.run = None;
        } else if searching && room.run.is_none() {
            room.run = Some(new_run_id()?);
        }
        let sent = cluster::share_room_options(
            &room.title,
            room.enabled,
            room.listed,
            opts.rotate,
            searching,
            None,
        );
        room.sent = (room.enabled && sent).then(Instant::now);
        self.snapshot()
    }

    pub fn snapshot(&self) -> Result<Value, String> {
        Ok(match self {
            Self::Local => json!({"role":"local"}),
            Self::Cluster => {
                json!({"role":"cluster","stats":controller(&json!({"type":"controller"}))})
            }
            Self::Helping => json!({"role":"helper","stats":cluster::status()}),
            Self::Guild => json!({"role":"guild","stats":cluster::guild::status()}),
            Self::Hosting(room) => {
                let link = if room.enabled {
                    cluster::room_invite()
                        .filter(|(_, listed)| *listed == room.listed)
                        .map(|(token, _)| relay::invitation(&room.id, &token))
                        .transpose()?
                } else {
                    None
                };
                json!({
                    "role": "host", "room": room.id, "enabled": room.enabled,
                    "listed": room.listed, "title": room.title, "link": link,
                    "stats": controller(&json!({"type":"controller"})),
                })
            }
        })
    }

    pub fn prepare(&self, action: &str) -> Result<Option<String>, String> {
        match self {
            Self::Local if action == "start" => Ok(None),
            Self::Helping => Err("Stop helping before searching.".into()),
            Self::Guild => Err("Stop Seed Guild volunteering before searching.".into()),
            Self::Cluster if matches!(action, "start" | "start-cluster") && controller_online() => {
                Ok(None)
            }
            Self::Hosting(room) if action == "start" && controller_online() => {
                if room.listed {
                    new_run_id().map(Some)
                } else {
                    Ok(None)
                }
            }
            Self::Hosting(room)
                if action
                    == (if room.listed {
                        "start-public"
                    } else {
                        "start-invite"
                    })
                    && cluster::room_invite().is_some_and(|(_, listed)| listed == room.listed) =>
            {
                new_run_id().map(Some)
            }
            _ => Err("Check the room connection or stop helping before searching.".into()),
        }
    }

    pub fn configure(&self, input: &str, max_workers: usize) -> Result<Value, String> {
        if matches!(self, Self::Guild) {
            let opts = guild_opts::parse(input, max_workers)?;
            if opts.workers.is_none() && opts.schedule.is_none() {
                return Err("Provide workers or schedule to update.".into());
            }
            let status = cluster::guild::configure(opts.workers, opts.schedule);
            if status.state == "error" {
                return Err(status
                    .error
                    .unwrap_or_else(|| "Invalid Seed Guild settings.".into()));
            }
            return self.snapshot();
        }
        if !matches!(self, Self::Cluster | Self::Hosting(_)) {
            return Err("Connect as a controller first.".into());
        }
        let edit: Value = serde_json::from_str(input).map_err(|_| "Invalid edit.")?;
        if !matches!(
            edit["type"].as_str(),
            Some("local" | "configure" | "forget")
        ) {
            return Err("Invalid edit.".into());
        }
        controller(&edit);
        self.snapshot()
    }

    pub fn started(&mut self, run: Option<String>) {
        if let Self::Hosting(room) = self {
            room.run = run;
            room.sent = None;
        }
    }

    pub fn tick(&mut self, job: Option<&Job>, finished: bool) {
        let Self::Hosting(room) = self else { return };
        if !room.enabled {
            return;
        }
        let ready = cluster::room_invite().is_some_and(|(_, listed)| listed == room.listed);
        let interval = if ready { 30 } else { 3 };
        if !finished
            && room
                .sent
                .is_some_and(|s| s.elapsed() < Duration::from_secs(interval))
        {
            return;
        }
        let job = job.filter(|_| room.run.is_some());
        if ready && job.is_none() {
            return;
        }
        let searching = job.is_some_and(Job::running);
        let summary = (ready && room.listed)
            .then(|| job.map(|j| j.summary(room.run.as_deref().unwrap_or_default())))
            .flatten();
        if cluster::share_room_options(&room.title, true, room.listed, false, searching, summary) {
            room.sent = Some(Instant::now());
            if ready && !searching {
                room.run = None;
            }
        }
    }
}
