//! Each WebSocket owns its complete set of remote leases. A reset withdraws
//! those leases and clears pending invitations before another handshake.

use super::{
    App, Shared,
    scheduler::Scan,
    view::{Invite, Peer},
};
use crate::{
    transport::{self, Fault, INTERRUPTED, INVALID, Socket, TIMEOUT},
    wire,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use url::Url;

const POLL: Duration = Duration::from_millis(20);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Invitation {
    token: String,
    expires_at: u64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Event {
    Roster { peers: Vec<Peer> },
    Invitation { invite: Option<Invitation> },
    Report { id: String, report: Value },
}

impl App {
    fn receive(&mut self, event: Event) -> Result<Option<(String, Value)>, Fault> {
        let view = &mut self.view;
        match event {
            Event::Roster { mut peers } => {
                if peers.len() > 16 {
                    return Err(Fault::End(INVALID));
                }
                for (i, peer) in peers.iter().enumerate() {
                    if !peer.valid() || peers[..i].iter().any(|p| p.id == peer.id) {
                        return Err(Fault::End(INVALID));
                    }
                }
                for peer in &mut peers {
                    if let Some(old) = view.peers.iter_mut().find(|old| old.id == peer.id) {
                        peer.stats = std::mem::take(&mut old.stats);
                        if (!old.online && peer.online) || old.enabled != peer.enabled {
                            peer.stats.error = None;
                        }
                    }
                }
                view.peers = peers;
                view.state = "online";
            }
            _ if view.state != "online" => return Err(Fault::End(INVALID)),
            Event::Invitation { invite } => {
                view.invite = if let Some(invite) = invite {
                    if !wire::valid_token(&invite.token) {
                        return Err(Fault::End(INVALID));
                    }
                    let origin = view.origin.as_deref().ok_or(Fault::End(INVALID))?;
                    Some(Invite {
                        link: format!("{origin}/join#join={}", invite.token),
                        expires_at: invite.expires_at,
                    })
                } else {
                    None
                };
            }
            Event::Report { id, report } => {
                if view
                    .peers
                    .iter()
                    .any(|p| p.id == id && p.enabled && p.online)
                {
                    return Ok(Some((id, report)));
                }
            }
        }
        Ok(None)
    }
}

#[derive(Default)]
struct Session {
    scan: Option<Scan>,
    paired: bool,
    generation: Option<String>,
}

impl Session {
    /// Issue a single takeover, even if we lose its first roster. Subsequent
    /// hellos can only resume this generation of the controller.
    fn hello(&mut self, token: &str) -> Result<String, Fault> {
        let mut hello = json!({
            "type":"hello","role":"host","version":1,"engine":wire::engine()
        });
        if let Some(generation) = &self.generation {
            hello["token"] = json!(generation);
            hello["resume"] = json!(true);
        } else {
            let mut bytes = [0; 16];
            rustls::crypto::ring::default_provider()
                .secure_random
                .fill(&mut bytes)
                .map_err(|_| Fault::End("Could not generate a controller credential."))?;
            let generation = format!("{:032x}", u128::from_be_bytes(bytes));
            hello["token"] = json!(token);
            hello["generation"] = json!(generation);
            self.generation = Some(generation);
        }
        Ok(hello.to_string())
    }

    /// Do not block cancellation or local workers on DNS, TLS or a retry.
    fn offline(&mut self, shared: &Shared) -> bool {
        let retired = {
            let mut app = shared.lock();
            if app.stopped {
                return false;
            }
            app.view.offline();
            app.outbox.clear();
            Scan::tick(&mut self.scan, &mut app, None).1
        };
        drop(retired);
        true
    }

    fn dial(&mut self, shared: &Shared, url: &Url) -> Result<Socket, Fault> {
        let (sender, result) = mpsc::channel();
        let url = url.clone();
        thread::Builder::new()
            .name("seed-connect".into())
            .spawn(move || {
                let _ = sender.send(transport::connect(&url, POLL));
            })
            .map_err(|_| Fault::End("Could not start a connection thread."))?;
        loop {
            match result.recv_timeout(POLL) {
                Ok(response) => return response,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let retired = {
                        let mut app = shared.lock();
                        if app.stopped {
                            return Err(Fault::Offline);
                        }
                        Scan::tick(&mut self.scan, &mut app, None).1
                    };
                    drop(retired);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Fault::Offline),
            }
        }
    }

    fn serve(&mut self, shared: &Shared, url: &Url, token: &str) -> Result<(), Fault> {
        let mut socket = self.dial(shared, url)?;
        if shared.lock().stopped {
            return Ok(());
        }
        transport::send(&mut socket, self.hello(token)?)?;
        let mut last = Instant::now();
        'serve: loop {
            let message = match transport::read::<Event>(&mut socket) {
                Ok(event) => {
                    last = Instant::now();
                    event
                }
                Err(Fault::Timeout) if last.elapsed() <= TIMEOUT => None,
                Err(fault) => return Err(fault),
            };
            let (output, retired) = {
                let mut app = shared.lock();
                if app.stopped {
                    break;
                }
                let report = if let Some(event) = message {
                    app.receive(event)?
                } else {
                    None
                };
                self.paired |= app.view.state == "online";
                Scan::tick(&mut self.scan, &mut app, report)
            };
            drop(retired);
            for message in output {
                if shared.lock().stopped {
                    break 'serve;
                }
                transport::send(&mut socket, message.to_string())?;
            }
        }
        let _ = socket.close(None);
        Ok(())
    }
}

