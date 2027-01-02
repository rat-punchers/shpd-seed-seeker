//! Always-on headless volunteer client for the Seed Guild pool (`/cluster/pool`).

pub use crate::pool_cache::valid_job_id;
use crate::pool_cache::{MAX_CACHED_QUERIES, QueryCache, ServerEvent};
use crate::pool_scan::PacketRunner;
use crate::schedule::{LocalWallClock, VolunteerSchedule};
use crate::transport::{self, Fault, Socket};
use crate::wire;
pub use crate::wire::sanitize_remote_text;
use serde_json::json;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use url::{Host, Url};

mod events;
mod schedule;
use events::{flush_completed, handle_event};
use schedule::{read_settings, sleep_interruptible, wait_for_window};

pub const DEFAULT_ORIGIN: &str = "https://seedseeker.nerdcoder.xyz";
const POOL_VERSION: u32 = 1;
const ACTIVE_PING: Duration = Duration::from_secs(25);
const IDLE_PING: Duration = Duration::from_secs(45);
const RX_TIMEOUT: Duration = Duration::from_secs(90);
const POLL: Duration = Duration::from_millis(250);
/// A fast packet takes half a second. Send its result without adding to that.
const ACTIVE_POLL: Duration = Duration::from_millis(20);
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const HEALTHY_SESSION: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct PoolConfig {
    pub origin: String,
    pub workers: usize,
    pub proof: Option<String>,
    pub schedule: VolunteerSchedule,
}

