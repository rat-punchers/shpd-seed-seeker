// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use super::super::helper::{DiscoveredHost, Request, Snapshot, State};
use super::super::widget_tests::find;
use super::Panel;

fn idle_snapshot(error: Option<&str>) -> Snapshot {
    Snapshot {
        state: if error.is_some() {
            State::Error
        } else {
            State::Idle
        },
        name: String::new(),
        workers: 0,
        capacity: 0,
        active: 0,
        tested: 0,
        matches: 0,
        rate: 0.0,
        error: error.map(str::to_owned),
    }
}

fn wait_for(done: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !done() && Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(done(), "timed out waiting for background discovery");
}

fn sample_hosts() -> Vec<DiscoveredHost> {
    vec![
        DiscoveredHost {
            name: "Desk".to_owned(),
            origin: "http://192.168.1.20:46003".to_owned(),
            source: "lan".to_owned(),
            peers: 1,
            compatible: true,
        },
        DiscoveredHost {
            name: "Tailnet Box".to_owned(),
            origin: "http://100.64.0.5:46003".to_owned(),
            source: "tailnet".to_owned(),
            peers: 0,
            compatible: true,
        },
        DiscoveredHost {
            name: "Old Node".to_owned(),
            origin: "http://192.168.1.99:46003".to_owned(),
            source: "lan".to_owned(),
            peers: 2,
            compatible: false,
        },
    ]
}

pub(in super::super) fn exercise_joining() {
    let page = adw::PreferencesPage::new();
    let role = adw::ToggleGroup::new();
    let commands: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let next_error: Rc<RefCell<Option<&'static str>>> = Rc::new(RefCell::new(None));
    let hosts = sample_hosts();
    let panel = Panel::with_backend(
        &page,
        &role,
        {
            let commands = Rc::clone(&commands);
            let next_error = Rc::clone(&next_error);
            move |request| {
                commands.borrow_mut().push(serde_json::to_value(&request)?);
                Ok(match request {
                    Request::Join { name, capacity, .. } => {
                        if let Some(err) = next_error.borrow_mut().take() {
                            idle_snapshot(Some(err))
                        } else {
                            Snapshot {
                                state: State::Connecting,
                                name: name.to_owned(),
                                workers: capacity,
                                capacity,
                                active: 0,
                                tested: 0,
                                matches: 0,
                                rate: 0.0,
                                error: None,
                            }
                        }
                    }
                    Request::Status | Request::Leave | Request::Shutdown => idle_snapshot(None),
                })
            }
        },
        Arc::new(move || Ok(hosts.clone())),
    );
    let join = find::<gtk::Button>(page.upcast_ref(), &|b| {
        b.label().as_deref() == Some("Join cluster")
    })
    .unwrap();
    let stop = find::<gtk::Button>(page.upcast_ref(), &|b| {
        b.label().as_deref() == Some("Stop Helping")
    })
    .unwrap();

    exercise_discovered(&page, &panel, &role, &commands, &join, &stop);
    exercise_manual(&panel, &commands, &next_error, &join);
    exercise_live_states(&panel, &role, &stop);
}