pub(super) fn run(shared: &Shared, url: &Url, token: &str) -> &'static str {
    let mut session = Session::default();
    let mut delay = Duration::from_millis(500);
    let started = Instant::now();
    loop {
        let connected = Instant::now();
        match session.serve(shared, url, token) {
            Ok(()) => break,
            Err(Fault::End(message)) => return message,
            Err(_) if !session.paired && started.elapsed() > TIMEOUT => return INTERRUPTED,
            Err(_) => {}
        }
        if connected.elapsed() >= TIMEOUT {
            delay = Duration::from_millis(500);
        }
        let retry = Instant::now() + delay;
        loop {
            if !session.offline(shared) {
                return INTERRUPTED;
            }
            let remaining = retry.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            thread::park_timeout(POLL.min(remaining));
        }
        delay = (delay * 2).min(Duration::from_secs(10));
    }
    INTERRUPTED
}

#[cfg(test)]
mod tests {
    use super::{App, Event};
    use crate::controller::view::{Peer, View};
    use serde_json::json;

    fn peer(online: bool, enabled: bool) -> Peer {
        serde_json::from_value(json!({
            "id": "p1",
            "name": "Desk",
            "kind": "native",
            "enabled": enabled,
            "online": online,
            "capacity": 2,
            "workers": 1
        }))
        .unwrap()
    }

    #[test]
    fn roster_clears_peer_error_on_reconnect_or_toggle_while_idle() {
        let mut app = App {
            view: View {
                state: "online",
                peers: vec![peer(false, true)],
                ..View::idle()
            },
            run: None,
            outbox: Vec::new(),
            stopped: false,
            error_observed: false,
            hub: None,
        };
        app.view.peers[0].stats.error = Some("No progress");
        // Reconnecting (!old.online && peer.online) clears error while idle.
        app.receive(Event::Roster {
            peers: vec![peer(true, true)],
        })
        .unwrap();
        assert_eq!(app.view.peers[0].stats.error, None);

        // Toggling enabled (old.enabled != peer.enabled) clears error while idle.
        app.view.peers[0].stats.error = Some("Invalid progress");
        app.receive(Event::Roster {
            peers: vec![peer(true, false)],
        })
        .unwrap();
        assert_eq!(app.view.peers[0].stats.error, None);
    }
}
