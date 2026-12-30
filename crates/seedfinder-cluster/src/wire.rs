use serde::Deserialize;
use serde_json::json;
use shpd_seedfinder_core::{SHPD_VERSION, seed::TOTAL_SEEDS};
use std::net::Ipv4Addr;
use url::{Host, Url};

use crate::hub::{DEFAULT_PORT, is_private_ipv4};

pub const MAX_WORKERS: usize = 1024;

pub(crate) struct JoinTarget {
    pub url: Url,
    pub name: String,
    pub capacity: usize,
    token: Option<String>,
}

pub(crate) fn valid_token(token: &str) -> bool {
    token.len() == 32
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.encode_utf16().count() <= 40
        && !name.chars().any(char::is_control)
}

fn ws_scheme(url: &Url) -> Result<&'static str, ()> {
    match (url.scheme(), url.host()) {
        ("https", Some(_)) => Ok("wss"),
        ("http", Some(Host::Ipv4(ip))) if is_private_ipv4(ip) => Ok("ws"),
        _ => Err(()),
    }
}

/// Parse a private controller link (`http(s)://<host>/#host=<token>`).
pub(crate) fn endpoint(link: &str, path: &str, prefix: &str) -> Result<(Url, String), ()> {
    if link.len() > 4096 {
        return Err(());
    }
    let mut url = Url::parse(link.trim()).map_err(|_| ())?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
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
    url.set_scheme(scheme)?;
    Ok((url, token))
}

/// Parse a helper target: `192.168.1.20`, `192.168.1.20:46003`,
/// `http://192.168.1.20:46003[/join]`, or `https://host.ts.net[/join]`.
pub(crate) fn join_endpoint(address: &str) -> Result<Url, ()> {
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
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/" | "/join")
        || url.host().is_none()
    {
        return Err(());
    }
    let scheme = ws_scheme(&url)?;
    url.set_path("/cluster/socket");
    url.set_scheme(scheme)?;
    Ok(url)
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
        let url = join_endpoint(address).map_err(
            |()| "Enter a LAN or tailnet IPv4 address (e.g. 192.168.1.20:46003) or HTTPS origin.",
        )?;
        Ok(Self {
            url,
            token: None,
            name: name.to_owned(),
            capacity,
        })
    }

    pub fn paired(&mut self, token: String) -> Result<(), ()> {
        if !valid_token(&token) {
            return Err(());
        }
        self.token = Some(token);
        Ok(())
    }

    pub fn is_paired(&self) -> bool {
        self.token.is_some()
    }

    pub fn hello(&self) -> String {
        if let Some(token) = &self.token {
            json!({
                "type": "hello",
                "version": 1,
                "engine": engine(),
                "role": "resume",
                "token": token,
            })
            .to_string()
        } else {
            json!({
                "type": "hello",
                "version": 1,
                "engine": engine(),
                "role": "join",
                "device": {
                    "name": self.name,
                    "kind": "native",
                    "capacity": self.capacity,
                },
            })
            .to_string()
        }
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
    capacity: usize,
}

impl Peer {
    pub fn valid(&self, capacity: usize) -> bool {
        !self.id.is_empty()
            && self.id.len() <= 128
            && self.kind == "native"
            && self.capacity == capacity
            && (1..=capacity).contains(&self.workers)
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
            && self.range.start_seed < self.range.end_seed_exclusive
            && self.range.end_seed_exclusive <= TOTAL_SEEDS
    }
}

fn deserialize_present_slot<'de, D>(deserializer: D) -> Result<Option<usize>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    usize::deserialize(deserializer).map(Some)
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
