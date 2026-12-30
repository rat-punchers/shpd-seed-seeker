// SPDX-License-Identifier: GPL-3.0-or-later

//! Native controller commands and live status.

use gtk::glib;
use serde::{Deserialize, Serialize};

pub(super) const DEFAULT_HOST: &str = "0.0.0.0";
pub(super) const DEFAULT_PORT: u16 = 46003;

#[derive(Clone, Copy, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Request<'a> {
    Control {
        link: &'a str,
    },
    Host {
        host: &'a str,
        port: u16,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<&'a str>,
    },
    Controller,
    Local {
        enabled: bool,
    },
    Configure {
        id: &'a str,
        name: &'a str,
        workers: u16,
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

pub(super) fn normalize_host(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        DEFAULT_HOST
    } else {
        trimmed
    }
}

pub(super) fn parse_port(text: &str) -> Option<u16> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>().ok().filter(|&port| port >= 1)
}

/// Show where a masked external controller link points before the user opts in.
/// Only the native engine validates credentials and decides whether to connect.
pub(super) fn preview_origin(link: &str) -> Option<String> {
    let (before_hash, token) = link.trim().split_once("#host=")?;
    if token.is_empty() {
        return None;
    }
    let before_query = match before_hash.split_once('?') {
        Some((path, query)) => {
            let room = query.strip_prefix("room=")?;
            if room.len() != 24
                || !room
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return None;
            }
            path
        }
        None => before_hash,
    };
    let origin = before_query.strip_suffix('/')?;
    if !origin
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b":/.-_[]".contains(&c))
    {
        return None;
    }
    let uri = glib::Uri::parse(origin, glib::UriFlags::NONE).ok()?;
    if !matches!(uri.scheme().as_str(), "http" | "https")
        || uri.host()?.is_empty()
        || uri.userinfo().is_some()
        || !uri.path().is_empty()
        || uri.query().is_some()
        || uri.fragment().is_some()
    {
        return None;
    }
    Some(uri.to_string())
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

#[allow(clippy::struct_excessive_bools)] // Mirrors the native cluster snapshot JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    pub state: State,
    #[serde(default)]
    pub hosting: bool,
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
            State::Connecting if self.hosting => "Starting host…",
            State::Connecting => "Connecting to cluster…",
            State::Reconnecting if self.hosting => "Reconnecting host…",
            State::Reconnecting => "Reconnecting to cluster…",
            State::Online if self.waiting && self.hosting => "Hosting · Waiting for workers",
            State::Online if self.waiting => "Cluster waiting for workers",
            State::Online if self.searching && self.hosting => "Hosting · Distributed search",
            State::Online if self.searching => "Distributed search in progress",
            State::Online if self.hosting => "Hosting cluster",
            State::Online => "Cluster connected for the next search",
            State::Idle | State::Error => "Cluster disconnected",
        }
    }

    pub fn banner_title(&self) -> String {
        if self.state != State::Online || self.waiting {
            return self.status().to_owned();
        }
        let connected = self.peers.iter().filter(|peer| peer.online).count();
        let noun = if connected == 1 { "helper" } else { "helpers" };
        format!("{} · {connected} {noun}", self.status())
    }
}

#[derive(Deserialize)]
pub(super) struct Peer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub online: bool,
    pub capacity: u16,
    pub workers: u16,
    pub active: u16,
    pub tested: u64,
    pub matches: u64,
    pub rate: f64,
    pub error: Option<String>,
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;
