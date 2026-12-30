//! Regression tests for embedded hub frame batching, heartbeats, close grace,
//! and HTTP upgrade header/deadline enforcement.

use super::{WAIT, read_close_code, ws_url};
use crate::hub::EmbeddedHub;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, connect as ws_connect, stream::MaybeTlsStream};

fn read_json_skipping_pings(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> Value {
    let start = Instant::now();
    while start.elapsed() < WAIT {
        match ws.read() {
            Ok(Message::Text(text)) if text == "ping" => {
                let _ = ws.send(Message::text("pong"));
            }
            Ok(Message::Text(text)) => return serde_json::from_str(&text).unwrap(),
            Ok(_) => {}
            Err(err) => panic!("expected JSON text frame, got {err:?}"),
        }
    }
    panic!("timed out waiting for JSON message");
}

fn send_raw_upgrade(addr: SocketAddr, request: &str) -> String {
    let mut raw = TcpStream::connect(addr).unwrap();
    raw.set_read_timeout(Some(WAIT)).unwrap();
    raw.write_all(request.as_bytes()).unwrap();
    let mut resp = [0_u8; 128];
    let n = raw.read(&mut resp).unwrap();
    String::from_utf8_lossy(&resp[..n]).into_owned()
}

#[test]
fn leave_followed_immediately_by_close_removes_peer_from_roster() {
    let mut hub = EmbeddedHub::start(Some("127.0.0.1"), 0).unwrap();
    let origin = hub.origin().to_owned();
    let host_token = hub.host_link().split("#host=").nth(1).unwrap().to_owned();
    let socket_url = ws_url(&origin);

    let (mut host, _) = ws_connect(&socket_url).unwrap();
    host.send(Message::text(
        json!({
            "type": "hello", "version": 1, "engine": crate::wire::engine(),
            "role": "host", "token": host_token,
            "generation": "33333333333333333333333333333333"
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(read_json_skipping_pings(&mut host)["type"], "roster");

    host.send(Message::text(json!({"type": "invite"}).to_string()))
        .unwrap();
    let inv = read_json_skipping_pings(&mut host);
    let invite_token = inv["invite"]["token"].as_str().unwrap().to_owned();

    let (mut helper, _) = ws_connect(&socket_url).unwrap();
    helper
        .send(Message::text(
            json!({
                "type": "hello", "version": 1, "engine": crate::wire::engine(),
                "role": "join", "token": invite_token,
                "device": {"name": "LeavingHelper", "capacity": 1, "kind": "native"}
            })
            .to_string(),
        ))
        .unwrap();
    assert_eq!(read_json_skipping_pings(&mut helper)["type"], "paired");

    // Drain the revoke invitation update and the roster containing the helper.
    let mut saw_peer = false;
    while !saw_peer {
        let msg = read_json_skipping_pings(&mut host);
        if msg["type"] == "roster" && msg["peers"].as_array().is_some_and(|p| p.len() == 1) {
            saw_peer = true;
        }
    }

    // Send `leave` and immediately follow it with a WebSocket Close frame in the
    // same burst so both frames land in a single `read_frames()` batch.
    helper
        .write(Message::text(json!({"type": "leave"}).to_string()))
        .unwrap();
    helper.close(None).unwrap();
    helper.flush().unwrap();

    // The hub must still process `leave` before handling `Close`, removing the
    // peer completely (`peers: []`) rather than merely marking it offline.
    let roster = read_json_skipping_pings(&mut host);
    assert_eq!(roster["type"], "roster");
    assert_eq!(
        roster["peers"].as_array().unwrap().len(),
        0,
        "expected peer to be removed from roster, got {roster}"
    );

    hub.stop();
}

#[test]
fn unauthenticated_pong_is_rejected_with_4001_and_queued_frames_preserve_close_code() {
    let mut hub = EmbeddedHub::start(Some("127.0.0.1"), 0).unwrap();
    let socket_url = ws_url(hub.origin());

    let (mut client, _) = ws_connect(&socket_url).unwrap();
    // Queue an unauthenticated "pong" followed immediately by extra text frames
    // to exercise both unauthenticated pong rejection (4001) and the closing grace loop.
    client.write(Message::text("pong")).unwrap();
    client.write(Message::text("extra-1")).unwrap();
    client.write(Message::text("extra-2")).unwrap();
    client.flush().unwrap();
    assert_eq!(read_close_code(&mut client), 4001);

    hub.stop();
}

#[test]
fn duplicate_host_or_origin_headers_are_rejected_with_403_and_stop_interrupts_stalled_upgrade() {
    let mut hub = EmbeddedHub::start(Some("127.0.0.1"), 0).unwrap();
    let origin = hub.origin().to_owned();
    let host_hdr = origin.strip_prefix("http://").unwrap();
    let addr: SocketAddr = host_hdr.parse().unwrap();

    let dup_host = format!(
        "GET /cluster/socket HTTP/1.1\r\n\
         Host: {host_hdr}\r\n\
         Host: {host_hdr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    let resp = send_raw_upgrade(addr, &dup_host);
    assert!(
        resp.starts_with("HTTP/1.1 403"),
        "expected 403 for duplicate Host, got: {resp:?}"
    );

    let dup_origin = format!(
        "GET /cluster/socket HTTP/1.1\r\n\
         Host: {host_hdr}\r\n\
         Origin: {origin}\r\n\
         Origin: {origin}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    let resp = send_raw_upgrade(addr, &dup_origin);
    assert!(
        resp.starts_with("HTTP/1.1 403"),
        "expected 403 for duplicate Origin, got: {resp:?}"
    );

    // Open a stalled TCP connection that never finishes HTTP upgrade headers,
    // then stop the hub and verify the accept thread closes it promptly (well under 2s).
    let mut stalled = TcpStream::connect(addr).unwrap();
    stalled
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    stalled
        .write_all(b"GET /cluster/socket HTTP/1.1\r\n")
        .unwrap();
    let started = Instant::now();
    hub.stop();
    let mut buf = [0_u8; 16];
    let _ = stalled.read(&mut buf);
    assert!(
        started.elapsed() < Duration::from_millis(800),
        "stalled upgrade should abort promptly on stop, took {:?}",
        started.elapsed()
    );
}
