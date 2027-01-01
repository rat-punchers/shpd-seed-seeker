//! Display public controller snapshot fields and parse interactive commands.

use crate::Palette;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

pub(super) const COMMANDS: &str = "Commands: list, enable ID|local, disable ID|local, workers ID N, forget ID, start, stop (or Ctrl+C)";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    pub state: String,
    #[serde(default)]
    pub hosting: bool,
    origin: Option<String>,
    error: Option<String>,
    local: bool,
    waiting: bool,
    tested: u64,
    matches: u64,
    rate: f64,
    local_rate: f64,
    peers: Vec<Peer>,
}

#[derive(Deserialize)]
struct Peer {
    id: String,
    name: String,
    enabled: bool,
    online: bool,
    workers: usize,
    capacity: usize,
    active: usize,
    tested: u64,
    matches: u64,
    rate: f64,
    error: Option<String>,
}

pub(super) fn request(action: &Value) -> Result<Snapshot, String> {
    let bytes = shpd_seedfinder_cluster::command(action.to_string().as_bytes());
    Snapshot::decode(&bytes)
}

impl Snapshot {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let view: Self =
            serde_json::from_slice(bytes).map_err(|_| "invalid controller response")?;
        if matches!(view.state.as_str(), "idle" | "error") {
            return Err(view
                .error
                .unwrap_or_else(|| "controller disconnected".to_owned()));
        }
        Ok(view)
    }

    pub fn summary(&self, colors: Palette) -> String {
        let Palette {
            title,
            label,
            value,
            accent,
            warning,
            reset,
            ..
        } = colors;
        let origin = colors.paint(colors.shattered, self.origin.as_deref().unwrap_or_default());
        let header = if self.hosting && self.state == "online" {
            format!("{title}Hosting on{reset} {origin} (broadcasting on LAN)")
        } else {
            format!(
                "{title}Controller{reset} {} · {origin}",
                colors.state(&self.state)
            )
        };
        let mut text = format!(
            "{header} · local {} ({accent}{:.1} seeds/s{reset}) · {accent}{:.1} seeds/s{reset} total · {value}{}{reset} tested · {} matches · {label}helpers:{reset} {value}{}{reset}",
            colors.state(if self.local { "on" } else { "off" }),
            self.local_rate,
            self.rate,
            self.tested,
            colors.paint(colors.shattered, self.matches),
            self.peers.len(),
        );
        if let Some(error) = &self.error {
            write!(text, " · {warning}local worker: {error}{reset}").unwrap();
        }
        if self.waiting {
            write!(text, " · {warning}waiting for workers{reset}").unwrap();
        }
        for peer in &self.peers {
            write!(
                text,
                "\n{label}Helper {}{reset} · {title}{}{reset} · {} · {} · {value}{}/{}{reset} workers ({} active) · {}",
                peer.id.escape_debug(), peer.name.escape_debug(),
                colors.state(if peer.online { "online" } else { "offline" }),
                colors.state(if peer.enabled { "enabled" } else { "disabled" }),
                peer.workers, peer.capacity, peer.active, colors.totals(peer.rate,peer.tested,peer.matches),
            ).unwrap();
            if let Some(error) = &peer.error {
                write!(text, " · {warning}{error}{reset}").unwrap();
            }
        }
        text
    }

    pub fn action(&self, command: &str) -> Result<Value, &'static str> {
        let args: Vec<_> = command.split_whitespace().collect();
        let id = match args.as_slice() {
            [action @ ("enable" | "disable"), "local"] => {
                return Ok(json!({"type":"local","enabled":*action == "enable"}));
            }
            ["enable" | "disable" | "forget", id] | ["workers", id, _] => *id,
            _ => return Err(COMMANDS),
        };
        let peer = self
            .peers
            .iter()
            .find(|p| p.id == id)
            .ok_or("Unknown helper ID. Use list to see helpers.")?;
        // The roster may predate the preceding command. Only send the edit.
        match args[0] {
            "forget" => Ok(json!({"type":"forget","id":id})),
            "workers" => {
                let workers = args[2]
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=peer.capacity).contains(n))
                    .ok_or("Choose a worker count between 1 and the helper's capacity.")?;
                Ok(json!({"type":"configure","id":id,"workers":workers}))
            }
            action => Ok(json!({"type":"configure","id":id,"enabled":action == "enable"})),
        }
    }
}
