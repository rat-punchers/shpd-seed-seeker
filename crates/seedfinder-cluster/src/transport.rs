//! Shared WebSocket transport with bounded frames, heartbeat and close reasons.

use std::{
    io::ErrorKind,
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};
use tungstenite::{
    Error, Message, WebSocket, client_tls_with_config, protocol::WebSocketConfig,
    stream::MaybeTlsStream,
};

pub(crate) type Socket = WebSocket<MaybeTlsStream<TcpStream>>;
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const INVALID: &str = "Invalid cluster response. Check the host and try again.";
pub(crate) const INTERRUPTED: &str = "Could not reach the cluster. Check the address and network.";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_ADDRS: usize = 8;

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
    let limit = Some(512 * 1024);
    let config = WebSocketConfig::default()
        .max_message_size(limit)
        .max_frame_size(limit);
    // This handshake does not follow redirects. In particular, a bearer
    // credential can never be redirected to a different origin.
    let (socket, _) = client_tls_with_config(url.as_str(), tcp, Some(config), None)
        .map_err(|_| Fault::Offline)?;
    let stream = match socket.get_ref() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::Rustls(tls) => &tls.sock,
        _ => return Err(Fault::Offline),
    };
    stream
        .set_read_timeout(Some(poll))
        .map_err(|_| Fault::Offline)?;
    Ok(socket)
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
    match socket.read() {
        Ok(Message::Text(text)) if text == "ping" => {
            send(socket, "pong")?;
            Ok(None)
        }
        Ok(Message::Text(text)) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|_| Fault::End(INVALID)),
        Ok(Message::Binary(_)) => Err(Fault::End(INVALID)),
        Ok(Message::Close(Some(reason))) => Err(match u16::from(reason.code) {
            4001 => Fault::End(INVALID),
            4002 => Fault::End("This environment connected in another tab or app."),
            4003 => Fault::End("Disconnected by controller or host unavailable."),
            4004 => Fault::End("Engine or protocol mismatch. Use the same Seed Seeker release."),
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
    use super::{Fault, INVALID, MAX_ADDRS, connect, connect_tcp, read};
    use std::{
        net::{SocketAddr, TcpListener},
        thread,
        time::{Duration, Instant},
    };
    use tungstenite::{Message, accept};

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
}
