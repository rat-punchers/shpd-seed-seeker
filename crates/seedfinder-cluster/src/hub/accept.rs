//! HTTP `/cluster/info` and WebSocket upgrade handling for the embedded hub.

use super::is_private_ipv4;
use super::validate::{MAX_FRAME_BYTES, matches_host, matches_origin};
use crate::discovery::HubInfo;
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{IpAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    WebSocket, accept_hdr_with_config,
    handshake::server::{ErrorResponse, Request, Response},
    http::{Method, StatusCode},
    protocol::WebSocketConfig,
};

pub(super) const MAX_PENDING: usize = 16;
const ACCEPT_IO_TIMEOUT: Duration = Duration::from_secs(2);
const STOP_POLL: Duration = Duration::from_millis(50);
const MAX_WRITE_BUFFER: usize = 2 * 1024 * 1024;
const MAX_INFO_REQ: usize = 4096;

#[derive(Debug)]
pub(super) struct DeadlineStream {
    inner: TcpStream,
    deadline: Option<Instant>,
    stop: Arc<AtomicBool>,
}

impl DeadlineStream {
    fn new(inner: TcpStream, deadline: Instant, stop: Arc<AtomicBool>) -> Self {
        Self {
            inner,
            deadline: Some(deadline),
            stop,
        }
    }

    fn remaining(&self, deadline: Instant) -> io::Result<Duration> {
        if self.stop.load(Ordering::Acquire) {
            return Err(io::Error::new(ErrorKind::TimedOut, "hub stopped"));
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err(io::Error::new(ErrorKind::TimedOut, "upgrade timed out"));
        }
        Ok(rem.min(STOP_POLL))
    }

    fn set_nonblocking(&mut self) -> io::Result<()> {
        self.deadline = None;
        self.inner.set_read_timeout(None)?;
        self.inner.set_write_timeout(None)?;
        self.inner.set_nodelay(true)?;
        self.inner.set_nonblocking(true)
    }

    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

impl Read for DeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(deadline) = self.deadline else {
            return self.inner.read(buf);
        };
        loop {
            let timeout = self.remaining(deadline)?;
            self.inner.set_read_timeout(Some(timeout))?;
            match self.inner.read(buf) {
                Ok(n) => return Ok(n),
                Err(err)
                    if matches!(
                        err.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(err) => return Err(err),
            }
        }
    }
}

