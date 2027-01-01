// SPDX-License-Identifier: GPL-3.0-or-later

//! Public community lobby client for discovering opt-in searches to help.

use std::io::Read as _;
use std::time::Duration;

use serde::Deserialize;

pub const DEFAULT_ORIGIN: &str = "https://seedseeker.nerdcoder.xyz";
const LOBBY_PATH: &str = "/cluster/lobby";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_LOBBY_BODY_BYTES: usize = 512 * 1024;
const MAX_LISTINGS: usize = 100;
const MAX_TITLE_CHARS: usize = 80;

fn valid_id(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn valid_title(title: &str) -> bool {
    let trimmed = title.trim();
    let count = trimmed.chars().count();
    (1..=MAX_TITLE_CHARS).contains(&count)
        && !trimmed.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct PublicSearchListing {
    pub room: String,
    #[serde(rename = "joinToken")]
    pub join_token: String,
    pub title: String,
    pub helpers: u32,
    pub searching: bool,
    #[serde(rename = "updatedAt")]
    pub updated_at: u64,
}

impl PublicSearchListing {
    /// Human-readable status line for a listing row.
    #[must_use]
    pub fn subtitle(&self) -> String {
        let status = if self.searching {
            "Searching now"
        } else {
            "Waiting"
        };
        let noun = if self.helpers == 1 {
            "helper"
        } else {
            "helpers"
        };
        format!("{status} · {} {noun}", self.helpers)
    }
}

#[derive(Deserialize)]
struct LobbyResponse {
    #[serde(default)]
    searches: Vec<PublicSearchListing>,
}

/// Cloud cluster origin, overridden by `SEED_SEEKER_CLOUD_ORIGIN` when set.
#[must_use]
pub fn origin() -> String {
    std::env::var("SEED_SEEKER_CLOUD_ORIGIN")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_ORIGIN.to_owned())
}

/// Parse the JSON payload returned by `GET /cluster/lobby`.
///
/// # Errors
///
/// Returns an error message when `body` is not a valid lobby response object.
pub fn parse_response(body: &str) -> Result<Vec<PublicSearchListing>, String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|err| format!("Invalid public lobby response: {err}"))?;
    if !value.is_object() {
        return Err("Invalid public lobby response: expected a JSON object.".to_owned());
    }
    serde_json::from_value::<LobbyResponse>(value)
        .map(|response| {
            response
                .searches
                .into_iter()
                .filter(|item| {
                    valid_id(&item.room, 24)
                        && valid_id(&item.join_token, 32)
                        && valid_title(&item.title)
                })
                .take(MAX_LISTINGS)
                .collect()
        })
        .map_err(|err| format!("Invalid public lobby response: {err}"))
}

/// Build the helper join link for a public lobby listing.
#[must_use]
pub fn join_link(origin: &str, listing: &PublicSearchListing) -> String {
    let base = origin.trim().trim_end_matches('/');
    if listing.room.is_empty() {
        format!("{base}/join#join={}", listing.join_token)
    } else {
        format!(
            "{base}/join?room={}#join={}",
            listing.room, listing.join_token
        )
    }
}

