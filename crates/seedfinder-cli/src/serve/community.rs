use super::{job::Job, relay};
use serde::Deserialize;
use serde_json::{Value, json};
use shpd_seedfinder_cluster::{self as cluster, VolunteerSchedule, pool};
use std::fmt::Write as _;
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
    listed: bool,
    sent: Option<Instant>,
    // Only searches explicitly started in this room may be published.
    run: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuildOptions {
    workers: Option<usize>,
    schedule: Option<VolunteerSchedule>,
}

fn controller(command: &Value) -> Value {
    serde_json::from_slice(&cluster::command(command.to_string().as_bytes())).unwrap_or_default()
}

fn parse_guild_options(input: &str, max_workers: usize) -> Result<GuildOptions, String> {
    if input.trim().is_empty() {
        return Ok(GuildOptions::default());
    }
    let opts: GuildOptions =
        serde_json::from_str(input.trim()).map_err(|_| "Invalid Seed Guild settings.")?;
    if opts
        .workers
        .is_some_and(|n| !(1..=max_workers).contains(&n))
    {
        return Err(format!("Worker count must be between 1 and {max_workers}."));
    }
    let schedule = opts
        .schedule
        .map(VolunteerSchedule::validated)
        .transpose()?;
    Ok(GuildOptions {
        workers: opts.workers,
        schedule,
    })
}

impl Role {
    pub fn change(&mut self, action: &str, input: &str, workers: usize) -> Result<Value, String> {
        if action == "leave" {
            match self {
                Self::Guild => drop(cluster::guild::stop()),
                Self::Helping => drop(cluster::leave()),
                Self::Hosting(_) | Self::Cluster => drop(controller(&json!({"type":"disconnect"}))),
                Self::Local => (),
            }
            *self = Self::Local;
            return self.snapshot();
        }
        if !matches!(self, Self::Local) {
            return Err("Leave the current room or stop helping first.".into());
        }
        *self = match action {
            "host" | "control" => {
                let command = if action == "host" {
                    let data: Value =
                        serde_json::from_str(input).map_err(|_| "Invalid cluster settings.")?;
                    let host = data["host"].as_str().ok_or("Enter a bind IPv4.")?;
                    let port = data["port"]
                        .as_u64()
                        .filter(|n| *n <= 65535)
                        .ok_or("Invalid port.")?;
                    json!({"type":"host","host":host,"port":port})
                } else {
                    json!({"type":"control","link":input.trim()})
                };
                if let Some(error) = controller(&command)["error"].as_str() {
                    return Err(error.into());
                }
                Self::Cluster
            }
            "assist" => {
                let data: Value =
                    serde_json::from_str(input).map_err(|_| "Invalid helper settings.")?;
                let limit = data["workers"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| (1..=workers).contains(n))
                    .ok_or("Invalid worker limit.")?;
                let status = cluster::join(
                    data["address"].as_str().unwrap_or_default(),
                    data["name"].as_str().unwrap_or_default(),
                    limit,
                );
                if let Some(error) = status.error {
                    return Err(error);
                }
                Self::Helping
            }
            "join" => {
                let data: Value = serde_json::from_str(input).map_err(|_| "Invalid invitation.")?;
                let (room, token) = relay::keys(&data, "joinToken")?;
                let status = cluster::join(
                    &relay::invitation(&room, &token)?,
                    "Seed Seeker",
                    workers.min(64),
                );
                if let Some(error) = status.error {
                    return Err(error);
                }
                Self::Helping
            }
            "volunteer" => Self::start_guild(input, workers)?,
            "public" | "invite" => {
                let title = pool::sanitize_remote_text(input.trim(), 40);
                if title.is_empty() {
                    return Err("Enter a room title.".into());
                }
                let (id, link) = relay::create()?;
                if let Some(error) =
                    controller(&json!({"type":"control","link":link}))["error"].as_str()
                {
                    return Err(error.into());
                }
                Self::Hosting(Room {
                    id,
                    title,
                    listed: action == "public",
                    sent: None,
                    run: None,
                })
            }
            _ => return Err("Unknown community action.".into()),
        };
        self.snapshot()
    }

    fn start_guild(input: &str, workers: usize) -> Result<Self, String> {
        let opts = parse_guild_options(input, workers)?;
        let status = cluster::guild::start(
            Some(&relay::origin()?),
            opts.workers.unwrap_or(workers),
            opts.schedule,
        );
        if status.state == "error" {
            return Err(status
                .error
                .unwrap_or_else(|| "Could not start Seed Guild volunteering.".into()));
        }
        Ok(Self::Guild)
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
                let link = cluster::room_invite()
                    .filter(|(_, listed)| *listed == room.listed)
                    .map(|(token, _)| relay::invitation(&room.id, &token))
                    .transpose()?;
                json!({"role":"host","title":room.title,"listed":room.listed,"link":link,
                    "stats":controller(&json!({"type":"controller"}))})
            }
        })
    }

    pub fn prepare(&self, action: &str) -> Result<Option<String>, String> {
        match self {
            Self::Local if action == "start" => Ok(None),
            Self::Cluster
                if action == "start-cluster"
                    && controller(&json!({"type":"controller"}))["state"] == "online" =>
            {
                Ok(None)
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
                let mut bytes = [0; 18];
                getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
                let mut id = String::new();
                for b in bytes {
                    write!(id, "{b:02x}").unwrap();
                }
                Ok(Some(id))
            }
            _ => Err("Check the room connection or stop helping before searching.".into()),
        }
    }

    pub fn configure(&self, input: &str, max_workers: usize) -> Result<Value, String> {
        if matches!(self, Self::Guild) {
            let opts = parse_guild_options(input, max_workers)?;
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
        if cluster::share_room(&room.title, room.listed, searching, summary) {
            room.sent = Some(Instant::now());
            if ready && !searching {
                room.run = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_guild_options;
    use shpd_seedfinder_cluster::schedule::DayOfWeek;

    #[test]
    fn parses_and_validates_guild_options() {
        assert_eq!(
            parse_guild_options("", 4).map(|o| (o.workers, o.schedule)),
            Ok((None, None))
        );
        let full = parse_guild_options(
            r#"{"workers":2,"schedule":{"enabled":true,"days":["fri","mon"],"start":"22:00","end":"06:00"}}"#,
            4,
        )
        .unwrap();
        let sched = full.schedule.unwrap();
        assert_eq!(full.workers, Some(2));
        assert!(sched.enabled && sched.days == vec![DayOfWeek::Mon, DayOfWeek::Fri]);
        assert!(parse_guild_options(r#"{"workers":5}"#, 4).is_err());
        assert!(parse_guild_options(r#"{"workers":0}"#, 4).is_err());
        assert!(parse_guild_options(r#"{"schedule":{"enabled":true,"days":[]}}"#, 4).is_err());
    }
}
