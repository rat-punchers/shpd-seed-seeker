//! Non-blocking WebSocket server backing the embedded cluster hub.

use super::{
    DISCOVERY_PORT,
    accept::{DeadlineStream, UpgradePolicy, accept_new},
    default_host_name,
    io::{
        Client, ReadTail, apply_actions, close_client, drain_closing, is_would_block, read_frames,
    },
    parse_bind_host,
    state::{Action, ConnId, HubState},
    suggested_host,
};
use crate::discovery::{HubInfo, spawn_responder};
use crate::wire;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tungstenite::WebSocket;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(20);
const ACTIVE_SLEEP: Duration = Duration::from_millis(2);
const IDLE_SLEEP: Duration = Duration::from_millis(10);

pub(crate) struct EmbeddedHub {
    origin: String,
    host_link: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    beacon: Option<JoinHandle<()>>,
}

impl EmbeddedHub {
    pub fn start(host: Option<&str>, port: u16, name: Option<&str>) -> Result<Self, &'static str> {
        let ip = parse_bind_host(host)?;
        let listener = TcpListener::bind((ip, port))
            .map_err(|_| "Could not start the cluster host on that address and port.")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "Could not configure the cluster host socket.")?;
        let local = listener
            .local_addr()
            .map_err(|_| "Could not inspect the cluster host address.")?;
        let IpAddr::V4(bound_ip) = local.ip() else {
            return Err("Choose a LAN, loopback or tailnet IPv4 address and a valid port.");
        };
        let bound_port = local.port();
        let display_ip = if bound_ip.is_unspecified() {
            suggested_host()
        } else {
            bound_ip.to_string()
        };
        let display_host = if bound_port == 80 {
            display_ip
        } else {
            format!("{display_ip}:{bound_port}")
        };
        let origin = format!("http://{display_host}");
        let connect_host = if bound_ip.is_unspecified() {
            format!("{}:{bound_port}", Ipv4Addr::LOCALHOST)
        } else if bound_port == 80 {
            bound_ip.to_string()
        } else {
            format!("{bound_ip}:{bound_port}")
        };
        let state = HubState::new()?;
        let host_link = format!("http://{connect_host}/#host={}", state.host_token());
        let hub_name = name
            .map(str::trim)
            .filter(|s| wire::valid_name(s))
            .map_or_else(default_host_name, str::to_owned);
        let info = Arc::new(HubInfo::new(hub_name, wire::engine(), bound_port));
        let stop = Arc::new(AtomicBool::new(false));
        let policy = Arc::new(UpgradePolicy {
            origin: (!bound_ip.is_unspecified()).then(|| origin.clone()),
            expected_host: (!bound_ip.is_unspecified()).then_some(display_host),
            bound_port,
            info: Arc::clone(&info),
        });
        let beacon = if port != 0 && !bound_ip.is_loopback() {
            spawn_responder(
                Arc::clone(&info),
                bound_ip,
                DISCOVERY_PORT,
                Arc::clone(&stop),
            )
        } else {
            None
        };
        let stop_flag = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name("seed-hub".into())
            .spawn(move || run_loop(listener, state, &policy, &stop_flag))
            .map_err(|_| "Could not start the cluster host thread.")?;
        Ok(Self {
            origin,
            host_link,
            stop,
            thread: Some(handle),
            beacon,
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn host_link(&self) -> &str {
        &self.host_link
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            handle.thread().unpark();
            let _ = handle.join();
        }
        if let Some(beacon) = self.beacon.take() {
            let _ = beacon.join();
        }
    }
}

