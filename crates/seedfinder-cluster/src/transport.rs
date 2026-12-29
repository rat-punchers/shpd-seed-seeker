//! Shared WebSocket transport with bounded frames, heartbeat and close reasons.

use std::{io::ErrorKind, net::TcpStream, time::Duration};
use tungstenite::{
    Error, Message, WebSocket, client_tls_with_config, protocol::WebSocketConfig,
    stream::MaybeTlsStream,
};

pub(crate) type Socket = WebSocket<MaybeTlsStream<TcpStream>>;
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const INVALID: &str = "Invalid cluster response. Check the host and pair again.";
pub(crate) const INTERRUPTED: &str = "Could not reach the cluster. Check the link and network.";

pub(crate) enum Fault {
    Offline,
    Timeout,
    End(&'static str),
}

pub(crate) fn connect(url: &url::Url, poll: Duration) -> Result<Socket, Fault> {
    let timeout = Duration::from_secs(4);
    let addrs = url.socket_addrs(|| None).map_err(|_| Fault::Offline)?;
    let tcp = addrs
        .iter()
        .find_map(|addr| TcpStream::connect_timeout(addr, timeout).ok())
        .ok_or(Fault::Offline)?;
    tcp.set_nodelay(true).map_err(|_| Fault::Offline)?;
    tcp.set_read_timeout(Some(timeout))
        .map_err(|_| Fault::Offline)?;
    tcp.set_write_timeout(Some(timeout))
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
        Ok(Message::Close(Some(reason))) => Err(match u16::from(reason.code) {
            4001 => Fault::End(INVALID),
            4002 => Fault::End("This environment connected in another tab or app."),
            4003 => Fault::End("Pairing expired or revoked. Request a new link."),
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