impl Write for DeadlineStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(deadline) = self.deadline else {
            return self.inner.write(buf);
        };
        loop {
            let timeout = self.remaining(deadline)?;
            self.inner.set_write_timeout(Some(timeout))?;
            match self.inner.write(buf) {
                Ok(n) => return Ok(n),
                Err(err)
                    if matches!(
                        err.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(err) => return Err(err),
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(deadline) = self.deadline {
            let _ = self.remaining(deadline)?;
        }
        self.inner.flush()
    }
}

pub(super) struct UpgradePolicy {
    pub origin: Option<String>,
    pub expected_host: Option<String>,
    pub bound_port: u16,
    pub info: Arc<HubInfo>,
}

struct InFlightGuard {
    counter: Arc<AtomicUsize>,
    armed: bool,
}

impl InFlightGuard {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if self.armed {
            self.counter.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn reject_http(status: StatusCode, body: &str) -> ErrorResponse {
    tungstenite::http::Response::builder()
        .status(status)
        .body(Some(body.to_owned()))
        .expect("static HTTP error response")
}

fn is_info_request(stream: &TcpStream) -> bool {
    let mut prefix = [0_u8; 18];
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    matches!(stream.peek(&mut prefix), Ok(n) if n >= 18 && &prefix[..18] == b"GET /cluster/info ")
}

fn serve_info(stream: &mut DeadlineStream, policy: &UpgradePolicy) {
    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0_u8; 512];
    while buf.len() < MAX_INFO_REQ {
        let Ok(n) = stream.read(&mut chunk) else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let Ok(req) = std::str::from_utf8(&buf) else {
        return;
    };
    let mut hosts = req.lines().skip(1).filter_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.eq_ignore_ascii_case("host").then_some(v.trim())
    });
    let host = match (hosts.next(), hosts.next()) {
        (Some(h), None) => Some(h),
        _ => None,
    };
    let response = if matches_host(host, policy.expected_host.as_deref(), policy.bound_port) {
        let body = policy.info.info_json();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    } else {
        "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden"
            .to_owned()
    };
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn spawn_upgrade(
    stream: TcpStream,
    policy: Arc<UpgradePolicy>,
    in_flight: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    tx: Sender<WebSocket<DeadlineStream>>,
) {
    let mut guard = InFlightGuard {
        counter: in_flight,
        armed: true,
    };
    let _ = thread::Builder::new()
        .name("seed-hub-accept".into())
        .spawn(move || {
            if stream.set_nonblocking(false).is_err() {
                return;
            }
            if is_info_request(&stream) {
                let mut bounded =
                    DeadlineStream::new(stream, Instant::now() + ACCEPT_IO_TIMEOUT, stop);
                serve_info(&mut bounded, &policy);
                return;
            }
            let bounded = DeadlineStream::new(stream, Instant::now() + ACCEPT_IO_TIMEOUT, stop);
            let config = WebSocketConfig::default()
                .max_message_size(Some(MAX_FRAME_BYTES))
                .max_frame_size(Some(MAX_FRAME_BYTES))
                .max_write_buffer_size(MAX_WRITE_BUFFER);
            let callback = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
                let mut hosts = req.headers().get_all("host").iter();
                let host = match (hosts.next(), hosts.next()) {
                    (Some(h), None) => h.to_str().ok(),
                    _ => return Err(reject_http(StatusCode::FORBIDDEN, "Forbidden")),
                };
                if req.method() != Method::GET
                    || !matches_host(host, policy.expected_host.as_deref(), policy.bound_port)
                {
                    return Err(reject_http(StatusCode::FORBIDDEN, "Forbidden"));
                }
                if req.uri().path() != "/cluster/socket" {
                    return Err(reject_http(StatusCode::NOT_FOUND, "Not found"));
                }
                let host_header = host.unwrap_or_default();
                let mut origins = req.headers().get_all("origin").iter();
                let origin = match (origins.next(), origins.next()) {
                    (None, _) => None,
                    (Some(o), None) => Some(o.to_str().unwrap_or("")),
                    _ => return Err(reject_http(StatusCode::FORBIDDEN, "Forbidden")),
                };
                if !matches_origin(origin, host_header, policy.origin.as_deref()) {
                    return Err(reject_http(StatusCode::FORBIDDEN, "Forbidden"));
                }
                Ok(resp)
            };
            if let Ok(mut ws) = accept_hdr_with_config(bounded, callback, Some(config))
                && !ws.get_ref().is_stopped()
                && ws.get_mut().set_nonblocking().is_ok()
                && tx.send(ws).is_ok()
            {
                guard.disarm();
            }
        });
}

fn is_allowed_peer(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_ipv4(v4),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(is_private_ipv4),
    }
}

pub(super) fn accept_new(
    listener: &TcpListener,
    unauth_count: usize,
    in_flight: &Arc<AtomicUsize>,
    policy: &Arc<UpgradePolicy>,
    stop: &Arc<AtomicBool>,
    tx: &Sender<WebSocket<DeadlineStream>>,
) -> bool {
    let mut accepted = false;
    while let Ok((stream, peer)) = listener.accept() {
        accepted = true;
        if !is_allowed_peer(peer.ip())
            || unauth_count + in_flight.load(Ordering::Acquire) >= MAX_PENDING
        {
            drop(stream);
            continue;
        }
        in_flight.fetch_add(1, Ordering::AcqRel);
        spawn_upgrade(
            stream,
            Arc::clone(policy),
            Arc::clone(in_flight),
            Arc::clone(stop),
            tx.clone(),
        );
    }
    accepted
}
