//! Protocol-v1 hub state machine mirroring `web/scripts/cluster/hub.ts`.

use super::validate::{
    INVITE_TTL_MS, MAX_FRAME_BYTES, ct_eq, parse_configure, parse_report, random_token,
    valid_command,
};
use crate::wire;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct ConnId(pub u64);

#[derive(Debug)]
pub(super) enum Action {
    Send {
        conn: ConnId,
        text: String,
    },
    Close {
        conn: ConnId,
        code: u16,
        reason: &'static str,
    },
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Peer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub capacity: usize,
    pub workers: usize,
    pub enabled: bool,
    pub online: bool,
}

pub(super) struct Member {
    pub peer: Peer,
    pub token: String,
    pub socket: Option<ConnId>,
}

pub(super) struct Invite {
    pub token: String,
    pub expires_at: u64,
}

pub(super) struct HubState {
    pub(super) engine: String,
    pub(super) host_token: String,
    pub(super) host: Option<ConnId>,
    pub(super) generation: Option<String>,
    pub(super) members: Vec<Member>,
    pub(super) invite: Option<Invite>,
}

pub(super) fn push_json(conn: ConnId, payload: &Value, actions: &mut Vec<Action>) {
    actions.push(Action::Send {
        conn,
        text: payload.to_string(),
    });
}

pub(super) fn push_close(conn: ConnId, code: u16, reason: &'static str, actions: &mut Vec<Action>) {
    actions.push(Action::Close { conn, code, reason });
}

pub(super) fn deny(conn: ConnId, actions: &mut Vec<Action>) {
    push_close(conn, 4003, "Pairing expired or revoked", actions);
}

impl HubState {
    pub fn new() -> Result<Self, &'static str> {
        Ok(Self {
            engine: wire::engine(),
            host_token: random_token()?,
            host: None,
            generation: None,
            members: Vec::new(),
            invite: None,
        })
    }

    pub fn host_token(&self) -> &str {
        &self.host_token
    }

    pub fn authenticated(&self, conn: ConnId) -> bool {
        self.host == Some(conn) || self.members.iter().any(|m| m.socket == Some(conn))
    }

    fn member_index(&self, conn: ConnId) -> Option<usize> {
        self.members.iter().position(|m| m.socket == Some(conn))
    }

    pub(super) fn send_roster(&self, actions: &mut Vec<Action>) {
        if let Some(host) = self.host {
            let peers: Vec<&Peer> = self.members.iter().map(|m| &m.peer).collect();
            push_json(host, &json!({"type": "roster", "peers": peers}), actions);
        }
    }

    pub(super) fn revoke(&mut self, actions: &mut Vec<Action>) {
        self.invite = None;
        if let Some(host) = self.host {
            push_json(
                host,
                &json!({"type": "invitation", "invite": Value::Null}),
                actions,
            );
        }
    }

    pub(super) fn find_member_by_token(&self, token: &str) -> Option<usize> {
        let mut found = None;
        for (i, member) in self.members.iter().enumerate() {
            if ct_eq(token, &member.token) {
                found = Some(i);
            }
        }
        found
    }

    pub fn receive(&mut self, conn: ConnId, text: &str, now_ms: u64) -> (bool, Vec<Action>) {
        let mut actions = Vec::new();
        let Ok(message) = serde_json::from_str::<Value>(text) else {
            push_close(conn, 4001, "Invalid message", &mut actions);
            return (false, actions);
        };
        if self.host == Some(conn) {
            self.control(&message, now_ms, &mut actions);
            return (true, actions);
        }
        let Some(index) = self.member_index(conn) else {
            if message.get("type").and_then(Value::as_str) == Some("hello") {
                self.hello(conn, &message, now_ms, &mut actions);
            } else {
                deny(conn, &mut actions);
            }
            return (self.authenticated(conn), actions);
        };
        match message.get("type").and_then(Value::as_str) {
            Some("leave") => {
                self.members.remove(index);
                push_close(conn, 4003, "Disconnected", &mut actions);
                self.send_roster(&mut actions);
                (false, actions)
            }
            Some("progress" | "failed") => {
                let Some(report) = parse_report(&message) else {
                    push_close(conn, 4001, "Invalid message", &mut actions);
                    return (false, actions);
                };
                let peer = &self.members[index].peer;
                if !peer.enabled {
                    return (true, actions);
                }
                let text = json!({"type": "report", "id": peer.id, "report": report}).to_string();
                if text.len() > MAX_FRAME_BYTES {
                    push_close(conn, 4001, "Invalid message", &mut actions);
                    return (false, actions);
                }
                if let Some(host) = self.host {
                    actions.push(Action::Send { conn: host, text });
                }
                (true, actions)
            }
            _ => (true, actions),
        }
    }

    fn control(&mut self, msg: &Value, now_ms: u64, actions: &mut Vec<Action>) {
        match msg.get("type").and_then(Value::as_str) {
            Some("invite") => {
                let Ok(token) = random_token() else { return };
                let expires_at = now_ms.saturating_add(INVITE_TTL_MS);
                self.invite = Some(Invite {
                    token: token.clone(),
                    expires_at,
                });
                if let Some(host) = self.host {
                    push_json(
                        host,
                        &json!({"type": "invitation", "invite": {"token": token, "expiresAt": expires_at}}),
                        actions,
                    );
                }
            }
            Some("revoke") => self.revoke(actions),
            Some(kind @ ("forget" | "configure" | "send")) => {
                let Some(id) = msg.get("id").and_then(Value::as_str) else {
                    return;
                };
                let Some(index) = self.members.iter().position(|m| m.peer.id == id) else {
                    return;
                };
                self.control_member(kind, index, msg, actions);
            }
            _ => {}
        }
    }

    fn control_member(&mut self, kind: &str, index: usize, msg: &Value, actions: &mut Vec<Action>) {
        match kind {
            "forget" => {
                if let Some(socket) = self.members.remove(index).socket {
                    push_close(socket, 4003, "Removed by controller", actions);
                }
                self.send_roster(actions);
            }
            "configure" => {
                let peer = &self.members[index].peer;
                let Some(patch) =
                    parse_configure(msg, peer.capacity, peer.workers, peer.enabled, &peer.name)
                else {
                    return;
                };
                let member = &mut self.members[index];
                member.peer.workers = patch.workers;
                member.peer.enabled = patch.enabled;
                member.peer.name = patch.name;
                if let Some(socket) = member.socket {
                    push_json(
                        socket,
                        &json!({"type": "settings", "peer": &member.peer}),
                        actions,
                    );
                }
                self.send_roster(actions);
            }
            "send" => {
                let member = &self.members[index];
                if let (Some(socket), Some(cmd)) = (member.socket, msg.get("command"))
                    && valid_command(
                        cmd,
                        member.peer.enabled,
                        member.peer.workers,
                        member.peer.capacity,
                    )
                {
                    push_json(socket, cmd, actions);
                }
            }
            _ => {}
        }
    }

    pub fn leave_socket(&mut self, conn: ConnId, actions: &mut Vec<Action>) {
        if self.host == Some(conn) {
            self.host = None;
            self.invite = None;
            for member in &self.members {
                if let Some(socket) = member.socket {
                    push_json(socket, &json!({"type": "stop"}), actions);
                }
            }
        } else if let Some(index) = self.member_index(conn) {
            self.members[index].socket = None;
            self.members[index].peer.online = false;
            self.send_roster(actions);
        }
    }
}