#[derive(Clone, Debug, Default)]
pub struct PoolStats {
    pub state: &'static str,
    pub workers: usize,
    pub volunteers: usize,
    pub searches: usize,
    pub tested: u64,
    pub packets: u64,
    pub matches: u64,
    pub rate: f64,
    pub schedule: VolunteerSchedule,
    pub next_window: Option<String>,
    /// Sanitized, transient pool error reported before reconnecting.
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct PoolSettings {
    pub workers: usize,
    pub schedule: VolunteerSchedule,
}

enum SessionExit {
    Disconnected { welcomed: bool },
    SchedulePaused,
    Reconfigure,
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

/// Runs the volunteer loop until `stop` is set or a fatal protocol error occurs.
/// When `config.schedule.enabled` is `true`, automatically disconnects outside
/// the configured local-time window and reconnects when inside.
///
/// # Errors
/// Returns an error if the pool URL or schedule is invalid or the server
/// permanently rejects the client.
pub fn run_volunteer(
    config: &PoolConfig,
    stop: &Arc<AtomicBool>,
    on_stats: impl FnMut(&PoolStats),
) -> Result<(), String> {
    let schedule = config.schedule.clone().validated()?;
    let settings = Arc::new(Mutex::new(PoolSettings {
        workers: config.workers.clamp(1, wire::MAX_WORKERS),
        schedule,
    }));
    run_volunteer_controlled(
        &config.origin,
        config.proof.as_deref(),
        &settings,
        stop,
        LocalWallClock::now,
        on_stats,
    )
}

pub(crate) fn run_volunteer_controlled(
    origin: &str,
    proof: Option<&str>,
    settings: &Arc<Mutex<PoolSettings>>,
    stop: &Arc<AtomicBool>,
    mut clock: impl FnMut() -> LocalWallClock,
    mut on_stats: impl FnMut(&PoolStats),
) -> Result<(), String> {
    let url = pool_ws_url(origin)?;
    let initial = read_settings(settings);
    let mut active_workers = initial.workers;
    let mut runner = PacketRunner::new(active_workers)?;
    let mut stats = PoolStats {
        state: "connecting",
        workers: active_workers,
        schedule: initial.schedule,
        ..PoolStats::default()
    };
    let mut backoff = INITIAL_BACKOFF;

    while !stop.load(Ordering::Relaxed) {
        let current = read_settings(settings);
        stats.workers = current.workers;
        stats.schedule = current.schedule.clone();
        let now = clock();
        if !current.schedule.is_active_at(now) {
            stats.state = "scheduled";
            stats.rate = 0.0;
            stats.error = None;
            stats.next_window = current.schedule.next_open_label_at(now);
            on_stats(&stats);
            wait_for_window(settings, stop, &mut clock, &mut stats, &mut on_stats);
            backoff = INITIAL_BACKOFF;
            continue;
        }
        if current.workers != active_workers {
            runner = PacketRunner::new(current.workers)?;
            active_workers = current.workers;
        }
        stats.state = "connecting";
        stats.error = None;
        stats.rate = 0.0;
        stats.next_window = None;
        on_stats(&stats);
        let session_start = Instant::now();
        let exit = match transport::connect(&url, POLL) {
            Err(Fault::End(msg)) => return Err(msg.to_owned()),
            Err(Fault::Offline | Fault::Timeout) => SessionExit::Disconnected { welcomed: false },
            Ok(mut socket) => {
                let mut hello = json!({
                    "type": "volunteer",
                    "version": POOL_VERSION,
                    "nativeEngine": wire::engine(),
                    "cores": active_workers,
                });
                if let Some(proof) = proof {
                    hello["proof"] = json!(proof);
                }
                if transport::send(&mut socket, hello.to_string()).is_ok() {
                    run_session(
                        &mut socket,
                        &mut runner,
                        active_workers,
                        settings,
                        stop,
                        &mut clock,
                        &mut stats,
                        &mut on_stats,
                    )?
                } else {
                    SessionExit::Disconnected { welcomed: false }
                }
            }
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match exit {
            SessionExit::SchedulePaused | SessionExit::Reconfigure => {
                backoff = INITIAL_BACKOFF;
            }
            SessionExit::Disconnected { welcomed } => {
                if welcomed && session_start.elapsed() >= HEALTHY_SESSION {
                    backoff = INITIAL_BACKOFF;
                }
                sleep_interruptible(transport::jittered(backoff), settings, stop, &mut clock);
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_session(
    socket: &mut Socket,
    runner: &mut PacketRunner,
    active_workers: usize,
    settings: &Mutex<PoolSettings>,
    stop: &AtomicBool,
    clock: &mut impl FnMut() -> LocalWallClock,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) -> Result<SessionExit, String> {
    let mut queries = QueryCache::new(MAX_CACHED_QUERIES);
    let mut welcomed = false;
    let mut last_ping = Instant::now();
    let mut last_rx = Instant::now();
    let mut poll = POLL;
    let result = loop {
        if stop.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            break Ok(SessionExit::Disconnected { welcomed });
        }
        let current = read_settings(settings);
        if current.schedule != stats.schedule || current.workers != stats.workers {
            stats.schedule = current.schedule.clone();
            stats.workers = current.workers;
            on_stats(stats);
        }
        if !current.schedule.is_active_at(clock()) {
            let _ = socket.close(None);
            break Ok(SessionExit::SchedulePaused);
        }
        if last_rx.elapsed() > RX_TIMEOUT {
            break Ok(SessionExit::Disconnected { welcomed });
        }
        if flush_completed(socket, runner, stats, on_stats).is_err() {
            break Ok(SessionExit::Disconnected { welcomed });
        }
        if read_settings(settings).workers != active_workers && !runner.is_active() {
            let _ = socket.close(None);
            break Ok(SessionExit::Reconfigure);
        }
        let (ping_every, wanted_poll) = if runner.is_active() {
            (ACTIVE_PING, ACTIVE_POLL)
        } else {
            (IDLE_PING, POLL)
        };
        if std::mem::replace(&mut poll, wanted_poll) != wanted_poll
            && transport::set_poll(socket, wanted_poll).is_err()
        {
            break Ok(SessionExit::Disconnected { welcomed });
        }
        if last_ping.elapsed() >= ping_every {
            if transport::send(socket, "ping").is_err() {
                break Ok(SessionExit::Disconnected { welcomed });
            }
            last_ping = Instant::now();
        }
        match transport::read_pool::<ServerEvent>(socket) {
            Ok(None) => last_rx = Instant::now(),
            Err(Fault::Timeout) => {}
            Err(Fault::Offline) => break Ok(SessionExit::Disconnected { welcomed }),
            Err(Fault::End(msg)) => break Err(msg.to_owned()),
            Ok(Some(ev)) => {
                last_rx = Instant::now();
                if matches!(ev, ServerEvent::Welcome { .. }) {
                    welcomed = true;
                }
                if handle_event(socket, ev, &mut queries, runner, stats, on_stats).is_err() {
                    break Ok(SessionExit::Disconnected { welcomed });
                }
            }
        }
    };
    runner.cancel_all();
    queries.clear();
    result
}
