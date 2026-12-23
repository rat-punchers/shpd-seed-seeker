// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine's blocking GPU calls, run off the GTK thread and answered on
//! it.
//!
//! Switching the mode waits up to 250 ms for the GPU to go quiet, and asking
//! about the device can take seconds the first time. Each has a line of its
//! own: switching off is what cuts a slow answer short, so it must not queue
//! behind one.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use gtk::{gio, glib};
use shpd_seedfinder_session::gpu::{self, GpuInfo, GpuMode};

/// The engine calls that can block.
pub trait Engine: Send + Sync {
    fn set_mode(&self, mode: GpuMode);
    fn retry(&self);
    fn info(&self) -> GpuInfo;
}

struct Session;

impl Engine for Session {
    fn set_mode(&self, mode: GpuMode) {
        // Work still draining after the wait finishes on its own, and the
        // search ignores it.
        let _quiet = gpu::set_mode(mode);
    }

    fn retry(&self) {
        gpu::retry();
    }

    fn info(&self) -> GpuInfo {
        gpu::info()
    }
}

#[derive(Clone, Copy)]
enum Command {
    SetMode(GpuMode),
    Retry,
}

impl Command {
    fn run(self, engine: &dyn Engine) {
        match self {
            Self::SetMode(mode) => engine.set_mode(mode),
            Self::Retry => engine.retry(),
        }
    }
}

/// The engine mode behind the switch.
pub const fn mode(enabled: bool) -> GpuMode {
    if enabled { GpuMode::Auto } else { GpuMode::Off }
}

pub struct GpuLink {
    engine: Arc<dyn Engine>,
    commands: RefCell<VecDeque<Command>>,
    commanding: Cell<bool>,
    loading: Cell<bool>,
    /// The answer being waited for is already out of date.
    reload: Cell<bool>,
    on_info: Box<dyn Fn(GpuInfo)>,
}

impl GpuLink {
    /// `on_info` runs on the GTK thread with every answer about the device.
    pub fn new(on_info: impl Fn(GpuInfo) + 'static) -> Rc<Self> {
        Self::with_engine(Arc::new(Session), on_info)
    }

    fn with_engine(engine: Arc<dyn Engine>, on_info: impl Fn(GpuInfo) + 'static) -> Rc<Self> {
        Rc::new(Self {
            engine,
            commands: RefCell::default(),
            commanding: Cell::new(false),
            loading: Cell::new(false),
            reload: Cell::new(false),
            on_info: Box::new(on_info),
        })
    }

    /// Switches the GPU on or off, also under a running search, then asks
    /// about the device again.
    pub fn set_enabled(self: &Rc<Self>, enabled: bool) {
        self.command(Command::SetMode(mode(enabled)));
    }

    /// Lets the GPU be tried again after a failure, then asks about it.
    pub fn retry(self: &Rc<Self>) {
        self.command(Command::Retry);
    }

    /// Runs commands one at a time and in order.
    fn command(self: &Rc<Self>, command: Command) {
        self.commands.borrow_mut().push_back(command);
        if self.commanding.replace(true) {
            return;
        }
        let link = Rc::clone(self);
        glib::spawn_future_local(async move {
            loop {
                let next = link.commands.borrow_mut().pop_front();
                let Some(command) = next else { break };
                let engine = Arc::clone(&link.engine);
                let _ = gio::spawn_blocking(move || command.run(&*engine)).await;
            }
            link.commanding.set(false);
            link.load_info();
        });
    }