fn exercise_discovered(
    page: &adw::PreferencesPage,
    panel: &Rc<Panel>,
    role: &adw::ToggleGroup,
    commands: &RefCell<Vec<Value>>,
    join: &gtk::Button,
    stop: &gtk::Button,
) {
    panel.select(true);
    assert!(panel.discovered.get_visible());
    assert!(panel.form.get_visible() && !panel.live.get_visible());
    assert!(!join.is_sensitive());
    assert!((panel.cpu.value() - 1.0).abs() < f64::EPSILON);
    wait_for(|| !panel.discovered.is_discovering());

    let desk = find::<adw::ActionRow>(page.upcast_ref(), &|r| r.title() == "Desk").unwrap();
    assert_eq!(
        desk.subtitle().as_deref(),
        Some("http://192.168.1.20:46003 · LAN · 1 helper")
    );
    let tailnet =
        find::<adw::ActionRow>(page.upcast_ref(), &|r| r.title() == "Tailnet Box").unwrap();
    assert_eq!(
        tailnet.subtitle().as_deref(),
        Some("http://100.64.0.5:46003 · Tailnet · 0 helpers")
    );
    let old = find::<adw::ActionRow>(page.upcast_ref(), &|r| r.title() == "Old Node").unwrap();
    let incompatible = find::<gtk::Label>(old.upcast_ref(), &|l| l.label() == "Incompatible")
        .expect("incompatible label");
    assert!(!incompatible.is_sensitive());
    assert!(
        find::<gtk::Button>(old.upcast_ref(), &|b| b.label().as_deref() == Some("Join")).is_none()
    );

    find::<gtk::Button>(desk.upcast_ref(), &|b| b.label().as_deref() == Some("Join"))
        .unwrap()
        .emit_clicked();
    assert_eq!(
        *commands.borrow().last().unwrap(),
        json!({
            "type": "join",
            "address": "http://192.168.1.20:46003",
            "name": "Linux PC",
            "capacity": 1
        })
    );
    assert!(!role.is_sensitive());
    assert!(
        !panel.discovered.get_visible() && !panel.form.get_visible() && panel.live.get_visible()
    );

    stop.emit_clicked();
    assert!(role.is_sensitive());
    assert!(
        panel.discovered.get_visible() && panel.form.get_visible() && !panel.live.get_visible()
    );
}

fn exercise_manual(
    panel: &Panel,
    commands: &RefCell<Vec<Value>>,
    next_error: &RefCell<Option<&'static str>>,
    join: &gtk::Button,
) {
    panel.address.set_text("192.168.1.20:46003");
    assert!(join.is_sensitive());
    panel.name.set_text("   ");
    let before = commands.borrow().len();
    join.emit_clicked();
    assert_eq!(commands.borrow().len(), before);
    assert!(panel.message.get_visible());

    panel.name.set_text("Linux PC");
    *next_error.borrow_mut() = Some("Could not reach cluster host.");
    join.emit_clicked();
    assert_eq!(
        *commands.borrow().last().unwrap(),
        json!({
            "type": "join",
            "address": "192.168.1.20:46003",
            "name": "Linux PC",
            "capacity": 1
        })
    );
    assert!(panel.message.get_visible());
    assert_eq!(panel.message.label(), "Could not reach cluster host.");
}

fn exercise_live_states(panel: &Panel, role: &adw::ToggleGroup, stop: &gtk::Button) {
    let mut view = Snapshot {
        state: State::Searching,
        name: "R&D <Desk>".to_owned(),
        workers: 2,
        capacity: 4,
        active: 1,
        tested: 1234,
        matches: 5,
        rate: 120.0,
        error: None,
    };
    panel.show_live(&view);
    assert!(!role.is_sensitive());
    assert!(!panel.form.get_visible() && panel.live.get_visible());
    assert_eq!(panel.live.device.title(), "R&D <Desk>");
    assert_eq!(panel.live.device.subtitle().as_deref(), Some("Searching"));
    assert_eq!(panel.live.tested.label(), "1\u{202f}234");
    assert_eq!(panel.live.matches.label(), "5");
    assert_eq!(panel.live.speed.label(), "120");

    view.state = State::Disabled;
    view.name = "New name".to_owned();
    view.workers = 1;
    view.active = 0;
    panel.show_live(&view);
    assert_eq!(panel.live.device.title(), "New name");
    assert_eq!(
        panel.live.device.subtitle().as_deref(),
        Some("Disabled by controller")
    );
    assert_eq!(
        panel.live.workers.subtitle().as_deref(),
        Some("0 active · 1 assigned · 4 maximum")
    );
    stop.emit_clicked();
    assert!(role.is_sensitive());
    assert!(panel.form.get_visible() && !panel.live.get_visible());
}
