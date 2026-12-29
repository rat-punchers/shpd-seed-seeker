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
    let recipe = SeedRecipe {
        seed: DungeonSeed::new(510).unwrap(),
        trinket: None,
    };
    results.load_imported(&[recipe.seed.to_code()], &query, &[recipe]);
    results.start_search(query.clone());
    monitor.present(window);
    let dialog = window.visible_dialog().unwrap();
    let root = dialog.upcast_ref();
    let link = find::<adw::PasswordEntryRow>(root, &|row| row.title() == "Private controller link")
        .unwrap();
    link.set_text("http://127.0.0.1:46003/#host=test");
    assert!(!link.is_sensitive());
    assert!(!button(root, "Connect").is_sensitive());
    let count = commands.borrow().len();
    monitor.send(Request::Control { link: "test" });
    assert_eq!(commands.borrow().len(), count);
    assert!(results.is_running());
    results.cancel();
    monitor.send(Request::Controller);
    assert!(link.is_sensitive());

    view.borrow_mut()["state"] = json!("online");
    view.borrow_mut()["searching"] = json!(false);
    view.borrow_mut()["waiting"] = json!(false);
    monitor.send(Request::Controller);
    results.start_search(query.clone());
    assert!(results.is_running());
    button(root, "Disconnect").emit_clicked();
    confirm_action(window, "Disconnect");
    assert!(!results.is_running());
    assert_eq!(results.seed_recipes(), [recipe]);

    view.borrow_mut()["state"] = json!("online");
    monitor.send(Request::Controller);
    results.start_search(query.clone());
    assert!(results.is_running());
    dialog.force_close();
    view.borrow_mut()["state"] = json!("error");
    monitor.send(Request::Controller);
    assert!(!results.is_running());
    assert_eq!(results.seed_recipes(), [recipe]);

    // The fake UI still sees a controller, but the real engine has none.
    // A stale banner must not turn a distributed request into a local run.
    results.clear();
    view.borrow_mut()["state"] = json!("online");
    monitor.send(Request::Controller);
    results.start_search(query);
    assert!(!results.is_running());
    monitor.send(Request::Disconnect);
}