/// Fetch active public searches from the lobby endpoint.
///
/// # Errors
///
/// Returns a user-facing error message if the request fails, returns a
/// non-success HTTP status, or yields invalid JSON.
pub fn fetch(origin: &str) -> Result<Vec<PublicSearchListing>, String> {
    let url = format!("{}{LOBBY_PATH}", origin.trim().trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(REQUEST_TIMEOUT)
        .build();
    let response = agent
        .get(&url)
        .set("Accept", "application/json")
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(code, _) => {
                format!("Public lobby unavailable on this host (HTTP {code}).")
            }
            ureq::Error::Transport(transport) => {
                format!("Could not reach the public lobby: {transport}")
            }
        })?;
    if !(200..300).contains(&response.status()) {
        return Err(format!(
            "Public lobby unavailable on this host (HTTP {}).",
            response.status()
        ));
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take((MAX_LOBBY_BODY_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Could not read public lobby response: {err}"))?;
    if bytes.len() > MAX_LOBBY_BODY_BYTES {
        return Err("Public lobby response exceeded the 512 KiB limit.".to_owned());
    }
    let body = String::from_utf8(bytes)
        .map_err(|err| format!("Could not decode public lobby response: {err}"))?;
    parse_response(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_public_search_listings() {
        let body = r#"{
            "searches": [
                {
                    "room": "AbCdEfGhIjKlMnOpQrStUvWx",
                    "joinToken": "0123456789abcdef0123456789abcdef",
                    "title": "+3 RoW floor 1 hunt",
                    "helpers": 4,
                    "searching": true,
                    "updatedAt": 1735564800000
                },
                {
                    "room": "ZyXwVuTsRqPoNmLkJiHgFeDc",
                    "joinToken": "fedcba9876543210fedcba9876543210",
                    "title": "Waiting room",
                    "helpers": 0,
                    "searching": false,
                    "updatedAt": 1735564700000
                }
            ]
        }"#;
        let listings = parse_response(body).unwrap();
        assert_eq!(listings.len(), 2);
        assert_eq!(
            listings[0],
            PublicSearchListing {
                room: "AbCdEfGhIjKlMnOpQrStUvWx".to_owned(),
                join_token: "0123456789abcdef0123456789abcdef".to_owned(),
                title: "+3 RoW floor 1 hunt".to_owned(),
                helpers: 4,
                searching: true,
                updated_at: 1_735_564_800_000,
            }
        );
        assert!(!listings[1].searching);
        assert_eq!(listings[1].helpers, 0);
    }

    #[test]
    fn parses_empty_or_missing_searches_list() {
        assert!(parse_response(r#"{"searches":[]}"#).unwrap().is_empty());
        assert!(parse_response("{}").unwrap().is_empty());
    }

    #[test]
    fn rejects_invalid_lobby_json() {
        assert!(parse_response("not json").is_err());
        assert!(parse_response("[]").is_err());
        assert!(parse_response(r#"{"searches":[{"room":"only"}]}"#).is_err());
    }

    #[test]
    fn filters_invalid_room_token_and_control_titles() {
        let body = r#"{
            "searches": [
                {
                    "room": "bad",
                    "joinToken": "0123456789abcdef0123456789abcdef",
                    "title": "Bad room",
                    "helpers": 0,
                    "searching": true,
                    "updatedAt": 1
                },
                {
                    "room": "AbCdEfGhIjKlMnOpQrStUvWx",
                    "joinToken": "0123456789abcdef0123456789abcdef",
                    "title": "Bad\u202etitle",
                    "helpers": 0,
                    "searching": true,
                    "updatedAt": 1
                },
                {
                    "room": "AbCdEfGhIjKlMnOpQrStUvWx",
                    "joinToken": "0123456789abcdef0123456789abcdef",
                    "title": "Valid room",
                    "helpers": 1,
                    "searching": true,
                    "updatedAt": 1
                }
            ]
        }"#;
        let listings = parse_response(body).unwrap();
        assert_eq!(listings.len(), 1);
        assert_eq!(listings[0].title, "Valid room");
    }

    #[test]
    fn builds_join_link_with_and_without_trailing_slash() {
        let listing = PublicSearchListing {
            room: "AbCdEfGhIjKlMnOpQrStUvWx".to_owned(),
            join_token: "0123456789abcdef0123456789abcdef".to_owned(),
            title: "Hunt".to_owned(),
            helpers: 2,
            searching: true,
            updated_at: 42,
        };
        let expected = "https://seedseeker.nerdcoder.xyz/join?room=AbCdEfGhIjKlMnOpQrStUvWx#join=0123456789abcdef0123456789abcdef";
        assert_eq!(join_link(DEFAULT_ORIGIN, &listing), expected);
        assert_eq!(
            join_link("https://seedseeker.nerdcoder.xyz/", &listing),
            expected
        );
    }
}
