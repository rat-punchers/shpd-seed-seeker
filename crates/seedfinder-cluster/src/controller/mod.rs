//! One private controller per process. Only socket and scan threads do I/O or
//! run the engine. UI requests only validate settings and queue short commands.

mod network;
mod scheduler;
mod search;
mod view;

use crate::wire::{endpoint, valid_name};
use search::Run;
pub use search::{ClusterSearch, start_search};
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
}

impl App {
    fn stop(&mut self, state: StreamingSearchState) {
        self.stopped = true;
        if let Some(run) = self.run.take() {
            run.finish(state);
        }
        self.view.offline();
        self.view.finish();
        self.outbox.clear();
    }

    fn action(&mut self, request: Request) -> Vec<u8> {
        let view = &mut self.view;
        if view.invite.as_ref().is_some_and(view::Invite::expired) {
            view.invite = None;
        }
        if self.stopped || matches!(request, Request::Controller | Request::Control { .. }) {
            return view.bytes();
        }
        if let Request::Local { enabled } = request {
            view.local = enabled;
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
                let Some(peer) = view.peers.iter().find(|p| p.id == id) else {
                    return view.bytes();
                };
                // Forward only the fields edited. Other changes may still be
                // waiting for a roster update from the same connection.
                let mut edit = json!({"type":"configure", "id":id});
                if let Some(name) = name {
                    if !valid_name(name.trim()) {
                        return view.bytes();
                    }
                    edit["name"] = json!(name.trim());
                }
                if let Some(workers) = workers {
                    if !(1..=peer.capacity).contains(&workers) {
                        return view.bytes();
                    }
                    edit["workers"] = json!(workers);
                }
                if let Some(enabled) = enabled {
                    edit["enabled"] = json!(enabled);
                }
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

#[derive(Clone)]
pub(crate) struct Controller {
    shared: Arc<Shared>,
    thread: Thread,
}

impl Controller {
    pub fn active(&self) -> bool {
        !self.shared.lock().stopped
    }

    pub fn stop(&self) {
        self.shared.lock().stop(StreamingSearchState::Cancelled);
        self.thread.unpark();
    }

    fn open(link: &str) -> Result<(Self, mpsc::Receiver<()>), &'static str> {
        let (url, token) = endpoint(link, "/", "host=")
            .map_err(|()| "Paste the private controller link printed by the cluster host.")?;
        let origin = url.origin().ascii_serialization().replacen("ws", "http", 1);
        let shared = Arc::new(Shared(Mutex::new(App {
            view: View {
                state: "connecting",
                origin: Some(origin),
                ..View::idle()
            },
            run: None,
            outbox: Vec::new(),
            stopped: false,
        })));
        let worker = Arc::clone(&shared);
        let (done, finished) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("seed-controller".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| network::run(&worker, &url, &token));
                let mut app = worker.lock();
                if !app.stopped {
                    app.stop(if result.is_err() {
                        StreamingSearchState::Failed
                    } else {
                        StreamingSearchState::Cancelled
                    });
                    app.view.state = "error";
                    app.view.error = Some(result.unwrap_or("The controller stopped unexpectedly."));
                }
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
    if let Request::Control { link } = &request {
        if current
            .active
            .as_ref()
            .is_some_and(|h| h.control.view().state != "error")
        {
            return error("Stop helping before controlling searches.");
        }
        if !current.controller.as_ref().is_some_and(Controller::active) {
            let (controller, finished) = match Controller::open(link) {
                Ok(pair) => pair,
                Err(message) => return error(message),
            };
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
