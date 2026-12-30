// SPDX-License-Identifier: GPL-3.0-or-later

//! The process-wide native helper owns the connection and worker threads.
//! The dialog only sends commands and reads snapshots.

use serde::{Deserialize, Serialize};
pub(super) use shpd_seedfinder_cluster::DiscoveredHost;

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Request<'a> {
    Join {
        address: &'a str,
        name: &'a str,
        capacity: u16,
    },
    Status,
    Leave,
    Shutdown,
}

impl Request<'_> {
    pub fn send(self) -> serde_json::Result<Snapshot> {
        let bytes = serde_json::to_vec(&self)?;
        serde_json::from_slice(&shpd_seedfinder_cluster::command(&bytes))
    }
}

pub(super) fn send(request: Request<'_>) -> serde_json::Result<Snapshot> {
    request.send()
}

#[derive(Deserialize)]
struct DiscoverResponse {
    hosts: Vec<DiscoveredHost>,
}

pub(super) fn discover() -> serde_json::Result<Vec<DiscoveredHost>> {
    let response: DiscoverResponse =
        serde_json::from_slice(&shpd_seedfinder_cluster::command(br#"{"type":"discover"}"#))?;
    Ok(response.hosts)
}

#[derive(Deserialize)]
pub(super) struct Snapshot {
    pub state: State,
    pub name: String,
    pub workers: u16,
    pub capacity: u16,
    pub active: u16,
    pub tested: u64,
    pub matches: u64,
    pub rate: f64,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum State {
    Idle,
    Connecting,
    Ready,
    Searching,
    Disabled,
    Reconnecting,
    Error,
}

impl State {
    pub fn can_join(self) -> bool {
        matches!(self, Self::Idle | Self::Error)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Connecting => "Connecting…",
            Self::Ready => "Ready for searches",
            Self::Searching => "Searching",
            Self::Disabled => "Disabled by controller",
            Self::Reconnecting => "Reconnecting…",
            Self::Error => "Unable to help",
        }
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    let name = name.trim();
    (1..=40).contains(&name.encode_utf16().count()) && !name.chars().any(char::is_control)
}

pub(super) fn source_label(source: &str) -> &str {
    match source {
        "lan" => "LAN",
        "tailnet" => "Tailnet",
        other => other,
    }
}

pub(super) fn discovered_subtitle(host: &DiscoveredHost) -> String {
    let noun = if host.peers == 1 { "helper" } else { "helpers" };
    format!(
        "{} · {} · {} {noun}",
        host.origin,
        source_label(&host.source),
        host.peers
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_length_counts_utf16_after_trimming() {
        assert!(valid_name("  A  "));
        assert!(valid_name(&"🌱".repeat(20)));
        assert!(!valid_name(&format!("{}a", "🌱".repeat(20))));
        assert!(!valid_name("  "));
        assert!(!valid_name("Desk\nPC"));
    }

    #[test]
    fn only_terminal_states_allow_another_join() {
        for state in [
            "idle",
            "error",
            "connecting",
            "ready",
            "searching",
            "disabled",
            "reconnecting",
        ] {
            let view: Snapshot = serde_json::from_value(serde_json::json!({
                "state": state, "name": "R&D <Desk>", "workers": 2, "capacity": 4,
                "active": 1, "tested": u64::MAX, "matches": 3, "rate": 250.5,
                "error": null
            }))
            .unwrap();
            assert_eq!(view.state.can_join(), matches!(state, "idle" | "error"));
            assert_eq!(view.tested, u64::MAX);
        }
    }

    #[test]
    fn invalid_address_cannot_start_the_native_helper() {
        let request = Request::Join {
            address: "invalid host",
            name: "Desk",
            capacity: 1,
        };
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({"type":"join","address":"invalid host","name":"Desk","capacity":1})
        );
        let view = request.send().unwrap();
        assert!(matches!(view.state, State::Error));
        assert!(view.error.is_some());
        assert!(matches!(Request::Status.send().unwrap().state, State::Idle));
        assert!(matches!(Request::Leave.send().unwrap().state, State::Idle));
    }

    #[test]
    fn discover_response_formats_lan_and_tailnet_hosts() {
        let response: DiscoverResponse = serde_json::from_value(serde_json::json!({
            "hosts": [
                {
                    "name": "Desk",
                    "origin": "http://192.168.1.20:46003",
                    "source": "lan",
                    "peers": 1,
                    "compatible": true
                },
                {
                    "name": "Remote",
                    "origin": "http://100.64.0.5:46003",
                    "source": "tailnet",
                    "peers": 0,
                    "compatible": false
                }
            ]
        }))
        .unwrap();
        assert_eq!(response.hosts.len(), 2);
        assert_eq!(
            discovered_subtitle(&response.hosts[0]),
            "http://192.168.1.20:46003 · LAN · 1 helper"
        );
        assert_eq!(
            discovered_subtitle(&response.hosts[1]),
            "http://100.64.0.5:46003 · Tailnet · 0 helpers"
        );
    }
}
