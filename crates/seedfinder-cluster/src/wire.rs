use serde::Deserialize;
use serde_json::json;
use shpd_seedfinder_core::{SHPD_VERSION, seed::TOTAL_SEEDS};
use std::net::Ipv4Addr;
use url::{Host, Url};

use crate::hub::{DEFAULT_PORT, is_private_ipv4};

mod text;
pub use text::sanitize_remote_text;
pub(crate) use text::{valid_identifier, valid_name};

pub const MAX_WORKERS: usize = 1024;
pub const MAX_RANGE_SEEDS: u64 = 16_777_216;
pub(crate) const MAX_QUERY_JSON_BYTES: usize = 65_536;
const MAX_COMMUNITY_WORKERS: usize = 64;

pub(crate) struct JoinTarget {
    pub url: Url,
    pub name: String,
    pub capacity: usize,
    join_token: Option<String>,
    resume_token: Option<String>,
}

fn is_id(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(crate) fn valid_token(token: &str) -> bool {
    is_id(token, 32)
}

pub(crate) fn valid_room(room: &str) -> bool {
    is_id(room, 24)
}

pub(crate) fn valid_query_size(query: &str) -> bool {
    (1..=MAX_QUERY_JSON_BYTES).contains(&query.len())
}

fn ws_scheme(url: &Url) -> Result<&'static str, ()> {
    match (url.scheme(), url.host()) {
        ("https", Some(_)) => Ok("wss"),
        ("http", Some(Host::Ipv4(ip))) if is_private_ipv4(ip) => Ok("ws"),
        _ => Err(()),
    }
}

/// Parse a private controller link, with the message shown for an invalid one.
pub(crate) fn controller_link(link: &str) -> Result<(Url, String), &'static str> {
    endpoint(link, "/", "host=")
        .map_err(|()| "Paste the private controller link printed by the cluster host.")
}

/// Parse a private controller link (`http(s)://<host>/#host=<token>`).
pub(crate) fn endpoint(link: &str, path: &str, prefix: &str) -> Result<(Url, String), ()> {
    if link.len() > 4096 {
        return Err(());
    }
    let mut url = Url::parse(link.trim()).map_err(|_| ())?;
    let room = match url.query() {
        None => None,
        Some(query) => {
            let room = query
                .strip_prefix("room=")
                .filter(|s| valid_room(s))
                .ok_or(())?;
            Some(room.to_owned())
        }
    };
    if !url.username().is_empty()
        || url.password().is_some()
        || url.path() != path
        || url.host().is_none()
    {
        return Err(());
    }
    let scheme = ws_scheme(&url)?;
    let token = url
        .fragment()
        .and_then(|s| s.strip_prefix(prefix))
        .filter(|s| valid_token(s))
        .ok_or(())?
        .to_owned();
    url.set_fragment(None);
    url.set_path("/cluster/socket");
    url.set_query(room.as_deref().map(|r| format!("room={r}")).as_deref());
    url.set_scheme(scheme)?;
    Ok((url, token))
}

/// Parse a helper target: an open LAN/Tailnet address (`192.168.1.20`,
/// `192.168.1.20:46003`, `http://192.168.1.20:46003[/join]`,
/// `https://host.ts.net[/join]`) or a tokenized cloud room link
/// (`https://seedseeker.nerdcoder.xyz/join?room=<id>#join=<token>`).
pub(crate) fn join_endpoint(address: &str) -> Result<(Url, Option<String>), ()> {
    let trimmed = address.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err(());
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_owned()
    } else if let Ok(ip) = trimmed.parse::<Ipv4Addr>() {
        format!("http://{ip}:{DEFAULT_PORT}")
    } else {
        format!("http://{trimmed}")
    };
    let mut url = Url::parse(&candidate).map_err(|_| ())?;
    if !url.username().is_empty() || url.password().is_some() || url.host().is_none() {
        return Err(());
    }
    let room = match url.query() {
        None => None,
        Some(query) => {
            let room = query
                .strip_prefix("room=")
                .filter(|s| valid_room(s))
                .ok_or(())?;
            Some(room.to_owned())
        }
    };
    let token = match url.fragment() {
        None => None,
        Some(fragment) => {
            let token = fragment
                .strip_prefix("join=")
                .filter(|s| valid_token(s))
                .ok_or(())?;
            Some(token.to_owned())
        }
    };
    if room.is_some() && token.is_none() {
        return Err(());
    }
    let valid_path = if room.is_some() || token.is_some() {
        url.path() == "/join"
    } else {
        matches!(url.path(), "" | "/" | "/join")
    };
    if !valid_path {
        return Err(());
    }
    let scheme = ws_scheme(&url)?;
    url.set_fragment(None);
    url.set_path("/cluster/socket");
    url.set_query(room.as_deref().map(|r| format!("room={r}")).as_deref());
    url.set_scheme(scheme)?;
    Ok((url, token))
}

