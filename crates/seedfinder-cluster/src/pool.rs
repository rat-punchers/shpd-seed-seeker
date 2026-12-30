//! Always-on headless volunteer client for the Seed Guild pool (`/cluster/pool`).

use crate::pool_cache::{MAX_CACHED_QUERIES, QueryCache, ServerEvent};
use crate::pool_scan::{MAX_QUERY_BYTES, PacketOutcome, PacketRunner};
use crate::transport::{self, Fault, Socket};
use crate::wire;
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};
use url::{Host, Url};

pub const DEFAULT_ORIGIN: &str = "https://seedseeker.nerdcoder.xyz";
const POOL_VERSION: u32 = 1;
const ACTIVE_PING: Duration = Duration::from_secs(25);
const IDLE_PING: Duration = Duration::from_secs(45);
const RX_TIMEOUT: Duration = Duration::from_secs(90);
const POLL: Duration = Duration::from_millis(250);
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const HEALTHY_SESSION: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct PoolConfig {
    pub origin: String,
    pub workers: usize,
    pub proof: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PoolStats {
    pub state: &'static str,
    pub volunteers: usize,
    pub searches: usize,
    pub tested: u64,
    pub packets: u64,
    pub matches: u64,
    pub rate: f64,
}

/// Converts an origin URL (`https://...` or loopback/LAN/tailnet `http://...`)
/// into the `/cluster/pool` WebSocket endpoint.
///
/// # Errors
/// Returns an error string if the URL is invalid, contains credentials, or uses
/// unencrypted `http://` for a non-local host.
pub fn pool_ws_url(origin: &str) -> Result<Url, &'static str> {
    let mut url = Url::parse(origin.trim()).map_err(|_| "Invalid pool URL.")?;
    if !url.username().is_empty() || url.password().is_some() || url.host().is_none() {
        return Err("Pool URL must not include credentials and must have a host.");
    }
    let scheme = match (url.scheme(), url.host()) {
        ("https" | "wss", _) => "wss",
        ("http" | "ws", Some(Host::Domain("localhost"))) => "ws",
        ("http" | "ws", Some(Host::Ipv4(ip)))
            if ip.is_loopback()
                || ip.is_private()
                || matches!(ip.octets(), [100, 64..=127, _, _]) =>
        {
            "ws"
        }
        _ => return Err("Use https:// for remote pools or http:// on loopback/LAN/tailnet."),
    };
    url.set_scheme(scheme).map_err(|()| "Invalid pool URL.")?;
    url.set_path("/cluster/pool");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// Runs the always-on volunteer loop until `stop` is set or a fatal protocol error occurs.
///
/// # Errors
/// Returns an error if the pool URL is invalid or the server permanently rejects the client.
pub fn run_volunteer(
    config: &PoolConfig,
    stop: &Arc<AtomicBool>,
    mut on_stats: impl FnMut(&PoolStats),
) -> Result<(), String> {
    let url = pool_ws_url(&config.origin)?;
    let workers = config.workers.clamp(1, wire::MAX_WORKERS);
    let mut runner = PacketRunner::new(workers);
    let mut stats = PoolStats {
        state: "connecting",
        ..PoolStats::default()
    };
    let mut backoff = INITIAL_BACKOFF;

    while !stop.load(Ordering::Relaxed) {
        stats.state = "connecting";
        stats.rate = 0.0;
        on_stats(&stats);
        let session_start = Instant::now();
        let mut welcomed = false;
        match transport::connect(&url, POLL) {
            Err(Fault::End(msg)) => return Err(msg.to_owned()),
            Err(Fault::Offline | Fault::Timeout) => {}
            Ok(mut socket) => {
                let mut hello = json!({
                    "type": "volunteer",
                    "version": POOL_VERSION,
                    "nativeEngine": wire::engine(),
                    "cores": workers,
                });
                if let Some(proof) = &config.proof {
                    hello["proof"] = json!(proof);
                }
                if transport::send(&mut socket, hello.to_string()).is_ok() {
                    welcomed =
                        run_session(&mut socket, &mut runner, stop, &mut stats, &mut on_stats)?;
                }
            }
        }
        runner.cancel_all();
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if welcomed && session_start.elapsed() >= HEALTHY_SESSION {
            backoff = INITIAL_BACKOFF;
        }
        sleep_interruptible(transport::jittered(backoff), stop);
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
    Ok(())
}

fn run_session(
    socket: &mut Socket,
    runner: &mut PacketRunner,
    stop: &AtomicBool,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) -> Result<bool, String> {
    let mut queries = QueryCache::new(MAX_CACHED_QUERIES);
    let mut welcomed = false;
    let mut last_ping = Instant::now();
    let mut last_rx = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) {
            runner.cancel_all();
            let _ = socket.close(None);
            return Ok(welcomed);
        }
        if last_rx.elapsed() > RX_TIMEOUT {
            break;
        }
        if flush_completed(socket, runner, stats, on_stats).is_err() {
            break;
        }
        let ping_every = if runner.is_active() {
            ACTIVE_PING
        } else {
            IDLE_PING
        };
        if last_ping.elapsed() >= ping_every {
            if transport::send(socket, "ping").is_err() {
                break;
            }
            last_ping = Instant::now();
        }
        match transport::read::<ServerEvent>(socket) {
            Ok(None) => last_rx = Instant::now(),
            Err(Fault::Timeout) => {}
            Err(Fault::Offline) => break,
            Err(Fault::End(msg)) => {
                runner.cancel_all();
                return Err(msg.to_owned());
            }
            Ok(Some(ev)) => {
                last_rx = Instant::now();
                if matches!(ev, ServerEvent::Welcome { .. }) {
                    welcomed = true;
                }
                if let Err(fatal) = handle_event(socket, ev, &mut queries, runner, stats, on_stats)
                {
                    runner.cancel_all();
                    return Err(fatal);
                }
            }
        }
    }
    runner.cancel_all();
    Ok(welcomed)
}

