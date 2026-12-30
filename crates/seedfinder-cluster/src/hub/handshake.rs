//! Handshake (`hello`) handling for host, join, and resume connections.

use super::{
    state::{Action, ConnId, HubState, Member, Peer, deny, push_close, push_json},
    validate::{MAX_FRAME_BYTES, VERSION, ct_eq, parse_device, random_peer_id, random_token},
};
use crate::wire::valid_token;
use serde_json::{Value, json};

impl HubState {
    pub(super) fn hello(
        &mut self,
        conn: ConnId,
        msg: &Value,
        now_ms: u64,
        actions: &mut Vec<Action>,
    ) {
        if msg.get("version").and_then(Value::as_u64) != Some(VERSION)
            || msg.get("engine").and_then(Value::as_str) != Some(self.engine.as_str())
        {
            push_close(conn, 4004, "Engine or protocol mismatch", actions);
            return;
        }
        let Some(token) = msg.get("token").and_then(Value::as_str) else {
            deny(conn, actions);
            return;
        };
        match msg.get("role").and_then(Value::as_str) {
            Some("host") => self.hello_host(conn, msg, token, actions),
            Some("join") => self.hello_join(conn, msg, token, now_ms, actions),
            Some("resume") => self.hello_resume(conn, token, actions),
            _ => deny(conn, actions),
        }
    }

    fn hello_host(&mut self, conn: ConnId, msg: &Value, token: &str, actions: &mut Vec<Action>) {
        if let Some(resume) = msg.get("resume") {
            let ok = resume.as_bool() == Some(true)
                && self.generation.as_deref().is_some_and(|g| ct_eq(token, g));
            if !ok {
                push_close(
                    conn,
                    4002,
                    "Controller opened in another tab or app",
                    actions,
                );
                return;
            }
        } else {
            let valid = msg
                .get("generation")
                .and_then(Value::as_str)
                .filter(|g| valid_token(g) && !ct_eq(g, &self.host_token));
            let Some(generation) = valid.filter(|_| ct_eq(token, &self.host_token)) else {
                deny(conn, actions);
                return;
            };
            self.generation = Some(generation.to_owned());
        }
        if let Some(previous) = self.host {
            self.leave_socket(previous, actions);
            push_close(
                previous,
                4002,
                "Controller opened in another tab or app",
                actions,
            );
        }
        self.host = Some(conn);
        self.send_roster(actions);
    }

    fn hello_join(
        &mut self,
        conn: ConnId,
        msg: &Value,
        token: &str,
        now_ms: u64,
        actions: &mut Vec<Action>,
    ) {
        let valid_invite = self
            .invite
            .as_ref()
            .is_some_and(|inv| inv.expires_at > now_ms && ct_eq(token, &inv.token));
        let Some(device) = parse_device(msg) else {
            deny(conn, actions);
            return;
        };
        if self.host.is_none() || !valid_invite {
            deny(conn, actions);
            return;
        }
        let (Ok(paired_token), Ok(id)) = (random_token(), random_peer_id()) else {
            deny(conn, actions);
            return;
        };
        let peer = Peer {
            id,
            name: device.name,
            kind: device.kind,
            capacity: device.capacity,
            workers: device.capacity,
            enabled: true,
            online: true,
        };
        let mut peers: Vec<&Peer> = self.members.iter().map(|m| &m.peer).collect();
        peers.push(&peer);
        if json!({"type": "roster", "peers": peers}).to_string().len() > MAX_FRAME_BYTES {
            deny(conn, actions);
            return;
        }
        self.revoke(actions);
        push_json(
            conn,
            &json!({"type": "paired", "peer": &peer, "token": &paired_token}),
            actions,
        );
        self.members.push(Member {
            peer,
            token: paired_token,
            socket: Some(conn),
        });
        self.send_roster(actions);
    }

    fn hello_resume(&mut self, conn: ConnId, token: &str, actions: &mut Vec<Action>) {
        let Some(index) = self.find_member_by_token(token) else {
            deny(conn, actions);
            return;
        };
        if let Some(previous) = self.members[index].socket {
            self.leave_socket(previous, actions);
            push_close(previous, 4002, "Environment opened in another tab", actions);
        }
        let member = &mut self.members[index];
        member.socket = Some(conn);
        member.peer.online = true;
        push_json(
            conn,
            &json!({"type": "paired", "peer": &member.peer, "token": token}),
            actions,
        );
        self.send_roster(actions);
    }
}
