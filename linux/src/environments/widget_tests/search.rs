// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use shpd_seedfinder_core::{auto_trinkets::SeedRecipe, json_query, seed::DungeonSeed};

#[test]
fn waiting_and_disabling_the_last_worker_clear_the_live_rate() {
    let mut view: Snapshot = serde_json::from_value(fixture()).unwrap();
    view.state = State::Online;
    view.searching = true;
    assert!((view.live_rate() - 420.5).abs() < f64::EPSILON);
    view.waiting = true;
    assert!(view.live_rate().abs() < f64::EPSILON);
    assert!(crate::format::distributed_statistics(0.5, view.live_rate()).contains("0.0 seeds/s"));
    view.waiting = false;
    view.local = false;
    assert!((view.live_rate() - 420.5).abs() < f64::EPSILON);
    view.peers[0].enabled = false;
    assert!(view.live_rate().abs() < f64::EPSILON);
    view.peers[0].enabled = true;
    view.peers[0].online = false;
    assert!(view.live_rate().abs() < f64::EPSILON);
}

// Called on the same GTK thread as the rest of the Environments tests.
// No main-loop iteration between Start and Disconnect: the recheck is
// pending even if the verifier has already sent its result.
pub(super) fn exercise(
    results: &Rc<ResultsPane>,
    monitor: &Rc<Monitor>,
    view: &RefCell<Value>,
    commands: &RefCell<Vec<Value>>,
    window: &adw::ApplicationWindow,
) {
    let query = json_query::decode(r#"{"max_depth":1,"requirements":[{"kind":"ring"}]}"#).unwrap();
    let other = json_query::decode(r#"{"max_depth":2,"requirements":[{"kind":"wand"}]}"#).unwrap();
    let recipe = SeedRecipe {
        seed: DungeonSeed::new(510).unwrap(),
        trinket: None,
    };
    results.load_imported(&[recipe.seed.to_code()], &query, &[recipe]);
    assert_eq!(results.displayed_query().as_ref(), Some(&query));
    results.start_search(other.clone());
    assert!(results.is_local_run());
    assert_eq!(results.displayed_query().as_ref(), Some(&query));
    monitor.present(window);
    let dialog = window.visible_dialog().unwrap();
    let root = dialog.upcast_ref();
    let link = find::<adw::PasswordEntryRow>(root, &|row| row.title() == "Private controller link")
        .unwrap();
    link.set_text("http://127.0.0.1:46003/#host=test");
    assert!(!link.is_sensitive());
    assert!(!button(root, "Connect").is_sensitive());
    assert!(!button(root, "Start Hosting").is_sensitive());
    let count = commands.borrow().len();
    monitor.send(Request::Control { link: "test" });
    monitor.send(Request::Host {
        host: "0.0.0.0",
        port: 46003,
        name: None,
    });
    assert_eq!(commands.borrow().len(), count);
    assert!(results.is_running());
    results.cancel();
    assert!(!results.is_local_run());
    assert_eq!(results.displayed_query().as_ref(), Some(&query));
    monitor.send(Request::Controller);
    assert!(link.is_sensitive());
    assert!(button(root, "Start Hosting").is_sensitive());

    exercise_direct_hosting(root, monitor, view, commands, window);

    view.borrow_mut()["state"] = json!("online");
    view.borrow_mut()["searching"] = json!(false);
    view.borrow_mut()["waiting"] = json!(false);
    view.borrow_mut()["origin"] = json!("https://example.test");
    monitor.send(Request::Controller);
    check_helper_address(
        root,
        "Cluster address",
        "https://example.test",
        "Helpers on your LAN or Tailnet can discover this cluster or join by address.",
    );
    results.start_search(other.clone());
    assert!(results.is_running());
    assert!(!results.is_local_run());
    assert_eq!(results.displayed_query().as_ref(), Some(&query));
    button(root, "Disconnect").emit_clicked();
    confirm_action(window, "Disconnect");
    assert!(!results.is_running());
    assert_eq!(results.seed_recipes(), [recipe]);
    assert_eq!(results.displayed_query().as_ref(), Some(&query));

    view.borrow_mut()["state"] = json!("online");
    monitor.send(Request::Controller);
    results.start_search(other);
    assert!(results.is_running());
    assert!(!results.is_local_run());
    dialog.force_close();
    view.borrow_mut()["state"] = json!("error");
    view.borrow_mut()["error"] = json!("Host disconnected");
    monitor.send(Request::Controller);
    assert!(!results.is_running());
    assert_eq!(results.seed_recipes(), [recipe]);
    assert_eq!(results.displayed_query().as_ref(), Some(&query));
    assert!(monitor.banner.is_revealed());

    // Closing the dialog after viewing an errored controller clears the error.
    monitor.present(window);
    assert!(!monitor.banner.is_revealed());
    window.visible_dialog().unwrap().force_close();
    assert_eq!(commands.borrow().last().unwrap()["type"], "disconnect");
    assert!(!monitor.banner.is_revealed());

    // The fake UI still sees a controller, but the real engine has none.
    // A stale banner must not turn a distributed request into a local run.
    results.clear();
    assert!(results.displayed_query().is_none());
    view.borrow_mut()["state"] = json!("online");
    monitor.send(Request::Controller);
    results.start_search(query);
    assert!(!results.is_running());
    assert!(results.displayed_query().is_none());
    monitor.send(Request::Disconnect);
}

fn exercise_direct_hosting(
    root: &gtk::Widget,
    monitor: &Rc<Monitor>,
    view: &RefCell<Value>,
    commands: &RefCell<Vec<Value>>,
    window: &adw::ApplicationWindow,
) {
    // Direct native hosting defaults to 0.0.0.0 (blank allowed), validates port/name,
    // and can report a loopback address when no network route is available.
    let bind_host = find::<adw::EntryRow>(root, &|row| row.title() == "Bind IPv4").unwrap();
    let port = find::<adw::EntryRow>(root, &|row| row.title() == "Port").unwrap();
    let host_name =
        find::<adw::EntryRow>(root, &|row| row.title() == "Host name (optional)").unwrap();
    let start_hosting = button(root, "Start Hosting");
    assert_eq!(bind_host.text(), "0.0.0.0");
    let setup = bind_host
        .ancestor(adw::PreferencesGroup::static_type())
        .and_downcast::<adw::PreferencesGroup>()
        .unwrap();
    let default_description = setup.description();
    bind_host.set_text(" 127.42.0.2 ");
    assert!(setup.description().unwrap().contains("Only this computer"));
    bind_host.set_text("192.168.1.20");
    assert_eq!(setup.description(), default_description);
    assert_eq!(port.text(), "46003");
    let options = find::<adw::ExpanderRow>(root, &|row| row.title() == "Network Settings").unwrap();
    assert!(!options.is_expanded());
    port.set_text("0");
    assert!(options.subtitle().contains("1 to 65535"));
    assert!(port.has_css_class("error"));
    assert!(!start_hosting.is_sensitive());
    port.set_text("46003");
    assert!(options.subtitle().contains("Port 46003"));
    assert!(!port.has_css_class("error"));
    host_name.set_text(&"🌱".repeat(21));
    assert!(!start_hosting.is_sensitive());
    host_name.set_text(" Desk Host ");
    bind_host.set_text("   ");
    assert!(start_hosting.is_sensitive());
    start_hosting.emit_clicked();
    assert_eq!(
        *commands.borrow().last().unwrap(),
        json!({"type":"host","host":"0.0.0.0","port":46003,"name":"Desk Host"})
    );
    view.borrow_mut()["state"] = json!("online");
    view.borrow_mut()["searching"] = json!(true);
    view.borrow_mut()["waiting"] = json!(false);
    monitor.send(Request::Controller);
    assert_eq!(
        monitor.banner.title(),
        "Hosting · Distributed search · 0 helpers"
    );
    for origin in ["http://127.0.0.1:46003", "http://127.42.0.2"] {
        view.borrow_mut()["origin"] = json!(origin);
        monitor.send(Request::Controller);
        check_helper_address(
            root,
            "Address for this computer only",
            origin,
            "Use a LAN or Tailnet address to connect helpers on other devices.",
        );
    }
    view.borrow_mut()["origin"] = json!("http://192.168.1.20:46003");
    monitor.send(Request::Controller);
    check_helper_address(
        root,
        "Broadcasting on LAN & Tailnet",
        "http://192.168.1.20:46003",
        "Other Seed Seeker devices on your LAN or Tailnet discover this host automatically, or can join by address.",
    );
    button(root, "Stop Hosting").emit_clicked();
    confirm_action(window, "Stop Hosting");
    assert!(!monitor.banner.is_revealed());
}

fn check_helper_address(root: &gtk::Widget, title: &str, origin: &str, guidance: &str) {
    let row = find::<adw::ActionRow>(root, &|row| row.title() == title).unwrap();
    assert!(row.get_visible());
    assert_eq!(row.subtitle().as_deref(), Some(origin));
    let helpers = row
        .ancestor(adw::PreferencesGroup::static_type())
        .and_downcast::<adw::PreferencesGroup>()
        .unwrap();
    assert_eq!(helpers.description().as_deref(), Some(guidance));
}
