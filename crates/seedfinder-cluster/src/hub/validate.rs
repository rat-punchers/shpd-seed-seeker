//! Validation and cryptographic helpers for the embedded cluster hub.

use crate::hub::is_private_ipv4;
use crate::wire::{MAX_RANGE_SEEDS, MAX_WORKERS, valid_name, valid_query_size};
use serde_json::{Value, json};
use shpd_seedfinder_core::seed::TOTAL_SEEDS;
use std::fmt::Write as _;
use std::net::Ipv4Addr;

pub(super) const VERSION: u64 = 1;
pub(super) const MAX_FRAME_BYTES: usize = 512 * 1024;
const MIN_SAFE_JOB: i64 = -9_007_199_254_740_991;
const BASE64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(super) struct DeviceInfo {
    pub name: String,
    pub kind: String,
    pub capacity: usize,
}

pub(super) struct ConfigurePatch {
    pub workers: usize,
    pub enabled: bool,
    pub name: String,
}

pub(super) fn ct_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= std::hint::black_box(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

pub(super) fn random_token() -> Result<String, &'static str> {
    let mut bytes = [0_u8; 24];
    rustls::crypto::ring::default_provider()
        .secure_random
        .fill(&mut bytes)
        .map_err(|_| "Could not generate a secure cluster token.")?;
    let mut out = String::with_capacity(32);
    for chunk in bytes.as_chunks::<3>().0 {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(char::from(BASE64URL[((n >> 18) & 0x3f) as usize]));
        out.push(char::from(BASE64URL[((n >> 12) & 0x3f) as usize]));
        out.push(char::from(BASE64URL[((n >> 6) & 0x3f) as usize]));
        out.push(char::from(BASE64URL[(n & 0x3f) as usize]));
    }
    Ok(out)
}

pub(super) fn random_peer_id() -> Result<String, &'static str> {
    let mut bytes = [0_u8; 16];
    rustls::crypto::ring::default_provider()
        .secure_random
        .fill(&mut bytes)
        .map_err(|_| "Could not generate a peer identifier.")?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut out = String::with_capacity(36);
    for (i, byte) in bytes.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

pub(super) fn valid_job(value: Option<&Value>) -> Option<i64> {
    value
        .and_then(Value::as_i64)
        .filter(|job| (MIN_SAFE_JOB..0).contains(job))
}

pub(super) fn valid_usize(value: Option<&Value>, min: usize, max: usize) -> Option<usize> {
    let n = usize::try_from(value?.as_u64()?).ok()?;
    (min..=max).contains(&n).then_some(n)
}

pub(super) fn parse_device(msg: &Value) -> Option<DeviceInfo> {
    let device = msg.get("device")?.as_object()?;
    let name = device.get("name")?.as_str()?.trim();
    if !valid_name(name) {
        return None;
    }
    let capacity = valid_usize(device.get("capacity"), 1, MAX_WORKERS)?;
    let kind = device.get("kind")?.as_str()?;
    if !matches!(kind, "native" | "browser" | "headless") {
        return None;
    }
    Some(DeviceInfo {
        name: name.to_owned(),
        kind: kind.to_owned(),
        capacity,
    })
}

pub(super) fn parse_configure(
    msg: &Value,
    capacity: usize,
    cur_workers: usize,
    cur_enabled: bool,
    cur_name: &str,
) -> Option<ConfigurePatch> {
    let workers = match msg.get("workers") {
        None => cur_workers,
        Some(v) => valid_usize(Some(v), 1, capacity)?,
    };
    let enabled = match msg.get("enabled") {
        None => cur_enabled,
        Some(v) => v.as_bool()?,
    };
    let name = match msg.get("name") {
        None => cur_name.to_owned(),
        Some(v) => {
            let trimmed = v.as_str()?.trim();
            if !valid_name(trimmed) {
                return None;
            }
            trimmed.to_owned()
        }
    };
    Some(ConfigurePatch {
        workers,
        enabled,
        name,
    })
}

pub(super) fn valid_command(
    command: &Value,
    enabled: bool,
    workers: usize,
    capacity: usize,
) -> bool {
    let Some(obj) = command.as_object() else {
        return false;
    };
    match obj.get("type").and_then(Value::as_str) {
        Some("stop") => match obj.get("slot") {
            None => true,
            Some(slot) => valid_usize(Some(slot), 0, capacity.saturating_sub(1)).is_some(),
        },
        Some("scan") => {
            if !enabled || workers == 0 {
                return false;
            }
            if valid_job(obj.get("job")).is_none()
                || valid_usize(obj.get("slot"), 0, workers - 1).is_none()
                || !obj
                    .get("queryJson")
                    .and_then(Value::as_str)
                    .is_some_and(valid_query_size)
            {
                return false;
            }
            let Some(range) = obj.get("range").and_then(Value::as_object) else {
                return false;
            };
            let (Some(start), Some(end)) = (
                range.get("startSeed").and_then(Value::as_u64),
                range.get("endSeedExclusive").and_then(Value::as_u64),
            ) else {
                return false;
            };
            start < end && end <= TOTAL_SEEDS && end - start <= MAX_RANGE_SEEDS
        }
        _ => false,
    }
}

pub(super) fn parse_report(message: &Value) -> Option<Value> {
    let obj = message.as_object()?;
    let job = valid_job(obj.get("job"))?;
    match obj.get("type").and_then(Value::as_str)? {
        "failed" => Some(json!({"type": "failed", "job": job})),
        "progress" => {
            let from = obj.get("from")?.as_u64()?;
            let to = obj.get("to")?.as_u64()?;
            if from >= to || to > TOTAL_SEEDS {
                return None;
            }
            let rows = obj.get("matches")?.as_array()?;
            let mut clean = Vec::with_capacity(rows.len());
            for row in rows {
                let row = row.as_object()?;
                let code = row.get("code")?.as_str()?;
                if code.is_empty() || code.chars().count() > 32 {
                    return None;
                }
                let value = row.get("value")?.as_u64()?;
                if !(from..to).contains(&value) {
                    return None;
                }
                let trinket = match row.get("selectedTrinket")? {
                    Value::Null => Value::Null,
                    Value::String(s) if !s.is_empty() && s.chars().count() <= 64 => {
                        Value::String(s.clone())
                    }
                    _ => return None,
                };
                clean.push(json!({"code": code, "value": value, "selectedTrinket": trinket}));
            }
            Some(json!({"type": "progress", "job": job, "from": from, "to": to, "matches": clean}))
        }
        _ => None,
    }
}

pub(super) fn matches_host(
    header: Option<&str>,
    expected_host: Option<&str>,
    bound_port: u16,
) -> bool {
    let Some(raw) = header else {
        return false;
    };
    let normalized = raw.to_ascii_lowercase();
    let stripped = if bound_port == 80 {
        normalized.strip_suffix(":80").unwrap_or(&normalized)
    } else {
        &normalized
    };
    if let Some(expected) = expected_host {
        return stripped == expected;
    }
    let (host_part, port) = match stripped.rsplit_once(':') {
        Some((h, p)) => match p.parse::<u16>() {
            Ok(port) => (h, port),
            Err(_) => return false,
        },
        None => (stripped, 80),
    };
    if port != bound_port {
        return false;
    }
    host_part == "localhost" || host_part.parse::<Ipv4Addr>().is_ok_and(is_private_ipv4)
}

pub(super) fn matches_origin(
    origin: Option<&str>,
    host_header: &str,
    expected_origin: Option<&str>,
) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    if let Some(expected) = expected_origin {
        return origin == expected;
    }
    origin.eq_ignore_ascii_case(&format!("http://{host_header}"))
}
