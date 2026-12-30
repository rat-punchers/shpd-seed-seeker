//! Display only public snapshot fields. Invitations are shown separately on request.

use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

pub(super) const COMMANDS: &str = "Commands: invite, revoke, list, enable ID|local, disable ID|local, workers ID N, forget ID, start, stop (or Ctrl+C)";
pub(super) const INVITE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_PEERS: usize = 16;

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
    pub invite: Option<Invitation>,
    peers: Vec<Peer>,
}

#[derive(Deserialize)]
pub(super) struct Invitation {
    pub link: String,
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

    pub fn summary(&self) -> String {
        let origin = self.origin.as_deref().unwrap_or_default();
        let header = if self.hosting && self.state == "online" {
            format!("Hosting on {origin}")
        } else {
            format!("Controller {} · {origin}", self.state)
        };
        let mut text = format!(
            "{header} · local {} ({:.1} seeds/s) · {:.1} seeds/s total · {} tested · {} matches · helpers: {}",
            if self.local { "on" } else { "off" },
            self.local_rate,
            self.rate,
            self.tested,
            self.matches,
            self.peers.len(),
        );
        if let Some(error) = &self.error {
            write!(text, " · local worker: {error}").unwrap();
        }
        if self.waiting {
            text.push_str(" · waiting for workers");
        }
        for peer in &self.peers {
            write!(
                text,
                "\nHelper {} · {} · {} · {} · {}/{} workers ({} active) · {:.1} seeds/s · {} tested · {} matches",
                peer.id.escape_debug(), peer.name.escape_debug(),
                if peer.online { "online" } else { "offline" },
                if peer.enabled { "enabled" } else { "disabled" },
                peer.workers, peer.capacity, peer.active, peer.rate, peer.tested, peer.matches,
            ).unwrap();
            if let Some(error) = &peer.error {
                write!(text, " · {error}").unwrap();
            }
        }
        text
    }

    pub fn at_peer_limit(&self) -> bool {
        self.peers.len() >= MAX_PEERS
    }

    pub fn poll_invite(&self, requested_at: &mut Option<Instant>, now: Instant) -> Option<String> {
        let since = (*requested_at)?;
        if let Some(invite) = &self.invite {
            *requested_at = None;
            return Some(format!("Invitation: {}", invite.link));
        }
        if self.state != "online" {
            *requested_at = None;
            return None;
        }
        if self.at_peer_limit() {
            *requested_at = None;
            return Some("Forget a helper before inviting another.".to_owned());
        }
        if now.saturating_duration_since(since) >= INVITE_TIMEOUT {
            *requested_at = None;
            return Some("Invitation request timed out.".to_owned());
        }
        None
    }

    pub fn action(&self, command: &str) -> Result<Value, &'static str> {
        let args: Vec<_> = command.split_whitespace().collect();
        let id = match args.as_slice() {
            ["invite"] if self.at_peer_limit() => {
                return Err("Forget a helper before inviting another.");
            }
            [action @ ("invite" | "revoke")] => return Ok(json!({"type":action})),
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
