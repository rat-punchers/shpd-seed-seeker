//! One opt-in controller or helper per native application.
//!
//! All frontends use this lifecycle. Only the connection thread holds the
//! pairing credential. Replacing a connection cannot update a new snapshot.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{self, Thread};
use std::time::Duration;

mod connection;
mod controller;
mod discovery;
pub mod hub;
pub mod pool;
mod pool_cache;
mod pool_scan;
mod ranges;
mod transport;
pub use controller::{
    ClusterSearch, room_invite, share_room, start_search, start_search_with_screener,
};
pub use discovery::{DiscoveredHost, discover};
mod scan;
mod wire;
pub use wire::MAX_WORKERS;

use wire::JoinTarget;

/// Live helper counters since joining. Rate is measured in seeds per second.
#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub state: &'static str,
    pub name: String,
    pub capacity: usize,
    pub workers: usize,
    pub active: usize,
    pub tested: u64,
    pub matches: u64,
    pub rate: f64,
    pub error: Option<String>,
}

impl Snapshot {
    fn idle() -> Self {
        Self {
            state: "idle",
            name: String::new(),
            capacity: 0,
            workers: 0,
            active: 0,
            tested: 0,
            matches: 0,
            rate: 0.0,
            error: None,
        }
    }

    fn error(message: &str) -> Self {
        Self {
            state: "error",
            error: Some(message.to_owned()),
            ..Self::idle()
        }
    }
}

struct Control {
    stopped: AtomicBool,
    view: Mutex<Snapshot>,
}

impl Control {
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    fn view(&self) -> MutexGuard<'_, Snapshot> {
        self.view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

struct Helper {
    control: Arc<Control>,
    thread: Thread,
}

struct Lifecycle {
    active: Option<Helper>,
    controller: Option<controller::Controller>,
    // Keep the completion signal after a panel dismisses the helper. The
    // application may exit before the connection has sent its leave frame.
    finished: Option<mpsc::Receiver<()>>,
}

impl Lifecycle {
    fn stop(&mut self) {
        if let Some(helper) = self.active.take() {
            helper.control.stopped.store(true, Ordering::Relaxed);
            helper.thread.unpark();
        }
    }
}

static HELPER: Mutex<Lifecycle> = Mutex::new(Lifecycle {
    active: None,
    controller: None,
    finished: None,
});

fn current() -> MutexGuard<'static, Lifecycle> {
    HELPER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Join an open cluster by address or origin. If already helping, return the
/// active snapshot without starting another connection or increasing CPU limit.
#[must_use]
pub fn join(address: &str, name: &str, capacity: usize) -> Snapshot {
    let mut current = current();
    if current
        .controller
        .as_ref()
        .is_some_and(controller::Controller::active)
    {
        return Snapshot::error("Disconnect the controller before joining as a helper.");
    }
    if let Some(helper) = &current.active {
        let view = helper.control.view();
        if view.state != "error" {
            return view.clone();
        }
    }
    let target = match JoinTarget::new(address, name, capacity) {
        Ok(target) => target,
        Err(message) => return Snapshot::error(message),
    };
    let view = Snapshot {
        state: "connecting",
        name: target.name.clone(),
        capacity,
        workers: capacity,
        ..Snapshot::idle()
    };
    let control = Arc::new(Control {
        stopped: AtomicBool::new(false),
        view: Mutex::new(view.clone()),
    });
    let shared = Arc::clone(&control);
    let (done, finished) = mpsc::channel();
    let result = thread::Builder::new()
        .name("seed-cluster".into())
        .spawn(move || {
            let failure = std::panic::catch_unwind(|| connection::run(&shared, target));
            if !shared.stopped() {
                let message = failure.unwrap_or("The helper stopped unexpectedly.");
                let mut view = shared.view();
                view.state = "error";
                view.error = Some(message.to_owned());
                view.rate = 0.0;
                view.active = 0;
            }
            let _ = done.send(());
        });
    let Ok(handle) = result else {
        return Snapshot::error("Could not start the helper thread.");
    };
    current.controller = None;
    current.active = Some(Helper {
        control,
        thread: handle.thread().clone(),
    });
    current.finished = Some(finished);
    view
}

/// Read the current status without waiting for the network.
#[must_use]
pub fn status() -> Snapshot {
    current()
        .active
        .as_ref()
        .map_or_else(Snapshot::idle, |helper| helper.control.view().clone())
}

/// Cancel in-flight scans and request unpairing, without blocking a UI thread.
#[must_use]
pub fn leave() -> Snapshot {
    current().stop();
    Snapshot::idle()
}

/// Leave on process exit, allowing up to 250 ms for the connection thread
/// to finish sending the leave frame, including after an earlier [`leave`].
#[must_use]
pub fn shutdown() -> Snapshot {
    let finished = {
        let mut current = current();
        current.stop();
        if let Some(controller) = current.controller.take() {
            controller.stop();
        }
        current.finished.take()
    };
    if let Some(finished) = finished {
        let _ = finished.recv_timeout(Duration::from_millis(250));
    }
    Snapshot::idle()
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Command {
    Join {
        #[serde(alias = "link")]
        address: String,
        name: String,
        capacity: usize,
    },
    Discover,
    Status,
    Leave,
    Shutdown,
    SuggestHost,
}

fn is_helper_command(request: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(request) else {
        return false;
    };
    matches!(
        value.get("type").and_then(serde_json::Value::as_str),
        Some("join" | "discover" | "status" | "leave" | "shutdown")
    )
}

/// JSON interface shared by all GUI frontends, documented in
/// `docs/cluster-protocol.md`. No request contents are echoed in errors.
#[must_use]
pub fn command(request: &[u8]) -> Vec<u8> {
    let view = match serde_json::from_slice(request) {
        Ok(Command::Join {
            address,
            name,
            capacity,
        }) => join(&address, &name, capacity),
        Ok(Command::Discover) => {
            return serde_json::to_vec(&serde_json::json!({ "hosts": discover() }))
                .unwrap_or_default();
        }
        Ok(Command::Status) => status(),
        Ok(Command::Leave) => leave(),
        Ok(Command::Shutdown) => shutdown(),
        Ok(Command::SuggestHost) => {
            return serde_json::to_vec(&serde_json::json!({
                "host": hub::suggested_host(),
                "port": hub::DEFAULT_PORT,
            }))
            .unwrap_or_default();
        }
        Err(_) if is_helper_command(request) => Snapshot::error("Invalid cluster request."),
        Err(_) => return controller::command(request),
    };
    serde_json::to_vec(&view).unwrap_or_default()
}

#[cfg(test)]
mod tests;