    /// Asks the engine about the device. With the GPU on, the first answer
    /// waits for it to be probed.
    pub fn load_info(self: &Rc<Self>) {
        if self.loading.replace(true) {
            self.reload.set(true);
            return;
        }
        let link = Rc::clone(self);
        glib::spawn_future_local(async move {
            let answer = loop {
                link.reload.set(false);
                let engine = Arc::clone(&link.engine);
                let answer = gio::spawn_blocking(move || engine.info()).await;
                if !link.reload.get() {
                    break answer;
                }
            };
            link.loading.set(false);
            // A command under way asks again once it is done.
            if let Ok(info) = answer
                && !link.commanding.get()
            {
                (link.on_info)(info);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Condvar, Mutex};
    use std::thread::ThreadId;
    use std::time::{Duration, Instant};

    use shpd_seedfinder_session::gpu::{GpuReason, GpuState};

    use super::*;

    /// Answers with the mode it is in, and like the real engine keeps an
    /// answer waiting until the device was probed or the mode turned off.
    #[derive(Default)]
    struct Fake {
        inner: Mutex<FakeState>,
        changed: Condvar,
    }

    #[derive(Default)]
    struct FakeState {
        calls: Vec<&'static str>,
        threads: Vec<ThreadId>,
        on: bool,
        probed: bool,
        failed: bool,
    }

    impl Fake {
        fn note(&self, call: &'static str, change: impl FnOnce(&mut FakeState)) {
            let mut inner = self.inner.lock().unwrap();
            inner.calls.push(call);
            inner.threads.push(std::thread::current().id());
            change(&mut inner);
            self.changed.notify_all();
        }
    }

    impl Engine for Fake {
        fn set_mode(&self, mode: GpuMode) {
            let on = mode == GpuMode::Auto;
            self.note(if on { "on" } else { "off" }, |inner| inner.on = on);
        }

        fn retry(&self) {
            self.note("retry", |inner| inner.failed = false);
        }

        fn info(&self) -> GpuInfo {
            self.note("info", |_| {});
            let inner = self.inner.lock().unwrap();
            let (inner, timeout) = self
                .changed
                .wait_timeout_while(inner, Duration::from_secs(10), |inner| {
                    inner.on && !inner.probed
                })
                .unwrap();
            assert!(!timeout.timed_out(), "nothing cut the probe short");
            GpuInfo {
                state: match (inner.on, inner.failed) {
                    (false, _) => GpuState::Off,
                    (true, false) => GpuState::Idle,
                    (true, true) => GpuState::Failed,
                },
                reason: GpuReason::None,
                device_name: None,
                backend: None,
            }
        }
    }

    /// Drives a link on a main context of its own until `done`, and returns
    /// the states it reported.
    fn run(
        fake: &Arc<Fake>,
        act: impl FnOnce(&Rc<GpuLink>),
        done: impl Fn(&[GpuState]) -> bool,
    ) -> Vec<GpuState> {
        let states: Rc<RefCell<Vec<GpuState>>> = Rc::default();
        let link = GpuLink::with_engine(Arc::<Fake>::clone(fake), {
            let states = Rc::clone(&states);
            move |info| states.borrow_mut().push(info.state)
        });
        glib::MainContext::new().block_on(async {
            act(&link);
            let deadline = Instant::now() + Duration::from_secs(10);
            while !done(&states.borrow()) {
                assert!(Instant::now() < deadline, "the link never answered");
                glib::timeout_future(Duration::from_millis(2)).await;
            }
        });
        let here = std::thread::current().id();
        assert!(!fake.inner.lock().unwrap().threads.contains(&here));
        states.take()
    }

    #[test]
    fn commands_run_in_order_and_are_answered_once() {
        let fake = Arc::new(Fake::default());
        fake.inner.lock().unwrap().probed = true;
        let states = run(
            &fake,
            |link| {
                link.set_enabled(true);
                link.set_enabled(false);
                link.set_enabled(true);
            },
            |states| !states.is_empty(),
        );
        assert_eq!(states, [GpuState::Idle]);
        assert_eq!(
            fake.inner.lock().unwrap().calls,
            ["on", "off", "on", "info"]
        );
    }

    #[test]
    fn switching_off_cuts_a_slow_answer_short() {
        let fake = Arc::new(Fake::default());
        fake.inner.lock().unwrap().on = true;
        let states = run(
            &fake,
            |link| {
                link.load_info();
                link.set_enabled(false);
            },
            |states| states.contains(&GpuState::Off),
        );
        assert_eq!(states, [GpuState::Off]);
    }

    #[test]
    fn trying_again_replaces_the_failure() {
        let fake = Arc::new(Fake::default());
        {
            let mut inner = fake.inner.lock().unwrap();
            (inner.on, inner.probed, inner.failed) = (true, true, true);
        }
        let states = run(&fake, GpuLink::retry, |states| !states.is_empty());
        assert_eq!(states, [GpuState::Idle]);
        assert_eq!(fake.inner.lock().unwrap().calls, ["retry", "info"]);
    }
}
