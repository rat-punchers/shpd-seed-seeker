//! Move between roles. An idle role is left automatically. Anything another
//! person relies on must be stopped explicitly.

use serde_json::{Value, json};
use shpd_seedfinder_cluster::{self as cluster, pool};

use super::community::{Role, Room};
use super::guild_opts::{self, GuildOptions, controller, join_helper};
use super::relay;

const DEFAULT_ROOM_TITLE: &str = "Community seed hunt";

/// A checked request. Preparing one never changes the current role, so a typo
/// or an unreachable relay leaves it running.
pub(super) enum Next {
    Cluster(Value),
    Help {
        address: String,
        name: String,
        workers: usize,
    },
    Volunteer {
        origin: String,
        options: GuildOptions,
        workers: usize,
    },
    Room {
        room: Room,
        link: String,
    },
}

impl Next {
    pub fn prepare(action: &str, input: &str, workers: usize) -> Result<Self, String> {
        match action {
            "host" | "control" => guild_opts::cluster_command(action, input).map(Self::Cluster),
            "assist" => {
                let d: Value =
                    serde_json::from_str(input).map_err(|_| "Invalid helper settings.")?;
                let limit = d["workers"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| (1..=workers).contains(n))
                    .ok_or("Invalid worker limit.")?;
                Self::help(
                    d["address"].as_str().unwrap_or_default(),
                    d["name"].as_str().unwrap_or_default(),
                    limit,
                )
            }
            "join" => {
                let data: Value = serde_json::from_str(input).map_err(|_| "Invalid invitation.")?;
                let (room, token) = relay::keys(&data, "joinToken")?;
                let link = relay::invitation(&room, &token)?;
                Self::help(&link, "Seed Seeker", workers.min(64))
            }
            "volunteer" => Ok(Self::Volunteer {
                origin: relay::origin()?,
                options: guild_opts::parse(input, workers)?,
                workers,
            }),
            "cloud-room" => {
                let raw = serde_json::from_str::<Value>(input.trim())
                    .ok()
                    .and_then(|v| v["title"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| input.trim().to_owned());
                let mut title = pool::sanitize_remote_text(&raw, 80);
                if title.is_empty() {
                    title = DEFAULT_ROOM_TITLE.into();
                }
                Self::room(title, false, false)
            }
            "public" | "invite" => {
                let title = pool::sanitize_remote_text(input.trim(), 80);
                if title.is_empty() {
                    return Err("Enter a room title.".into());
                }
                Self::room(title, true, action == "public")
            }
            _ => Err("Unknown community action.".into()),
        }
    }

    fn help(address: &str, name: &str, workers: usize) -> Result<Self, String> {
        cluster::check_join(address, name, workers)?;
        Ok(Self::Help {
            address: address.into(),
            name: name.into(),
            workers,
        })
    }

    fn room(title: String, enabled: bool, listed: bool) -> Result<Self, String> {
        let (id, link) = relay::create()?;
        let room = Room::new(id, title, enabled, listed);
        Ok(Self::Room { room, link })
    }

    pub fn start(self) -> Result<Role, String> {
        match self {
            Self::Cluster(command) => {
                guild_opts::start_cluster(&command)?;
                Ok(Role::Cluster)
            }
            Self::Help {
                address,
                name,
                workers,
            } => {
                join_helper(&address, &name, workers)?;
                Ok(Role::Helping)
            }
            Self::Volunteer {
                origin,
                options,
                workers,
            } => {
                let status = cluster::guild::start(
                    Some(&origin),
                    options.workers.unwrap_or(workers),
                    options.schedule,
                );
                if status.state == "error" {
                    return Err(status
                        .error
                        .unwrap_or_else(|| "Could not start Seed Guild volunteering.".into()));
                }
                Ok(Role::Guild)
            }
            Self::Room { room, link } => {
                guild_opts::start_cluster(&json!({"type":"control","link":link}))?;
                Ok(Role::Hosting(room))
            }
        }
    }
}

/// Why the current role cannot be left automatically, and what to stop.
pub(super) fn blocker(role: &Role) -> Option<String> {
    let shared = match role {
        Role::Local => return None,
        Role::Helping => {
            return (!matches!(cluster::status().state, "idle" | "error"))
                .then(|| "This host is helping another device. Choose Stop helping first.".into());
        }
        Role::Guild => {
            return (!matches!(cluster::guild::status().state, "idle" | "error")).then(|| {
                "This host is volunteering for the Seed Guild. Choose Stop under Seed Guild first."
                    .into()
            });
        }
        Role::Cluster => None,
        Role::Hosting(room) => room.shared_title(),
    };
    controller_blocker(shared, &controller(&json!({"type":"controller"})))
}

fn controller_blocker(shared: Option<&str>, view: &Value) -> Option<String> {
    // The connection has ended for good, so there is nothing left to stop.
    if matches!(view["state"].as_str(), Some("idle" | "error")) {
        return None;
    }
    if let Some(title) = shared {
        return Some(format!(
            "Your room “{title}” is shared. Choose Disconnect to close it first."
        ));
    }
    let peers = view["peers"].as_array().map_or(&[][..], Vec::as_slice);
    // A dropped connection marks every helper offline, but the relay or
    // external cluster may still hold them.
    if view["state"] == "reconnecting" && !peers.is_empty() {
        return Some(
            "The cluster is reconnecting and may still have helpers. Wait, or choose \
             Disconnect first."
                .into(),
        );
    }
    let helpers = match peers.iter().filter(|p| p["online"] == true).count() {
        0 => return None,
        1 => "1 helper is".to_owned(),
        n => format!("{n} helpers are"),
    };
    Some(format!(
        "{helpers} connected to this host. Choose Disconnect to stop hosting first."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(state: &str, online: &[bool]) -> Value {
        let peers: Vec<_> = online.iter().map(|on| json!({"online": on})).collect();
        json!({"state": state, "peers": peers})
    }

    #[test]
    fn idle_controllers_are_left_and_connected_helpers_are_kept() {
        for idle in [
            view("connecting", &[]),
            view("online", &[]),
            view("online", &[false]),
            view("reconnecting", &[]),
            view("error", &[false]),
        ] {
            assert_eq!(controller_blocker(None, &idle), None, "{idle}");
        }
        let one = controller_blocker(None, &view("online", &[true, false])).unwrap();
        assert!(one.starts_with("1 helper is connected") && one.contains("Disconnect"));
        let two = controller_blocker(None, &view("online", &[true, true])).unwrap();
        assert!(two.starts_with("2 helpers are connected"));
        let offline = controller_blocker(None, &view("reconnecting", &[false])).unwrap();
        assert!(offline.contains("reconnecting"));
    }

    #[test]
    fn only_shared_cloud_rooms_are_kept_without_helpers() {
        let room = |enabled| Room::new("id".into(), "Hunt".into(), enabled, false);
        let online = view("online", &[]);
        assert_eq!(
            controller_blocker(room(false).shared_title(), &online),
            None
        );
        let shared = room(true);
        let message = controller_blocker(shared.shared_title(), &online).unwrap();
        assert!(message.contains("“Hunt” is shared") && message.contains("Disconnect"));
        let ended = view("error", &[]);
        assert_eq!(controller_blocker(shared.shared_title(), &ended), None);
    }

    #[test]
    fn invalid_requests_are_rejected_before_anything_is_left() {
        for (action, input) in [
            ("host", r#"{"host":"8.8.8.8","port":0}"#),
            ("host", r#"{"host":"127.0.0.1","port":65536}"#),
            ("control", "http://127.0.0.1:1/"),
            (
                "assist",
                r#"{"address":"8.8.8.8:1","name":"Desk","workers":1}"#,
            ),
            (
                "assist",
                r#"{"address":"127.0.0.1:1","name":"Desk","workers":9}"#,
            ),
            ("join", "{}"),
            ("volunteer", r#"{"workers":9}"#),
            ("public", " "),
            ("other", ""),
        ] {
            assert!(Next::prepare(action, input, 2).is_err(), "{action} {input}");
        }
    }
}
