//! One private controller per process. Only socket and scan threads do I/O or
//! run the engine. UI requests only validate settings and queue short commands.

mod local_gpu;
mod local_gpu_runner;
mod network;
mod scheduler;
mod search;
mod view;

use crate::{
    hub::{self, EmbeddedHub},
    wire::endpoint,
};
use search::Run;
pub use search::{ClusterSearch, start_search, start_search_with_screener};
use serde::Deserialize;
use serde_json::{Value, json};
use shpd_seedfinder_core::search::StreamingSearchState;
use std::{
    sync::{Arc, Mutex, MutexGuard, mpsc},
    thread::{self, Thread},
};
use view::View;

const LOCAL: &str = "local";

struct App {
    view: View,
    run: Option<Arc<Run>>,
    outbox: Vec<Value>,
    stopped: bool,
    error_observed: bool,
    hub: Option<EmbeddedHub>,
}

impl App {
    fn stop(&mut self, state: StreamingSearchState) {
        self.stopped = true;
        if let Some(run) = self.run.take() {
            run.finish(state);
            run.end_screener();
        }
        self.view.hosting = false;
        self.view.offline();
        self.view.finish();
        self.outbox.clear();
    }

    fn action(&mut self, request: Request) -> Vec<u8> {
        if matches!(request, Request::Controller) && self.view.state == "error" {
            self.error_observed = true;
        }
        let view = &mut self.view;
        if view.invite.as_ref().is_some_and(view::Invite::expired) {
            view.invite = None;
        }
        if self.stopped
            || matches!(
                request,
                Request::Controller | Request::Control { .. } | Request::Host { .. }
            )
        {
            return view.bytes();
        }
        if let Request::Local { enabled } = request {
            view.local = enabled;
            if let Some(run) = &self.run {
                run.set_local_enabled(enabled);
            }
            return view.bytes();
        }
        if view.state != "online" || self.outbox.len() >= 32 {
            return view.bytes();
        }
        self.outbox.push(match request {
            Request::Invite if view.peers.len() < 16 => {
                view.invite = None;
                json!({"type":"invite"})
            }
            Request::Revoke => {
                view.invite = None;
                json!({"type":"revoke"})
            }
            Request::Configure {
                id,
                name,
                workers,
                enabled,
            } => {
                let Some(edit) = view.configure_command(&id, name, workers, enabled) else {
                    return view.bytes();
                };
                edit
            }
            Request::Forget { id } if view.peers.iter().any(|p| p.id == id) => {
                json!({"type":"forget","id":id})
            }
            _ => return view.bytes(),
        });
        view.bytes()
    }
}

struct Shared(Mutex<App>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, App> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub(super) enum Status {
    Active,
    Observed,
    Dropped,
}

#[derive(Clone)]
pub(crate) struct Controller {
    shared: Arc<Shared>,
    thread: Thread,
}

impl Controller {
    pub fn active(&self) -> bool {
        !self.shared.lock().stopped
    }

    pub(super) fn status(&self) -> Status {
        let app = self.shared.lock();
        if !app.stopped {
            Status::Active
        } else if app.error_observed {
            Status::Observed
        } else {
            Status::Dropped
        }
    }

    pub fn stop(&self) {
        let hub = {
            let mut app = self.shared.lock();
            app.stop(StreamingSearchState::Cancelled);
            app.hub.take()
        };
        self.thread.unpark();
        drop(hub);
    }

    fn open_host(
        host: Option<&str>,
        port: Option<u16>,
    ) -> Result<(Self, mpsc::Receiver<()>), &'static str> {
        let hub = EmbeddedHub::start(host, port.unwrap_or(hub::DEFAULT_PORT))?;
        let link = hub.host_link().to_owned();
        Self::open(&link, Some(hub))
    }

    fn open(
        link: &str,
        hub: Option<EmbeddedHub>,
    ) -> Result<(Self, mpsc::Receiver<()>), &'static str> {
        let (url, token) = endpoint(link, "/", "host=")
            .map_err(|()| "Paste the private controller link printed by the cluster host.")?;
        let hosting = hub.is_some();
        let origin = hub.as_ref().map_or_else(
            || url.origin().ascii_serialization().replacen("ws", "http", 1),
            |h| h.origin().to_owned(),
        );
        let shared = Arc::new(Shared(Mutex::new(App {
            view: View {
                state: "connecting",
                hosting,
                origin: Some(origin),
                ..View::idle()
            },
            run: None,
            outbox: Vec::new(),
            stopped: false,
            error_observed: false,
            hub,
        })));
        let worker = Arc::clone(&shared);
        let (done, finished) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("seed-controller".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| network::run(&worker, &url, &token));
                let hub = {
                    let mut app = worker.lock();
                    if !app.stopped {
                        app.stop(if result.is_err() {
                            StreamingSearchState::Failed
                        } else {
                            StreamingSearchState::Cancelled
                        });
                        app.view.state = "error";
                        app.view.error =
                            Some(result.unwrap_or("The controller stopped unexpectedly."));
                    }
                    app.hub.take()
                };
                drop(hub);
                let _ = done.send(());
            })
            .map_err(|_| "Could not start the controller.")?;
        Ok((
            Self {
                shared,
                thread: handle.thread().clone(),
            },
            finished,
        ))
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Request {
    Control {
        link: String,
    },
    Host {
        host: Option<String>,
        port: Option<u16>,
    },
    Controller,
    Local {
        enabled: bool,
    },
    Invite,
    Revoke,
    Configure {
        id: String,
        name: Option<String>,
        workers: Option<usize>,
        enabled: Option<bool>,
    },
    Forget {
        id: String,
    },
    Disconnect,
}

fn error(message: &'static str) -> Vec<u8> {
    View {
        state: "error",
        error: Some(message),
        ..View::idle()
    }
    .bytes()
}

pub(crate) fn command(bytes: &[u8]) -> Vec<u8> {
    let Ok(request) = serde_json::from_slice::<Request>(bytes) else {
        return error("Invalid cluster request.");
    };
    let mut current = crate::current();
    if matches!(request, Request::Disconnect) {
        if let Some(controller) = current.controller.take() {
            controller.stop();
        }
        return View::idle().bytes();
    }
    if matches!(request, Request::Control { .. } | Request::Host { .. }) {
        if current
            .active
            .as_ref()
            .is_some_and(|h| h.control.view().state != "error")
        {
            return error("Stop helping before controlling searches.");
        }
        if !current.controller.as_ref().is_some_and(Controller::active) {
            let opened = match &request {
                Request::Control { link } => Controller::open(link, None),
                Request::Host { host, port } => Controller::open_host(host.as_deref(), *port),
                _ => unreachable!(),
            };
            let (controller, finished) = match opened {
                Ok(pair) => pair,
                Err(message) => return error(message),
            };
            current.stop();
            current.controller = Some(controller);
            current.finished = Some(finished);
        }
    }
    let Some(controller) = current.controller.as_ref() else {
        return View::idle().bytes();
    };
    let result = controller.shared.lock().action(request);
    controller.thread.unpark();
    result
}
