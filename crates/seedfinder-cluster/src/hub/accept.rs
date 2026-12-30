//! HTTP upgrade validation and bounded pending-handshake handling for the hub.

use super::validate::{MAX_FRAME_BYTES, matches_host};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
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
    pub origin: String,
    pub expected_host: String,
    pub default_port: bool,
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
                    || !matches_host(host, &policy.expected_host, policy.default_port)
                {
                    return Err(reject_http(StatusCode::FORBIDDEN, "Forbidden"));
                }
                if req.uri().path() != "/cluster/socket" {
                    return Err(reject_http(StatusCode::NOT_FOUND, "Not found"));
                }
                let mut origins = req.headers().get_all("origin").iter();
                match (origins.next(), origins.next()) {
                    (None, _) => {}
                    (Some(origin), None)
                        if origin.to_str().ok() == Some(policy.origin.as_str()) => {}
                    _ => return Err(reject_http(StatusCode::FORBIDDEN, "Forbidden")),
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

pub(super) fn accept_new(
    listener: &TcpListener,
    unauth_count: usize,
    in_flight: &Arc<AtomicUsize>,
    policy: &Arc<UpgradePolicy>,
    stop: &Arc<AtomicBool>,
    tx: &Sender<WebSocket<DeadlineStream>>,
) -> bool {
    let mut accepted = false;
    while let Ok((stream, _)) = listener.accept() {
        accepted = true;
        if unauth_count + in_flight.load(Ordering::Acquire) >= MAX_PENDING {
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
