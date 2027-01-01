//! JSON command router shared by all GUI frontends.

use crate::{
    GuildSnapshot, Snapshot, VolunteerSchedule, controller, discover, guild, hub, join, leave,
    shutdown, status,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Command {
    Join {
        #[serde(alias = "link")]
        address: String,
        name: String,
        capacity: usize,
    },
    GuildStart {
        origin: Option<String>,
        workers: usize,
        schedule: Option<VolunteerSchedule>,
    },
    GuildConfigure {
        workers: Option<usize>,
        schedule: Option<VolunteerSchedule>,
    },
    GuildStatus,
    GuildStop,
    Discover,
    Status,
    Leave,
    Shutdown,
    SuggestHost,
}

fn command_type(request: &[u8]) -> Option<String> {
    let value = serde_json::from_slice::<serde_json::Value>(request).ok()?;
    value
        .get("type")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// JSON interface shared by all GUI frontends, documented in
/// `docs/cluster-protocol.md`. No request contents are echoed in errors.
#[must_use]
pub fn command(request: &[u8]) -> Vec<u8> {
    let view = match serde_json::from_slice(request) {
        Ok(Command::Join {
            address,
            name,
            capacity,
        }) => join(&address, &name, capacity),
        Ok(Command::GuildStart {
            origin,
            workers,
            schedule,
        }) => {
            return serde_json::to_vec(&guild::start(origin.as_deref(), workers, schedule))
                .unwrap_or_default();
        }
        Ok(Command::GuildConfigure { workers, schedule }) => {
            return serde_json::to_vec(&guild::configure(workers, schedule)).unwrap_or_default();
        }
        Ok(Command::GuildStatus) => {
            return serde_json::to_vec(&guild::status()).unwrap_or_default();
        }
        Ok(Command::GuildStop) => {
            return serde_json::to_vec(&guild::stop()).unwrap_or_default();
        }
        Ok(Command::Discover) => {
            return serde_json::to_vec(&serde_json::json!({ "hosts": discover() }))
                .unwrap_or_default();
        }
        Ok(Command::Status) => status(),
        Ok(Command::Leave) => leave(),
        Ok(Command::Shutdown) => shutdown(),
        Ok(Command::SuggestHost) => {
            return serde_json::to_vec(&serde_json::json!({
                "host": hub::suggested_host(),
                "port": hub::DEFAULT_PORT,
            }))
            .unwrap_or_default();
        }
        Err(_) => {
            return match command_type(request).as_deref() {
                Some("guildStart" | "guildConfigure" | "guildStatus" | "guildStop") => {
                    serde_json::to_vec(&GuildSnapshot::error("Invalid Seed Guild request."))
                        .unwrap_or_default()
                }
                Some("join" | "discover" | "status" | "leave" | "shutdown") => {
                    serde_json::to_vec(&Snapshot::error("Invalid cluster request."))
                        .unwrap_or_default()
                }
                _ => controller::command(request),
            };
        }
    };
    serde_json::to_vec(&view).unwrap_or_default()
}
