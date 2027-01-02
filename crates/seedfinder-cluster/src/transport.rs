//! Shared WebSocket transport with bounded frames, heartbeat and close reasons.

use std::{
    hash::{BuildHasher, RandomState},
    io::ErrorKind,
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};
use tungstenite::{
    Error, HandshakeError, Message, WebSocket, client_tls_with_config, protocol::WebSocketConfig,
    stream::MaybeTlsStream,
};

pub(crate) type Socket = WebSocket<MaybeTlsStream<TcpStream>>;
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const INVALID: &str = "Invalid cluster response. Check the host and try again.";
pub(crate) const INTERRUPTED: &str =
    "Could not reach the cluster. Check the address or link and network.";
pub(crate) const ROOM_NOT_FOUND: &str = "Cluster room not found or expired. Request a new link.";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_ADDRS: usize = 8;
const MAX_MESSAGE_BYTES: usize = 512 * 1024;

/// Adds 0–25% positive jitter to a reconnect backoff duration.
pub(crate) fn jittered(base: Duration) -> Duration {
    let extra_ms = u64::try_from(base.as_millis() / 4).unwrap_or(u64::MAX);
    if extra_ms == 0 {
        return base;
    }
    let jitter = RandomState::new().hash_one(extra_ms) % (extra_ms + 1);
    base + Duration::from_millis(jitter)
}

#[derive(Debug)]
pub(crate) enum Fault {
    Offline,
    Timeout,
    End(&'static str),
}

fn connect_tcp(addrs: &[SocketAddr], deadline: Instant) -> Result<TcpStream, Fault> {
    for addr in addrs.iter().take(MAX_ADDRS) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Fault::Offline);
        }
        if let Ok(stream) = TcpStream::connect_timeout(addr, remaining) {
            return Ok(stream);
        }
    }
    Err(Fault::Offline)
}

pub(crate) fn connect(url: &url::Url, poll: Duration) -> Result<Socket, Fault> {
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    let addrs = url.socket_addrs(|| None).map_err(|_| Fault::Offline)?;
    let tcp = connect_tcp(&addrs, deadline)?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(Fault::Offline);
    }
    tcp.set_nodelay(true).map_err(|_| Fault::Offline)?;
    tcp.set_read_timeout(Some(remaining))
        .map_err(|_| Fault::Offline)?;
    tcp.set_write_timeout(Some(remaining))
        .map_err(|_| Fault::Offline)?;
    // Bound both single frames and reassembled messages before JSON decoding.
    let limit = Some(MAX_MESSAGE_BYTES);
    let config = WebSocketConfig::default()
        .max_message_size(limit)
        .max_frame_size(limit);
    // This handshake does not follow redirects. In particular, a bearer
    // credential can never be redirected to a different origin.
    let (socket, _) =
        client_tls_with_config(url.as_str(), tcp, Some(config), None).map_err(|err| match err {
            HandshakeError::Failure(Error::Http(resp))
                if resp.status().as_u16() == 404 && url.path() == "/cluster/socket" =>
            {
                Fault::End(ROOM_NOT_FOUND)
            }
            _ => Fault::Offline,
        })?;
    set_poll(&socket, poll)?;
    Ok(socket)
}

/// How long a read waits for the next message before it times out.
pub(crate) fn set_poll(socket: &Socket, poll: Duration) -> Result<(), Fault> {
    let stream = match socket.get_ref() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::Rustls(tls) => &tls.sock,
        _ => return Err(Fault::Offline),
    };
    stream
        .set_read_timeout(Some(poll))
        .map_err(|_| Fault::Offline)
}

pub(crate) fn send(
    socket: &mut Socket,
    text: impl Into<tungstenite::Utf8Bytes>,
) -> Result<(), Fault> {
    socket
        .send(Message::Text(text.into()))
        .map_err(|_| Fault::Offline)
}

pub(crate) fn read<T: serde::de::DeserializeOwned>(
    socket: &mut Socket,
) -> Result<Option<T>, Fault> {
    read_message(socket, false)
}

pub(crate) fn read_pool<T: serde::de::DeserializeOwned>(
    socket: &mut Socket,
) -> Result<Option<T>, Fault> {
    read_message(socket, true)
}