pub(crate) fn engine() -> String {
    format!("native/{}/{SHPD_VERSION}", env!("CARGO_PKG_VERSION"))
}

impl JoinTarget {
    pub fn new(address: &str, name: &str, capacity: usize) -> Result<Self, &'static str> {
        let name = name.trim();
        if !(1..=MAX_WORKERS).contains(&capacity) {
            return Err("Choose a CPU limit between 1 and 1024.");
        }
        if !valid_name(name) {
            return Err("Choose a device name of 1–40 characters on one line.");
        }
        let (url, join_token) = join_endpoint(address).map_err(|()| {
            "Enter a LAN or tailnet IPv4 address (e.g. 192.168.1.20:46003), HTTPS origin, or cloud room link."
        })?;
        Ok(Self {
            url,
            join_token,
            resume_token: None,
            name: name.to_owned(),
            capacity,
        })
    }

    pub fn is_cloud(&self) -> bool {
        self.url.query().is_some()
    }

    pub fn paired(&mut self, token: String) -> Result<(), ()> {
        if !valid_token(&token) {
            return Err(());
        }
        self.resume_token = Some(token);
        Ok(())
    }

    pub fn is_paired(&self) -> bool {
        self.resume_token.is_some()
    }

    pub fn hello(&self) -> String {
        if let Some(token) = &self.resume_token {
            return json!({
                "type": "hello",
                "version": 1,
                "engine": engine(),
                "role": "resume",
                "token": token,
            })
            .to_string();
        }
        let mut msg = json!({
            "type": "hello",
            "version": 1,
            "engine": engine(),
            "role": "join",
            "device": { "name": self.name, "kind": "native", "capacity": self.capacity },
        });
        if let Some(token) = &self.join_token {
            msg["token"] = json!(token);
        }
        msg.to_string()
    }
}

#[derive(Deserialize)]
pub(crate) struct Peer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub workers: usize,
    pub enabled: bool,
    #[allow(dead_code)] // Deserialized to validate boolean wire type.
    pub online: bool,
    pub capacity: usize,
}

impl Peer {
    pub fn valid(&self, announced: usize) -> bool {
        valid_identifier(&self.id)
            && self.kind == "native"
            && (self.capacity == announced || self.capacity == announced.min(MAX_COMMUNITY_WORKERS))
            && (1..=self.capacity).contains(&self.workers)
            && valid_name(&self.name)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Range {
    pub start_seed: u64,
    pub end_seed_exclusive: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Task {
    pub slot: usize,
    pub job: i64,
    pub range: Range,
    pub query_json: String,
}

impl Task {
    pub fn valid(&self, peer: &Peer) -> bool {
        peer.enabled
            && self.slot < peer.workers
            && (-9_007_199_254_740_991..0).contains(&self.job)
            && valid_query_size(&self.query_json)
            && self.range.start_seed < self.range.end_seed_exclusive
            && self.range.end_seed_exclusive <= TOTAL_SEEDS
            && self.range.end_seed_exclusive - self.range.start_seed <= MAX_RANGE_SEEDS
    }
}

fn deserialize_present_slot<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<usize>, D::Error> {
    usize::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Event {
    Paired {
        peer: Peer,
        token: String,
    },
    Settings {
        peer: Peer,
    },
    Stop {
        #[serde(default, deserialize_with = "deserialize_present_slot")]
        slot: Option<usize>,
    },
    Scan(Task),
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