impl Drop for EmbeddedHub {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_loop(
    listener: TcpListener,
    mut state: HubState,
    policy: &Arc<UpgradePolicy>,
    stop: &Arc<AtomicBool>,
) {
    let mut clients: HashMap<ConnId, Client> = HashMap::new();
    let mut next_id = 1_u64;
    let in_flight = Arc::new(AtomicUsize::new(0));
    let (tx, rx): (
        Sender<WebSocket<DeadlineStream>>,
        Receiver<WebSocket<DeadlineStream>>,
    ) = mpsc::channel();

    while !stop.load(Ordering::Acquire) {
        let unauth = clients.values().filter(|c| !c.authenticated).count();
        let mut active = accept_new(&listener, unauth, &in_flight, policy, stop, &tx);
        active |= drain_upgraded(&rx, &mut clients, &in_flight, &mut next_id);
        active |= poll_clients(&mut clients, &mut state);
        policy.info.set_online(state.host_online());
        policy.info.set_peers(state.online_peer_count());
        thread::park_timeout(if active { ACTIVE_SLEEP } else { IDLE_SLEEP });
    }
    policy.info.set_online(false);
    drop(clients);
    drop(listener);
}

fn drain_upgraded(
    rx: &Receiver<WebSocket<DeadlineStream>>,
    clients: &mut HashMap<ConnId, Client>,
    in_flight: &AtomicUsize,
    next_id: &mut u64,
) -> bool {
    let mut added = false;
    while let Ok(ws) = rx.try_recv() {
        in_flight.fetch_sub(1, Ordering::AcqRel);
        added = true;
        let now = Instant::now();
        let id = ConnId(*next_id);
        *next_id += 1;
        clients.insert(
            id,
            Client {
                ws,
                authenticated: false,
                opened_at: now,
                last_seen: now,
                last_ping: now,
                closing_at: None,
            },
        );
    }
    added
}

fn poll_clients(clients: &mut HashMap<ConnId, Client>, state: &mut HubState) -> bool {
    let now = Instant::now();
    let ids: Vec<ConnId> = clients.keys().copied().collect();
    let mut active = false;
    let mut remove = Vec::new();

    for id in ids {
        let Some(client) = clients.get_mut(&id) else {
            continue;
        };
        if let Some(since) = client.closing_at {
            let (did_drain, done) = drain_closing(client, now, since);
            active |= did_drain;
            if done {
                remove.push(id);
            }
            continue;
        }
        let (did_read, batch) = read_frames(client, now);
        active |= did_read;
        let helper_only = client.ws.get_ref().helper_only;
        for text in batch.messages {
            let (ok, actions) = state.receive(id, &text, helper_only);
            if let Some(c) = clients.get_mut(&id) {
                let was_auth = c.authenticated;
                c.authenticated = state.authenticated(id);
                if !was_auth && c.authenticated {
                    c.last_seen = now;
                    c.last_ping = now;
                }
                if !ok && !c.authenticated && c.closing_at.is_none() {
                    c.closing_at = Some(now);
                }
            }
            apply_actions(actions, clients, state, now);
            if clients.get(&id).is_none_or(|c| c.closing_at.is_some()) {
                break;
            }
        }
        let Some(client) = clients.get_mut(&id) else {
            continue;
        };
        if client.closing_at.is_some() {
            continue;
        }
        match batch.tail {
            ReadTail::Open => {}
            ReadTail::ProtocolError => {
                close_client(client, 4001, "Text required", now);
                let mut follow = Vec::new();
                state.leave_socket(id, &mut follow);
                apply_actions(follow, clients, state, now);
                continue;
            }
            ReadTail::Disconnected => {
                remove.push(id);
                continue;
            }
        }
        if !client.authenticated {
            if now.duration_since(client.opened_at) >= HANDSHAKE_TIMEOUT {
                remove.push(id);
            }
        } else if !state.authenticated(id) || now.duration_since(client.last_seen) > CLIENT_TIMEOUT
        {
            remove.push(id);
        } else if now.duration_since(client.last_ping) >= HEARTBEAT_INTERVAL {
            client.last_ping = now;
            apply_actions(
                vec![Action::Send {
                    conn: id,
                    text: "ping".to_owned(),
                }],
                clients,
                state,
                now,
            );
        } else if let Err(err) = client.ws.flush()
            && !is_would_block(&err)
        {
            remove.push(id);
        }
    }

    for id in remove {
        clients.remove(&id);
        let mut follow = Vec::new();
        state.leave_socket(id, &mut follow);
        apply_actions(follow, clients, state, now);
    }
    active
}
