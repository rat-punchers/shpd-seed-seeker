// SPDX-License-Identifier: GPL-3.0-or-later

//! Native controller commands and live status. Only a fresh snapshot can
//! supply a link to the clipboard. Widgets never hold the invitation.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Request<'a> {
    Control {
        link: &'a str,
    },
    Controller,
    Invite,
    Revoke,
    Local {
        enabled: bool,
    },
    Configure {
        id: &'a str,
        name: &'a str,
        workers: u8,
        enabled: bool,
    },
    Forget {
        id: &'a str,
    },
    Disconnect,
}

pub(super) fn send(request: Request<'_>) -> serde_json::Result<Snapshot> {
    let bytes = serde_json::to_vec(&request)?;
    serde_json::from_slice(&shpd_seedfinder_cluster::command(&bytes))
}

#[derive(Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub(super) enum State {
    Idle,
    Connecting,
    Online,
    Reconnecting,
    Error,
}

impl State {
    pub fn active(self) -> bool {
        !matches!(self, Self::Idle | Self::Error)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    pub state: State,
    pub origin: Option<String>,
    pub error: Option<String>,
    pub local: bool,
    pub searching: bool,
    pub waiting: bool,
    pub tested: u64,
    pub matches: u64,
    pub rate: f64,
    pub local_tested: u64,
    pub local_matches: u64,
    pub local_rate: f64,
    pub invite: Option<Invite>,
    pub peers: Vec<Peer>,
}

impl Snapshot {
    pub fn live_rate(&self) -> f64 {
        let workers = self.local || self.peers.iter().any(|peer| peer.online && peer.enabled);
        if self.searching && !self.waiting && workers {
            self.rate
        } else {
            0.0
        }
    }

    pub fn status(&self) -> &'static str {
        match self.state {
            State::Connecting => "Connecting to cluster…",
            State::Reconnecting => "Reconnecting to cluster…",
            State::Online if self.waiting => "Cluster waiting for workers",
            State::Online if self.searching => "Distributed CPU search in progress",
            State::Online => "Cluster connected for the next search",
            State::Idle | State::Error => "Cluster disconnected",
        }
    }

    pub fn invitation(&self) -> Option<(&str, u64)> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let millis = u64::try_from(now.as_millis()).ok()?;
        self.invite.as_ref()?.remaining(millis)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Invite {
    link: String,
    expires_at: u64,
}

impl Invite {
    fn remaining(&self, millis: u64) -> Option<(&str, u64)> {
        let seconds = self.expires_at.saturating_sub(millis).div_ceil(1000);
        (seconds > 0).then_some((&self.link, seconds))
    }
}

#[derive(Deserialize)]
pub(super) struct Peer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub online: bool,
    pub capacity: u8,
    pub workers: u8,
    pub active: u8,
    pub tested: u64,
    pub matches: u64,
    pub rate: f64,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn controller_requests_use_the_native_contract() {
        for (request, wire) in [
            (
                Request::Control { link: "private" },
                json!({"type":"control","link":"private"}),
            ),
            (Request::Controller, json!({"type":"controller"})),
            (Request::Invite, json!({"type":"invite"})),
            (Request::Revoke, json!({"type":"revoke"})),
            (
                Request::Local { enabled: false },
                json!({"type":"local","enabled":false}),
            ),
            (
                Request::Configure {
                    id: "opaque",
                    name: "Desk",
                    workers: 2,
                    enabled: false,
                },
                json!({"type":"configure","id":"opaque","name":"Desk","workers":2,"enabled":false}),
            ),
            (
                Request::Forget { id: "opaque" },
                json!({"type":"forget","id":"opaque"}),
            ),
            (Request::Disconnect, json!({"type":"disconnect"})),
        ] {
            assert_eq!(serde_json::to_value(request).unwrap(), wire);
        }
    }

    #[test]
    fn only_terminal_states_allow_changing_roles() {
        for state in ["idle", "connecting", "online", "reconnecting", "error"] {
            let view: Snapshot = serde_json::from_value(json!({
                "state":state, "origin":null, "error":null, "local":true,
                "searching":true, "waiting":true, "tested":u64::MAX, "matches":3, "rate":0.0,
                "localTested":500, "localMatches":1, "localRate":0.0,
                "peers":[], "invite":null
            }))
            .unwrap();
            assert_eq!(view.state.active(), !matches!(state, "idle" | "error"));
            assert_eq!(view.tested, u64::MAX);
            if state == "online" {
                assert_eq!(view.status(), "Cluster waiting for workers");
            }
        }
    }

    #[test]
    fn invalid_controller_link_never_starts_a_session() {
        let view = send(Request::Control { link: "invalid" }).unwrap();
        assert!(view.state == State::Error);
        assert!(view.error.is_some());
        assert!(send(Request::Controller).unwrap().state == State::Idle);
    }

    #[test]
    fn invitations_are_unavailable_at_expiry() {
        let invite: Invite = serde_json::from_value(json!({
            "link":"one-use", "expiresAt":300_000
        }))
        .unwrap();
        assert_eq!(invite.remaining(0), Some(("one-use", 300)));
        assert_eq!(invite.remaining(299_999), Some(("one-use", 1)));
        assert_eq!(invite.remaining(300_000), None);
        assert_eq!(invite.remaining(u64::MAX), None);
    }
}
