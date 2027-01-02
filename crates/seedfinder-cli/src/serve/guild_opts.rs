//! Helpers for Seed Guild option parsing and cluster/helper startup.

use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::{Value, json};
use shpd_seedfinder_cluster::{self as cluster, VolunteerSchedule};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GuildOptions {
    pub workers: Option<usize>,
    pub schedule: Option<VolunteerSchedule>,
}

pub(super) fn parse(input: &str, max_workers: usize) -> Result<GuildOptions, String> {
    if input.trim().is_empty() {
        return Ok(GuildOptions::default());
    }
    let opts: GuildOptions =
        serde_json::from_str(input.trim()).map_err(|_| "Invalid Seed Guild settings.")?;
    if opts
        .workers
        .is_some_and(|n| !(1..=max_workers).contains(&n))
    {
        return Err(format!("Worker count must be between 1 and {max_workers}."));
    }
    let schedule = opts
        .schedule
        .map(VolunteerSchedule::validated)
        .transpose()?;
    Ok(GuildOptions {
        workers: opts.workers,
        schedule,
    })
}

pub(super) fn controller(command: &Value) -> Value {
    serde_json::from_slice(&cluster::command(command.to_string().as_bytes())).unwrap_or_default()
}

pub(super) fn controller_online() -> bool {
    controller(&json!({"type":"controller"}))["state"] == "online"
}

pub(super) fn new_run_id() -> Result<String, String> {
    let mut bytes = [0; 18];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let mut id = String::with_capacity(36);
    for b in bytes {
        write!(id, "{b:02x}").unwrap();
    }
    Ok(id)
}

/// Check the settings of a cluster to host or control, without starting it.
pub(super) fn cluster_command(action: &str, input: &str) -> Result<Value, String> {
    if action != "host" {
        let link = input.trim();
        cluster::check_link(link)?;
        return Ok(json!({"type":"control","link":link}));
    }
    let d: Value = serde_json::from_str(input).map_err(|_| "Invalid cluster settings.")?;
    let host = d["host"].as_str().ok_or("Enter a bind IPv4.")?;
    cluster::hub::parse_bind_host(Some(host))?;
    let port = d["port"]
        .as_u64()
        .filter(|n| *n <= 65535)
        .ok_or("Invalid port.")?;
    Ok(json!({"type":"host","host":host,"port":port}))
}

pub(super) fn start_cluster(command: &Value) -> Result<(), String> {
    controller(command)["error"]
        .as_str()
        .map_or(Ok(()), |error| Err(error.into()))
}

pub(super) fn join_helper(address: &str, name: &str, workers: usize) -> Result<(), String> {
    let status = cluster::join(address, name, workers);
    if let Some(error) = status.error {
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse;
    use shpd_seedfinder_cluster::schedule::DayOfWeek;

    #[test]
    fn parses_and_validates_guild_options() {
        assert_eq!(
            parse("", 4).map(|o| (o.workers, o.schedule)),
            Ok((None, None))
        );
        let full = parse(
            r#"{"workers":2,"schedule":{"enabled":true,"days":["fri","mon"],"start":"22:00","end":"06:00"}}"#,
            4,
        )
        .unwrap();
        let sched = full.schedule.unwrap();
        assert_eq!(full.workers, Some(2));
        assert!(sched.enabled && sched.days == vec![DayOfWeek::Mon, DayOfWeek::Fri]);
        assert!(parse(r#"{"workers":5}"#, 4).is_err());
        assert!(parse(r#"{"workers":0}"#, 4).is_err());
        assert!(parse(r#"{"schedule":{"enabled":true,"days":[]}}"#, 4).is_err());
    }
}
