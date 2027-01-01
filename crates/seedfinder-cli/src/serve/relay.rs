//! The remote origin is a host setting. Lobby joins use only room IDs and tokens.
use serde_json::Value;
use shpd_seedfinder_cluster::pool;
use std::time::Duration;

pub fn origin() -> Result<String, String> {
    let origin =
        std::env::var("SEED_SEEKER_CLOUD_ORIGIN").unwrap_or_else(|_| pool::DEFAULT_ORIGIN.into());
    let origin = origin.trim_end_matches('/');
    let url = pool::pool_ws_url(origin)?;
    if url.origin().ascii_serialization().replacen("ws", "http", 1) != origin {
        return Err("Expected an HTTP(S) origin without a path.".into());
    }
    Ok(origin.into())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .build()
        .new_agent()
}

fn read_json(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<Value, String> {
    let mut response = response.map_err(|_| "Community relay unavailable. Try again later.")?;
    if response.status() != 200 {
        return Err("Unexpected relay response.".into());
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(512 * 1024)
        .read_to_vec()
        .map_err(|_| "Could not read the community response.")?;
    serde_json::from_slice(&bytes).map_err(|_| "Invalid community response.".into())
}

fn valid_id(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub fn keys(data: &Value, token_key: &str) -> Result<(String, String), String> {
    let room = data["room"].as_str().unwrap_or_default();
    let token = data[token_key].as_str().unwrap_or_default();
    if !valid_id(room, 24) || !valid_id(token, 32) {
        return Err("Invalid room invitation.".into());
    }
    Ok((room.into(), token.into()))
}

pub fn lobby(before: Option<u64>) -> Result<Value, String> {
    let origin = origin()?;
    let url = match before {
        Some(ts) => format!("{origin}/cluster/lobby?view=community&before={ts}"),
        None => format!("{origin}/cluster/lobby?view=community"),
    };
    let mut lobby = read_json(agent().get(&url).call())?;
    let rooms = lobby["searches"]
        .as_array_mut()
        .ok_or("Invalid lobby response.")?;
    rooms.retain(|room| keys(room, "joinToken").is_ok() && room["title"].is_string());
    Ok(lobby)
}

pub fn pool_status() -> Result<Value, String> {
    let origin = origin()?;
    read_json(agent().get(format!("{origin}/cluster/pool/status")).call())
}

pub fn create() -> Result<(String, String), String> {
    let origin = origin()?;
    let body = read_json(
        agent()
            .post(format!("{origin}/cluster/rooms"))
            .header("Origin", &origin)
            .send_empty(),
    )?;
    let (room, token) = keys(&body, "token")?;
    let link = format!("{origin}/?room={room}#host={token}");
    Ok((room, link))
}

pub fn invitation(room: &str, token: &str) -> Result<String, String> {
    Ok(format!("{}/join?room={room}#join={token}", origin()?))
}
