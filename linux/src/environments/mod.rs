// SPDX-License-Identifier: GPL-3.0-or-later

//! The window tracks the controller even after the dialog closes. The helper
//! belongs to the dialog and leaves when it closes.

mod community;
mod control;
mod controller;
pub mod guild;
mod help;
mod helper;
pub mod lobby;
mod peers;
mod ui;
#[cfg(test)]
mod widget_tests;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::results_pane::ResultsPane;
use controller::{Request, Snapshot, State};
use ui::{button, confirm, metrics, note, preview, speed, toast};

/// Check at session boundaries instead of relying on a one-second-old banner.
pub fn controller_active() -> Option<bool> {
    controller::send(Request::Controller)
        .ok()
        .map(|view| view.state.active())
}

/// Whether an active controller is currently set to scan on this computer.
pub fn controller_local() -> bool {
    controller::send(Request::Controller).is_ok_and(|view| view.state.active() && view.local)
}

/// Whether Seed Guild volunteering is currently active (connected or scheduled).
pub fn guild_active() -> bool {
    guild::active()
}

/// Keep the way back into Environments visible on all three panes, even
/// when starting a search navigates away from Query on a narrow window.
pub fn finder(
    app: &adw::Application,
    child: &impl IsA<gtk::Widget>,
    results: &Rc<ResultsPane>,
    views: &adw::ViewStack,
) -> gtk::Box {
    let monitor = Monitor::new(results, controller::send);
    // Hosting can start in the Community tab. Return to the search controls
    // once the controller connects so its status and disconnect action are visible.
    monitor.banner.connect_revealed_notify(glib::clone!(
        #[weak]
        views,
        move |banner| {
            if banner.is_revealed() {
                views.set_visible_child_name("finder");
            }
        }
    ));
    let finder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    child.set_vexpand(true);
    finder.append(child);
    finder.append(&monitor.banner);

    let action = gio::SimpleAction::new("environments", None);
    let weak = app.downgrade();
    action.connect_activate(move |_, _| {
        if let Some(window) = weak.upgrade().and_then(|app| app.active_window())
            && let Some(parent) = window.downcast_ref::<adw::ApplicationWindow>()
            && parent.visible_dialog().is_none()
        {
            monitor.present(parent);
        }
    });
    app.add_action(&action);
    // Quit can bypass the dialog's closed signal.
    app.connect_shutdown(|_| {
        let _ = helper::Request::Shutdown.send();
        let _ = guild::stop();
    });
    finder
}

/// Top-level Community view for lending CPU to public or shared searches.
pub fn community(results: &Rc<ResultsPane>) -> gtk::Widget {
    community::view(Rc::downgrade(results))
}

pub fn sidebar_group() -> adw::PreferencesGroup {
    let row = adw::ActionRow::builder()
        .title("Environments")
        .subtitle("Control a distributed search or help another device")
        .action_name("app.environments")
        .activatable(true)
        .build();
    row.add_prefix(&gtk::Image::from_icon_name("network-workgroup-symbolic"));
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let group = adw::PreferencesGroup::new();
    group.add(&row);
    group
}

