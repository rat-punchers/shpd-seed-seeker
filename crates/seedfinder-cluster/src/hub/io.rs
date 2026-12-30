//! Socket I/O, action application, and close handling for the embedded hub.

use super::{
    accept::DeadlineStream,
    state::{Action, ConnId, HubState},
};
use std::{
    collections::HashMap,
    io::ErrorKind,
    time::{Duration, Instant},
};
use tungstenite::{
    Error, Message, WebSocket,
    protocol::{CloseFrame, frame::coding::CloseCode},
};

pub(super) const CLOSE_GRACE: Duration = Duration::from_millis(250);

pub(super) struct Client {
    pub ws: WebSocket<DeadlineStream>,
    pub authenticated: bool,
    pub opened_at: Instant,
    pub last_seen: Instant,
    pub last_ping: Instant,
    pub closing_at: Option<Instant>,
}

pub(super) enum ReadTail {
    Open,
    ProtocolError,
    Disconnected,
}

pub(super) struct ReadBatch {
    pub messages: Vec<String>,
    pub tail: ReadTail,
}

pub(super) fn is_would_block(err: &Error) -> bool {
    matches!(err, Error::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

pub(super) fn close_client(client: &mut Client, code: u16, reason: &'static str, now: Instant) {
    let _ = client.ws.close(Some(CloseFrame {
        code: CloseCode::from(code),
        reason: reason.into(),
    }));
    let _ = client.ws.flush();
    client.closing_at = Some(now);
}

pub(super) fn drain_closing(client: &mut Client, now: Instant, since: Instant) -> (bool, bool) {
    let mut active = false;
    if let Err(err) = client.ws.flush()
        && !is_would_block(&err)
    {
        return (false, true);
    }
    for _ in 0..16 {
        match client.ws.read() {
            Ok(
                Message::Text(_)
                | Message::Binary(_)
                | Message::Ping(_)
                | Message::Pong(_)
                | Message::Frame(_),
            ) => active = true,
            Err(err) if is_would_block(&err) => break,
            Ok(Message::Close(_)) | Err(_) => return (active, true),
        }
    }
    (active, now.duration_since(since) >= CLOSE_GRACE)
}

pub(super) fn read_frames(client: &mut Client, now: Instant) -> (bool, ReadBatch) {
    let mut active = false;
    let mut messages = Vec::new();
    let mut tail = ReadTail::Open;
    for _ in 0..16 {
        match client.ws.read() {
            Ok(Message::Text(text)) => {
                active = true;
                if client.authenticated && text.as_str() == "pong" {
                    client.last_seen = now;
                } else {
                    messages.push(text.to_string());
                }
            }
            Ok(Message::Binary(_)) | Err(Error::Capacity(_)) => {
                tail = ReadTail::ProtocolError;
                break;
            }
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
            Err(err) if is_would_block(&err) => break,
            Ok(Message::Close(_) | Message::Frame(_)) | Err(_) => {
                tail = ReadTail::Disconnected;
                break;
            }
        }
    }
    (active, ReadBatch { messages, tail })
}

pub(super) fn apply_actions(
    actions: Vec<Action>,
    clients: &mut HashMap<ConnId, Client>,
    state: &mut HubState,
    now: Instant,
) {
    let mut overloaded = Vec::new();
    for action in actions {
        match action {
            Action::Send { conn, text } => {
                if let Some(client) = clients.get_mut(&conn)
                    && client.closing_at.is_none()
                {
                    match client.ws.write(Message::Text(text.into())) {
                        Ok(()) => {
                            if let Err(err) = client.ws.flush()
                                && !is_would_block(&err)
                            {
                                overloaded.push((conn, false));
                            }
                        }
                        Err(Error::WriteBufferFull(_)) => overloaded.push((conn, true)),
                        Err(err) if is_would_block(&err) => {}
                        Err(_) => overloaded.push((conn, false)),
                    }
                }
            }
            Action::Close { conn, code, reason } => {
                if let Some(client) = clients.get_mut(&conn) {
                    close_client(client, code, reason, now);
                }
                if code == 4001 {
                    let mut follow = Vec::new();
                    state.leave_socket(conn, &mut follow);
                    apply_actions(follow, clients, state, now);
                }
            }
        }
    }
    for (conn, congestion) in overloaded {
        let mut follow = Vec::new();
        state.leave_socket(conn, &mut follow);
        if congestion && let Some(client) = clients.get_mut(&conn) {
            close_client(client, 4000, "Connection overloaded", now);
        } else {
            clients.remove(&conn);
        }
        apply_actions(follow, clients, state, now);
    }
}
