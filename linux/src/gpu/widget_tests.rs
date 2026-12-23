// SPDX-License-Identifier: GPL-3.0-or-later

//! The GPU row and tag on the real panes, fed by hand instead of an engine.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use shpd_seedfinder_session::available_workers;
use shpd_seedfinder_session::gpu::{GpuInfo, GpuReason, GpuState, GpuStatus};

use super::setting::HELP;
use crate::query_pane::QueryPane;
use crate::results_pane::ResultsPane;

/// Lets the main loop run for a moment, so layout and toasts catch up.
pub fn settle(millis: u64) {
    let context = glib::MainContext::default();
    let until = Instant::now() + Duration::from_millis(millis);
    while Instant::now() < until {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn find<T: IsA<gtk::Widget>>(root: &gtk::Widget, wanted: &dyn Fn(&T) -> bool) -> Option<T> {
    if let Some(found) = root.downcast_ref::<T>().filter(|widget| wanted(widget)) {
        return Some(found.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = find(&widget, wanted) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn info(state: GpuState, reason: GpuReason) -> GpuInfo {
    GpuInfo {
        state,
        reason,
        // A name that would be broken markup.
        device_name: Some("R&D <GPU> 9".to_owned()),
        backend: Some("vulkan"),
    }
}

const fn status(state: GpuState) -> GpuStatus {
    GpuStatus {
        state,
        reason: GpuReason::None,
        screened: 0,
        passed: 0,
    }
}

/// Run on its own with `--ignored --test-threads=1`; normal unit tests need
/// no display.
#[test]
#[ignore = "requires a GTK display"]
#[allow(clippy::too_many_lines)] // One walk through a search and its switch.
fn the_row_and_tag_follow_the_gpu() {
    adw::init().unwrap();
    gio::resources_register_include!("dev.seedseeker.SeedSeeker.gresource").unwrap();
    crate::load_stylesheet();
    let toasts = adw::ToastOverlay::new();
    let query = QueryPane::new(gio::Menu::new().upcast_ref());
    let results = ResultsPane::new(&toasts);
    let split = adw::NavigationSplitView::builder()
        .sidebar(&query.page)
        .content(&results.page)
        .build();
    toasts.set_child(Some(&split));
    let window = adw::ApplicationWindow::builder()
        .content(&toasts)
        .default_width(760)
        .default_height(700)
        .build();
    window.present();

    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let note = |entry: &str| {
        let (log, entry) = (Rc::clone(&log), entry.to_owned());
        move || log.borrow_mut().push(entry.clone())
    };
    query.connect_gpu_toggled({
        let log = Rc::clone(&log);
        move |on| log.borrow_mut().push(format!("switched {on}"))
    });
    query.connect_gpu_retry(note("retry"));
    query.connect_changed(note("changed"));
    results.gpu.connect_intro(note("intro"));
    results.connect_gpu_status({
        let query = Rc::clone(&query);
        move |search| query.set_gpu_status(search)
    });

    let root = query.page.clone().upcast::<gtk::Widget>();
    let row = find::<adw::SwitchRow>(&root, &|row| row.title() == "GPU acceleration").unwrap();
    let group = row
        .ancestor(adw::PreferencesGroup::static_type())
        .and_downcast::<adw::PreferencesGroup>()
        .unwrap();
    let retry = find::<gtk::Button>(&root, &|button| {
        button.label().as_deref() == Some("Try Again")
    })
    .unwrap();
    let subtitle = || row.subtitle().unwrap_or_default().to_string();
    let tag = &results.gpu.tag;

    // Until asked, and with the GPU unavailable, the row says so without
    // passing for the user's own hand on the switch.
    assert!(group.is_visible() && row.is_active());
    assert_eq!(subtitle(), HELP);
    query.set_gpu_info(info(GpuState::Unavailable, GpuReason::NoAdapter));
    assert!(group.is_visible() && !row.is_active() && !row.is_sensitive());
    assert_eq!(subtitle(), HELP);
    assert_eq!(
        group.description().as_deref(),
        Some("No supported graphics driver found. Installing your GPU's Vulkan driver may help.")
    );
    query.set_gpu_info(info(GpuState::Unavailable, GpuReason::NotBuilt));
    assert!(!row.is_visible());
    assert_eq!(group.is_visible(), available_workers() > 1);
    query.set_gpu_info(info(GpuState::Idle, GpuReason::None));
    assert!(row.is_visible() && row.is_active() && row.is_sensitive());
    assert_eq!(group.description().unwrap_or_default(), "");
    assert_eq!(subtitle(), "R&D <GPU> 9");
    let shown = find::<gtk::Label>(row.upcast_ref(), &|label| label.text() == "R&D <GPU> 9");
    assert!(shown.is_some(), "the device name was read as markup");
    assert!(log.borrow().is_empty(), "{:?}", log.borrow());

    // A search: the tag shows only while the GPU screens.
    results.gpu.set_device(Some("R&D <GPU> 9"));
    results.gpu.begin_search();
    query.set_running(true);
    assert!(row.is_sensitive() && !tag.is_visible());
    results.gpu.poll(status(GpuState::Starting), true);
    assert!(!tag.is_visible());
    results.gpu.poll(status(GpuState::Active), true);
    assert!(tag.is_visible());
    assert_eq!(
        tag.tooltip_text().as_deref(),
        Some("R&D <GPU> 9 is ruling out seeds that can't match.")
    );
    assert_eq!(subtitle(), "R&D <GPU> 9 · speeding up this search");
    results.gpu.reopen_search();
    results.gpu.poll(status(GpuState::Starting), true);
    assert!(tag.is_visible());

    // The note follows two seconds in view, and outlives a finished search.
    let text = "Sped up by your GPU. Results stay the same.";
    let overlay = toasts.clone().upcast::<gtk::Widget>();
    let toast = || find::<gtk::Label>(&overlay, &|label| label.text() == text).is_some();
    settle(1_500);
    results.gpu.poll(status(GpuState::Active), false);
    settle(700);
    results.gpu.poll(status(GpuState::Active), true);
    assert!(log.borrow().is_empty() && !toast());
    settle(2_050);
    results.gpu.poll(status(GpuState::Active), true);
    assert_eq!(log.take(), ["intro"]);
    results.gpu.end_search();
    settle(400);
    assert!(toast() && !tag.is_visible());
    assert_eq!(subtitle(), "R&D <GPU> 9 · sped up the last search");

    // The switch works during a search; from the user it is one edit.
    row.set_active(false);
    assert_eq!(log.take(), ["switched false"]);
    assert_eq!(subtitle(), HELP);
    results.gpu.retire_intro();
    settle(600);
    assert!(!toast());
    row.set_active(true);
    assert_eq!(log.take(), ["switched true"]);

    // A failure offers another try, which clears it at once.
    results.gpu.begin_search();
    let lost = GpuStatus {
        reason: GpuReason::DeviceLost,
        ..status(GpuState::Failed)
    };
    results.gpu.poll(lost, true);
    assert!(retry.is_visible() && !tag.is_visible());
    assert_eq!(
        subtitle(),
        "Stopped after a graphics driver problem. Searches use the CPU."
    );
    retry.emit_clicked();
    results.gpu.forget_failure();
    results.gpu.poll(lost, true);
    assert_eq!(log.take(), ["retry"]);
    assert!(!retry.is_visible());
    assert_eq!(subtitle(), HELP);
    results.clear();
    assert!(!tag.is_visible());
    window.destroy();
}