struct Monitor {
    results: Weak<ResultsPane>,
    banner: adw::Banner,
    command: Box<dyn Fn(Request<'_>) -> serde_json::Result<Snapshot>>,
    panel: RefCell<Weak<control::Panel>>,
    poll: RefCell<Option<glib::SourceId>>,
    errored: Cell<bool>,
}

impl Monitor {
    fn new(
        results: &Rc<ResultsPane>,
        command: impl Fn(Request<'_>) -> serde_json::Result<Snapshot> + 'static,
    ) -> Rc<Self> {
        let banner = adw::Banner::builder()
            .button_label("Environments")
            .action_name("app.environments")
            .use_markup(false)
            .build();
        Rc::new(Self {
            results: Rc::downgrade(results),
            banner,
            command: Box::new(command),
            panel: RefCell::default(),
            poll: RefCell::default(),
            errored: Cell::new(false),
        })
    }

    fn finding(&self) -> bool {
        self.results
            .upgrade()
            .is_some_and(|results| results.is_running())
    }

    fn present(self: &Rc<Self>, parent: &adw::ApplicationWindow) {
        // PreferencesDialog enforces a 360px minimum inside the window frame.
        // A single preferences page can also fit smaller bottom sheets.
        let dialog = adw::Dialog::builder()
            .title("Environments")
            .content_width(480)
            .content_height(610)
            .build();
        let page = adw::PreferencesPage::new();
        let role = adw::ToggleGroup::builder().homogeneous(true).build();
        role.add(adw::Toggle::builder().label("Control").build());
        role.add(adw::Toggle::builder().label("Help").build());
        let group = adw::PreferencesGroup::new();
        group.add(&role);
        page.add(&group);
        let control = control::Panel::new(&page, &role, self);
        let help = help::Panel::new(&page, &role);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&page));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&toolbar));
        dialog.set_child(Some(&toasts));
        self.panel.replace(Rc::downgrade(&control));
        self.send(Request::Controller);
        role.connect_active_notify(glib::clone!(
            #[weak]
            control,
            #[weak]
            help,
            move |role| {
                let helping = role.active() == 1;
                control.select(!helping);
                help.select(helping);
            }
        ));
        let poll = Rc::new(Cell::new(None));
        poll.set(Some(glib::timeout_add_local(Duration::from_secs(1), {
            let help = Rc::downgrade(&help);
            let control = Rc::downgrade(&control);
            let poll = Rc::downgrade(&poll);
            move || {
                let (Some(control), Some(help)) = (control.upgrade(), help.upgrade()) else {
                    if let Some(poll) = poll.upgrade() {
                        poll.set(None);
                    }
                    return glib::ControlFlow::Break;
                };
                control.update_lock();
                help.poll();
                glib::ControlFlow::Continue
            }
        })));
        let destroy_poll = Rc::clone(&poll);
        dialog.connect_closed(glib::clone!(
            #[weak(rename_to = monitor)]
            self,
            move |_| {
                if let Some(id) = poll.take() {
                    id.remove();
                }
                monitor.panel.take();
                control.clear_link();
                help.close();
                if monitor.errored.replace(false) {
                    monitor.send(Request::Disconnect);
                }
            }
        ));
        dialog.connect_destroy(move |_| {
            if let Some(id) = destroy_poll.take() {
                id.remove();
            }
        });
        dialog.present(Some(parent));
    }

    // Exactly one controller poll, whether the dialog is open or closed.
    fn send(self: &Rc<Self>, request: Request<'_>) {
        let panel = self.panel.borrow().upgrade();
        if matches!(request, Request::Control { .. } | Request::Host { .. }) && self.finding() {
            if let Some(panel) = panel {
                panel.update_lock();
            }
            return;
        }
        let results = self.results.upgrade();
        let active = if let Ok(view) = (self.command)(request) {
            self.errored.set(view.state == State::Error);
            if let Some(results) = results {
                results.controller_update(view.state.active().then(|| view.live_rate()));
            }
            self.banner.set_title(&view.banner_title());
            self.banner.set_revealed(
                view.state.active() || (view.state == State::Error && panel.is_none()),
            );
            if let Some(panel) = panel {
                panel.update(&view);
            }
            view.state.active()
        } else {
            self.errored.set(false);
            // An unreadable reply must not leave a controller running
            // without a working disconnect button.
            let _ = (self.command)(Request::Disconnect);
            if let Some(results) = results {
                results.controller_update(None);
            }
            self.banner.set_revealed(false);
            if let Some(panel) = panel {
                panel.show_form(Some("Could not read cluster status. Disconnected."));
            }
            false
        };
        if !active {
            if let Some(id) = self.poll.take() {
                id.remove();
            }
        } else if self.poll.borrow().is_none() {
            let weak = Rc::downgrade(self);
            self.poll.replace(Some(glib::timeout_add_local(
                Duration::from_secs(1),
                move || {
                    let Some(monitor) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    monitor.send(Request::Controller);
                    glib::ControlFlow::Continue
                },
            )));
        }
    }
}
