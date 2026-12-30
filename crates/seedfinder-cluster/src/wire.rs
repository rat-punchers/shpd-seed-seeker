use serde::Deserialize;
use serde_json::json;
use shpd_seedfinder_core::{SHPD_VERSION, seed::TOTAL_SEEDS};
use url::{Host, Url};

pub const MAX_WORKERS: usize = 1024;

pub(crate) struct Invitation {
    pub url: Url,
    pub name: String,
    pub capacity: usize,
    token: String,
    pub paired: bool,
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
    let scheme = match (url.scheme(), url.host()) {
        ("https", _) => "wss",
        ("http", Some(Host::Ipv4(ip)))
            if ip.is_loopback()
                || ip.is_private()
                || matches!(ip.octets(), [100, 64..=127, _, _]) =>
        {
            "ws"
        }
        _ => return Err(()),
    };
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

pub(crate) fn engine() -> String {
    format!("native/{}/{SHPD_VERSION}", env!("CARGO_PKG_VERSION"))
}

impl Invitation {
    pub fn new(link: &str, name: &str, capacity: usize) -> Result<Self, &'static str> {
        let name = name.trim();
        if !(1..=MAX_WORKERS).contains(&capacity) {
            return Err("Choose a CPU limit between 1 and 1024.");
        }
        if !valid_name(name) {
            return Err("Choose a device name of 1–40 characters on one line.");
        }
        let (url, token) = endpoint(link, "/join", "join=")
            .map_err(|()| "Check the helper link. Paste the original link from Pair device.")?;
        Ok(Self {
            url,
            token,
            name: name.to_owned(),
            capacity,
            paired: false,
        })
    }

    pub fn paired(&mut self, token: String) -> Result<(), ()> {
        if !valid_token(&token) {
            return Err(());
        }
        self.token = token;
        self.paired = true;
        Ok(())
    }

    pub fn hello(&self) -> String {
        let mut message = json!({
            "type":"hello", "version":1,
            "engine":engine(),
            "token":self.token,
            "role":if self.paired { "resume" } else { "join" },
        });
        if !self.paired {
            message["device"] = json!({"name":self.name,"kind":"native","capacity":self.capacity});
        }
        message.to_string()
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
