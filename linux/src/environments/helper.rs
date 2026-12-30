// SPDX-License-Identifier: GPL-3.0-or-later

//! The process-wide native helper owns the connection and worker threads.
//! The dialog only sends commands and reads snapshots.

use gtk::glib;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Request<'a> {
    Join {
        link: &'a str,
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

/// Show where the masked link points before the user opts in. Only the
/// native engine validates credentials and decides whether to connect.
pub(super) fn preview_origin(link: &str, marker: &str) -> Option<String> {
    let (origin, token) = link.trim().split_once(marker)?;
    if token.is_empty()
        || !origin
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
    fn preview_shows_only_the_controller_origin() {
        for marker in ["/#host=", "/join#join="] {
            let preview = |host: &str| preview_origin(&format!(" {host}{marker}example "), marker);
            assert_eq!(
                preview("http://192.168.0.5:46003").as_deref(),
                Some("http://192.168.0.5:46003")
            );
            assert_eq!(
                preview("https://example.test").as_deref(),
                Some("https://example.test")
            );
            for bad in [
                "https://user@host",
                "https://host/?key=private",
                "https://host/path",
                "https://host#other",
                "file://host",
                "https://host%23token",
                r"https://host\other",
            ] {
                assert!(preview(bad).is_none());
            }
        }
        assert!(preview_origin("https://host/join#join=example", "/#host=").is_none());
        assert!(preview_origin("https://host/#host=example", "/join#join=").is_none());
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
    fn invalid_invitation_cannot_start_the_native_helper() {
        let request = Request::Join {
            link: "invalid",
            name: "Desk",
            capacity: 1,
        };
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({"type":"join","link":"invalid","name":"Desk","capacity":1})
        );
        let view = request.send().unwrap();
        assert!(matches!(view.state, State::Error));
        assert!(view.error.is_some());
        assert!(matches!(Request::Status.send().unwrap().state, State::Idle));
        assert!(matches!(Request::Leave.send().unwrap().state, State::Idle));
    }
}