fn read_message<T: serde::de::DeserializeOwned>(
    socket: &mut Socket,
    pool: bool,
) -> Result<Option<T>, Fault> {
    let invalid = if pool {
        Fault::Offline
    } else {
        Fault::End(INVALID)
    };
    match socket.read() {
        Ok(Message::Text(text)) if text == "ping" => {
            send(socket, "pong")?;
            Ok(None)
        }
        Ok(Message::Text(text)) if text == "pong" => Ok(None),
        Ok(Message::Text(text)) => serde_json::from_str(&text).map(Some).map_err(|_| invalid),
        Ok(Message::Binary(_)) => Err(invalid),
        Ok(Message::Close(Some(reason))) => Err(match u16::from(reason.code) {
            4004 => Fault::End("Engine or protocol mismatch. Use the same Seed Seeker release."),
            // The pool also uses 4001 for handshake timeouts and 4003 for overload.
            _ if pool => Fault::Offline,
            4001 => Fault::End(INVALID),
            4002 => Fault::End("This environment connected in another tab or app."),
            4003 => Fault::End("Disconnected by controller or host unavailable."),
            _ => Fault::Offline,
        }),
        Ok(Message::Ping(_) | Message::Pong(_)) => Ok(None),
        Err(Error::Io(error))
            if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            Err(Fault::Timeout)
        }
        _ => Err(Fault::Offline),
    }
}

#[cfg(test)]
mod tests {
    use super::{Fault, INVALID, MAX_ADDRS, ROOM_NOT_FOUND, connect, connect_tcp, read};
    use std::{
        io::{Read as _, Write as _},
        net::{SocketAddr, TcpListener},
        thread,
        time::{Duration, Instant},
    };
    use tungstenite::{Message, accept};

    #[test]
    fn connect_maps_http_404_upgrade_rejection_to_permanent_end() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            let mut buf = [0_u8; 1024];
            let _ = tcp.read(&mut buf);
            let _ = tcp.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        });
        let url = url::Url::parse(&format!("ws://{addr}/cluster/socket?room=x")).unwrap();
        let outcome = connect(&url, Duration::from_secs(1));
        assert!(matches!(outcome, Err(Fault::End(msg)) if msg == ROOM_NOT_FOUND));
        server.join().unwrap();

        // Pool 404s are transient deployment/routing hiccups, not expired rooms.
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            let mut buf = [0_u8; 1024];
            let _ = tcp.read(&mut buf);
            let _ = tcp.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        });
        let pool_url = url::Url::parse(&format!("ws://{addr}/cluster/pool")).unwrap();
        let outcome = connect(&pool_url, Duration::from_secs(1));
        assert!(matches!(outcome, Err(Fault::Offline)));
        server.join().unwrap();
    }

    #[test]
    fn connect_tcp_respects_expired_deadline_and_caps_address_count() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let good = listener.local_addr().unwrap();
        let expired = Instant::now()
            .checked_sub(Duration::from_millis(1))
            .unwrap();
        assert!(matches!(connect_tcp(&[good], expired), Err(Fault::Offline)));

        // Bind and immediately drop a listener to get a closed loopback port.
        let closed = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let mut addrs: Vec<SocketAddr> = vec![closed; MAX_ADDRS];
        addrs.push(good);
        let deadline = Instant::now() + Duration::from_secs(2);
        assert!(matches!(connect_tcp(&addrs, deadline), Err(Fault::Offline)));
    }

    #[test]
    fn read_treats_binary_frames_as_permanent_protocol_errors() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = accept(tcp).unwrap();
            ws.send(Message::Binary(vec![0, 1, 2].into())).unwrap();
            let _ = ws.read();
        });
        let url = url::Url::parse(&format!("ws://{addr}/cluster/socket")).unwrap();
        let mut client = connect(&url, Duration::from_secs(2)).unwrap();
        let outcome = read::<serde_json::Value>(&mut client);
        assert!(matches!(outcome, Err(Fault::End(msg)) if msg == INVALID));
        drop(client);
        server.join().unwrap();
    }

    #[test]
    fn inbound_limits_apply_to_whole_and_fragmented_pool_messages() {
        use super::{MAX_MESSAGE_BYTES, read_pool};
        use tungstenite::protocol::frame::{
            Frame,
            coding::{Data, OpCode},
        };

        for fragmented in [false, true] {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let addr = listener.local_addr().unwrap();
            let server = thread::spawn(move || {
                let (tcp, _) = listener.accept().unwrap();
                let mut ws = accept(tcp).unwrap();
                // Valid JSON, exactly one byte over the limit.
                let spaces = " ".repeat(MAX_MESSAGE_BYTES);
                if fragmented {
                    let first = Frame::message(spaces, OpCode::Data(Data::Text), false);
                    ws.send(Message::Frame(first)).unwrap();
                    let last = Frame::message("1", OpCode::Data(Data::Continue), true);
                    ws.send(Message::Frame(last)).unwrap();
                } else {
                    // The client can drop the connection as soon as it reads the header.
                    let _ = ws.send(Message::text(format!("{spaces}1")));
                }
            });
            let url = url::Url::parse(&format!("ws://{addr}/cluster/pool")).unwrap();
            let mut client = connect(&url, Duration::from_secs(2)).unwrap();
            assert!(matches!(read_pool::<u64>(&mut client), Err(Fault::Offline)));
            drop(client);
            server.join().unwrap();
        }
    }
}