fn flush_completed(
    socket: &mut Socket,
    runner: &mut PacketRunner,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) -> Result<(), Fault> {
    let Some(outcome) = runner.try_recv() else {
        return Ok(());
    };
    let frame = match outcome {
        PacketOutcome::Done {
            job_id,
            lease_id,
            from,
            to,
            elapsed_ms,
            matches,
        } => {
            let tested = to - from;
            stats.tested += tested;
            stats.packets += 1;
            stats.matches += matches.len() as u64;
            #[allow(clippy::cast_precision_loss)]
            {
                stats.rate = (tested as f64) * 1000.0 / (elapsed_ms.max(1) as f64);
            }
            on_stats(stats);
            json!({
                "type": "done", "jobId": job_id, "leaseId": lease_id,
                "from": from, "to": to, "elapsedMs": elapsed_ms, "matches": matches
            })
        }
        PacketOutcome::Failed { job_id, lease_id } => {
            json!({"type": "failed", "jobId": job_id, "leaseId": lease_id})
        }
    };
    transport::send(socket, frame.to_string())
}

fn handle_event(
    socket: &mut Socket,
    ev: ServerEvent,
    queries: &mut QueryCache,
    runner: &mut PacketRunner,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) -> Result<(), String> {
    match ev {
        ServerEvent::Welcome {
            volunteers,
            searches,
        } => {
            stats.volunteers = volunteers;
            stats.searches = searches;
            stats.state = if searches > 0 { "working" } else { "standby" };
            on_stats(stats);
        }
        ServerEvent::Idle { volunteers } => {
            stats.volunteers = volunteers;
            stats.searches = 0;
            stats.state = "standby";
            stats.rate = 0.0;
            on_stats(stats);
        }
        ServerEvent::Cancel { job_id } => {
            queries.remove(&job_id);
            runner.cancel_job(&job_id);
            stats.rate = 0.0;
            on_stats(stats);
        }
        ServerEvent::Error { message } => return Err(message),
        ServerEvent::Work {
            job_id,
            lease_id,
            start_seed,
            end_seed_exclusive,
            query_json,
        } => {
            if let Some(q) = query_json {
                if q.len() > MAX_QUERY_BYTES {
                    let fail = json!({"type":"failed","jobId":job_id,"leaseId":lease_id});
                    let _ = transport::send(socket, fail.to_string());
                    return Ok(());
                }
                queries.insert(job_id.clone(), q, runner.active_job_id());
            }
            let Some(q) = queries.get(&job_id) else {
                let fail = json!({"type":"failed","jobId":job_id,"leaseId":lease_id});
                let _ = transport::send(socket, fail.to_string());
                return Ok(());
            };
            runner.start(job_id, lease_id, start_seed, end_seed_exclusive, q);
            stats.state = "working";
            on_stats(stats);
        }
    }
    Ok(())
}

fn sleep_interruptible(duration: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(100));
    }
}
