//! Non-blocking WebSocket server backing the embedded cluster hub.

use super::{
    accept::{DeadlineStream, UpgradePolicy, accept_new},
    io::{
        Client, ReadTail, apply_actions, close_client, drain_closing, is_would_block, read_frames,
    },
    parse_bind_host,
    state::{Action, ConnId, HubState},
};
use std::{
    collections::HashMap,
    net::{IpAddr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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
}

impl EmbeddedHub {
    pub fn start(host: Option<&str>, port: u16) -> Result<Self, &'static str> {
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
        let default_port = bound_port == 80;
        let expected_host = if default_port {
            bound_ip.to_string()
        } else {
            format!("{bound_ip}:{bound_port}")
        };
        let origin = format!("http://{expected_host}");
        let state = HubState::new()?;
        let host_link = format!("{origin}/#host={}", state.host_token());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let policy = Arc::new(UpgradePolicy {
            origin: origin.clone(),
            expected_host,
            default_port,
        });
        let handle = thread::Builder::new()
            .name("seed-hub".into())
            .spawn(move || run_loop(listener, state, &policy, &stop_flag))
            .map_err(|_| "Could not start the cluster host thread.")?;
        Ok(Self {
            origin,
            host_link,
            stop,
            thread: Some(handle),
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
    }
}

impl Drop for EmbeddedHub {
    fn drop(&mut self) {
        self.stop();
    }
}

fn epoch_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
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
        thread::park_timeout(if active { ACTIVE_SLEEP } else { IDLE_SLEEP });
    }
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
    let now_ms = epoch_ms();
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
        for text in batch.messages {
            let (ok, actions) = state.receive(id, &text, now_ms);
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
