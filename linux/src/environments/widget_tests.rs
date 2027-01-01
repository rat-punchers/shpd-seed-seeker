// SPDX-License-Identifier: GPL-3.0-or-later

mod search;

use super::*;
use serde_json::{Value, json};

pub(super) fn find<T: IsA<gtk::Widget>>(
    widget: &gtk::Widget,
    wanted: &dyn Fn(&T) -> bool,
) -> Option<T> {
    if let Some(found) = widget.downcast_ref::<T>().filter(|child| wanted(child)) {
        return Some(found.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(found) = find(&widget, wanted) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn button(root: &gtk::Widget, label: &str) -> gtk::Button {
    find::<gtk::Button>(root, &|b| b.label().as_deref() == Some(label)).unwrap()
}

fn fixture() -> Value {
    json!({
        "state":"idle", "origin":"http://127.0.0.1:46003", "error":null, "local":true,
        "searching":false, "waiting":false, "tested":1500, "matches":3, "rate":420.5,
        "localTested":500, "localMatches":1, "localRate":120.5,
        "peers":[{"id":"opaque", "kind":"native","name":"R&D <Desk>",
            "workers":1,"capacity":2,"enabled":true,"online":true,"active":1,
            "tested":1000,"matches":2,"rate":300.0,"error":null}]
    })
}

fn fake_monitor(
    results: &Rc<ResultsPane>,
    view: &Rc<RefCell<Value>>,
    commands: &Rc<RefCell<Vec<Value>>>,
) -> Rc<Monitor> {
    Monitor::new(results, {
        let view = Rc::clone(view);
        let commands = Rc::clone(commands);
        move |request| {
            let mut data = view.borrow_mut();
            match request {
                Request::Control { .. } => data["state"] = json!("connecting"),
                Request::Host { host, port, .. } => {
                    data["state"] = json!("connecting");
                    data["hosting"] = json!(true);
                    let display = if host == "0.0.0.0" { "127.0.0.1" } else { host };
                    data["origin"] = json!(format!("http://{display}:{port}"));
                }
                Request::Local { enabled } => data["local"] = json!(enabled),
                Request::Disconnect => {
                    data["state"] = json!("idle");
                    data["hosting"] = json!(false);
                    data["error"] = Value::Null;
                }
                _ => {}
            }
            commands.borrow_mut().push(serde_json::to_value(request)?);
            serde_json::from_value(data.clone())
        }
    })
}

// A single test keeps all GTK work on the thread that initializes it.
// No network requests. Replies can lag the commands, just as on a host.
#[test]
#[ignore = "requires a GTK display"]
fn control_and_help() {
    adw::init().unwrap();
    gtk::gio::resources_register_include!("dev.seedseeker.SeedSeeker.gresource").unwrap();
    let results = ResultsPane::new(&adw::ToastOverlay::new());
    exercise_community(&results);
    help::tests::exercise_joining();
    let view = Rc::new(RefCell::new(fixture()));
    let commands = Rc::new(RefCell::new(Vec::new()));
    let monitor = fake_monitor(&results, &view, &commands);
    let window = adw::ApplicationWindow::builder()
        .content(&monitor.banner)
        .default_width(360)
        .default_height(600)
        .build();
    enable_banner_action(&monitor, &window);
    monitor.present(&window);
    let dialog = window.visible_dialog().unwrap();
    let root = dialog.upcast_ref();
    let role = find::<adw::ToggleGroup>(root, &|_| true).unwrap();
    let link =
        find::<adw::PasswordEntryRow>(root, &|w| w.title() == "Private controller link").unwrap();
    let connect = button(root, "Connect");
    assert_eq!(role.active(), 0);
    assert!(!link.enables_undo());
    link.set_text("https://user@example.test/#host=private");
    assert!(!connect.is_sensitive());
    role.set_active(1);
    assert!(link.text().is_empty());
    let address = find::<adw::EntryRow>(root, &|w| w.title() == "Host address").unwrap();
    address.set_text("192.168.1.20:46003");
    assert!(button(root, "Join cluster").is_sensitive());
    role.set_active(0);
    link.set_text(" http://127.0.0.1:46003/#host=private ");
    assert!(
        find::<gtk::Label>(root, &|l| l.label() == "Connect to http://127.0.0.1:46003").is_some()
    );
    assert!(connect.is_sensitive());
    connect.emit_clicked();
    assert!(link.text().is_empty());
    assert!(!role.is_sensitive());
    assert!(monitor.banner.is_revealed());
    assert!(!button(root, "Copy Address").is_sensitive());
    dialog.force_close();
    assert!(monitor.panel.borrow().upgrade().is_none());
    assert!(monitor.banner.is_revealed());
    assert_eq!(commands.borrow().last().unwrap()["type"], "control");

    // The controller stays active after dismissal, including while searching.
    view.borrow_mut()["state"] = json!("online");
    view.borrow_mut()["searching"] = json!(true);
    monitor.send(Request::Controller);
    assert!(monitor.banner.title().contains("in progress"));
    button(monitor.banner.upcast_ref(), "Environments").emit_clicked();
    let dialog = window.visible_dialog().unwrap();
    let root = dialog.upcast_ref();
    assert!(
        !find::<adw::ToggleGroup>(root, &|_| true)
            .unwrap()
            .is_sensitive()
    );
    let local =
        find::<adw::SwitchRow>(root, &|row| row.title() == "Scan on this computer").unwrap();
    assert!(local.is_active());
    assert!(local.subtitle().unwrap().contains("500 tested · 1 match"));
    local.set_active(false);
    assert_eq!(
        *commands.borrow().last().unwrap(),
        json!({"type":"local","enabled":false})
    );
    exercise_broadcast(root);
    exercise_peer(root, &monitor, &view, &commands);

    view.borrow_mut()["waiting"] = json!(true);
    monitor.send(Request::Controller);
    assert!(monitor.banner.title().contains("waiting for workers"));
    button(root, "Disconnect").emit_clicked();
    confirm_action(&window, "Disconnect");
    assert!(!monitor.banner.is_revealed());
    assert!(monitor.poll.borrow().is_none());
    assert!(
        find::<adw::ToggleGroup>(root, &|_| true)
            .unwrap()
            .is_sensitive()
    );
    let link =
        find::<adw::PasswordEntryRow>(root, &|w| w.title() == "Private controller link").unwrap();
    link.set_text("unsubmitted");
    dialog.force_close();
    assert!(link.text().is_empty());
    search::exercise(&results, &monitor, &view, &commands, &window);
    window.destroy();
}

fn enable_banner_action(monitor: &Rc<Monitor>, window: &adw::ApplicationWindow) {
    let group = gio::SimpleActionGroup::new();
    let action = gio::SimpleAction::new("environments", None);
    action.connect_activate(glib::clone!(
        #[weak]
        monitor,
        #[weak]
        window,
        move |_, _| monitor.present(&window)
    ));
    group.add_action(&action);
    window.insert_action_group("app", Some(&group));
}

fn confirm_action(window: &adw::ApplicationWindow, action: &str) {
    let alert = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(alert.close_response(), "cancel");
    button(alert.upcast_ref(), action).emit_clicked();
}

fn exercise_broadcast(root: &gtk::Widget) {
    let copy = button(root, "Copy Address");
    assert!(copy.is_sensitive());
    copy.emit_clicked();
    let clipboard = glib::MainContext::default()
        .block_on(root.clipboard().read_text_future())
        .unwrap();
    assert_eq!(clipboard.as_deref(), Some("http://127.0.0.1:46003"));
}

fn exercise_peer(
    root: &gtk::Widget,
    monitor: &Rc<Monitor>,
    view: &RefCell<Value>,
    commands: &RefCell<Vec<Value>>,
) {
    let peer = find::<adw::ExpanderRow>(root, &|r| r.title() == "R&D <Desk>").unwrap();
    assert!(
        peer.subtitle()
            .contains("300 seeds/s · 1\u{202f}000 tested · 2 matches")
    );
    peer.set_expanded(true);
    let name = find::<adw::EntryRow>(peer.upcast_ref(), &|_| true).unwrap();
    let enabled = find::<adw::SwitchRow>(peer.upcast_ref(), &|_| true).unwrap();
    let workers = find::<adw::SpinRow>(peer.upcast_ref(), &|_| true).unwrap();
    let apply = button(root, "Apply Changes");
    assert!(!apply.is_sensitive());
    workers.set_text("2");
    assert!(apply.is_sensitive());
    view.borrow_mut()["peers"][0]["name"] = json!("Desk poll");
    monitor.send(Request::Controller);
    assert_eq!(workers.text(), "2");
    assert!(apply.is_sensitive());
    view.borrow_mut()["peers"][0]["name"] = json!("R&D <Desk>");
    monitor.send(Request::Controller);
    workers.update();
    workers.set_value(1.0);
    assert!(!apply.is_sensitive());
    name.set_text(&"🌱".repeat(21));
    assert!(!apply.is_sensitive());
    name.set_text(" Office ");
    enabled.set_active(false);
    workers.set_value(32.0);
    view.borrow_mut()["peers"][0]["online"] = json!(false);
    monitor.send(Request::Controller);
    assert!(peer.is_expanded());
    assert!(peer.subtitle().contains("Offline"));
    assert_eq!(name.text(), " Office ");
    assert!(apply.is_sensitive());
    apply.emit_clicked();
    assert_eq!(
        *commands.borrow().last().unwrap(),
        json!({
            "type":"configure","id":"opaque","name":"Office","enabled":false,"workers":2
        })
    );
    view.borrow_mut()["peers"][0]["name"] = json!("Office");
    view.borrow_mut()["peers"][0]["enabled"] = json!(false);
    view.borrow_mut()["peers"][0]["workers"] = json!(2);
    monitor.send(Request::Controller);
    assert_eq!(peer.title(), "Office");
    assert!(!apply.is_sensitive());

    button(root, "Forget…").emit_clicked();
    confirm_action(
        &root
            .root()
            .and_downcast::<adw::ApplicationWindow>()
            .unwrap(),
        "Forget",
    );
    assert_eq!(
        *commands.borrow().last().unwrap(),
        json!({"type":"forget","id":"opaque"})
    );
    view.borrow_mut()["peers"] = json!([]);
    monitor.send(Request::Controller);
    assert!(find::<adw::ExpanderRow>(root, &|row| row == &peer).is_none());
}

// The view owns its callbacks even after construction. Leave it unmapped
// here so opening and closing the private form does not query the lobby.
fn exercise_community(results: &Rc<ResultsPane>) {
    let view = super::community(results);
    let invite = find::<adw::ExpanderRow>(&view, &|row| row.title() == "Join by Link").unwrap();
    let entry =
        find::<adw::PasswordEntryRow>(&view, &|e| e.title() == "Share link or local address")
            .unwrap();
    let join = button(&view, "Join");
    assert!(find::<adw::ActionRow>(&view, &|row| row.title() == "No public searches").is_some());
    assert!(!invite.is_expanded());
    assert!(!join.is_sensitive());
    invite.set_expanded(true);
    assert!(invite.is_expanded());
    entry.set_text("https://example.test/#host=private");
    assert!(!join.is_sensitive());
    entry.set_text("https://example.test/join#join=private");
    assert!(join.is_sensitive());
    assert!(find::<gtk::Label>(&view, &|l| l.label() == "Host · https://example.test").is_some());
    invite.set_expanded(false);
    assert!(!invite.is_expanded());
    assert!(entry.text().is_empty());
    assert!(!join.is_sensitive());
}
