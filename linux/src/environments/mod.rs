// SPDX-License-Identifier: GPL-3.0-or-later

//! The window tracks the controller even after the dialog closes. The helper
//! belongs to the dialog and leaves when it closes.

mod control;
mod controller;
mod help;
mod helper;
mod peers;
#[cfg(test)]
mod widget_tests;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::results_pane::ResultsPane;
use controller::{Request, Snapshot, State};

/// Check at session boundaries instead of relying on a one-second-old banner.
pub fn controller_active() -> Option<bool> {
    controller::send(Request::Controller)
        .ok()
        .map(|view| view.state.active())
}

/// Keep the way back into Environments visible on all three panes, even
/// when starting a search navigates away from Query on a narrow window.
pub fn finder(
    app: &adw::Application,
    child: &impl IsA<gtk::Widget>,
    results: &Rc<ResultsPane>,
) -> gtk::Box {
    let monitor = Monitor::new(results, controller::send);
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
    });
    finder
}

pub fn sidebar_group() -> adw::PreferencesGroup {
    let row = adw::ActionRow::builder()
        .title("Environments")
        .subtitle("Control a distributed search or help another device")
        .action_name("app.environments")
        .activatable(true)
        .build();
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
        })
    }

    fn finding(&self) -> bool {
        self.results
            .upgrade()
            .is_some_and(|results| results.is_running())
    }

    fn present(self: &Rc<Self>, parent: &adw::ApplicationWindow) {
        let dialog = adw::PreferencesDialog::builder()
            .title("Environments")
            .search_enabled(false)
            .content_width(480)
            .content_height(620)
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
        dialog.add(&page);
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
        let poll = Cell::new(Some(glib::timeout_add_local(Duration::from_secs(1), {
            let help = Rc::clone(&help);
            let control = Rc::clone(&control);
            move || {
                control.update_lock();
                help.poll();
                glib::ControlFlow::Continue
            }
        })));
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
            }
        ));
        dialog.present(Some(parent));
    }

    // Exactly one controller poll, whether the dialog is open or closed.
    fn send(self: &Rc<Self>, request: Request<'_>) {
        let panel = self.panel.borrow().upgrade();
        if matches!(request, Request::Control { .. }) && self.finding() {
            if let Some(panel) = panel {
                panel.update_lock();
            }
            return;
        }
        let results = self.results.upgrade();
        let active = if let Ok(view) = (self.command)(request) {
            if let Some(results) = results {
                results.controller_update(view.state.active().then(|| view.live_rate()));
            }
            self.banner.set_title(view.status());
            self.banner.set_revealed(
                view.state.active() || (view.state == State::Error && panel.is_none()),
            );
            if let Some(panel) = panel {
                panel.update(&view);
            }
            view.state.active()
        } else {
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

fn preview(
    link: &adw::PasswordEntryRow,
    label: &gtk::Label,
    button: &gtk::Button,
    marker: &'static str,
) {
    label.set_visible(false);
    button.set_sensitive(false);
    let label = label.clone();
    let button = button.clone();
    link.connect_changed(move |entry| {
        let text = entry.text();
        let origin = helper::preview_origin(&text, marker);
        button.set_sensitive(origin.is_some());
        label.set_visible(!text.trim().is_empty());
        if let Some(origin) = origin {
            label.remove_css_class("error");
            label.set_label(&format!("Connect to {origin}"));
        } else {
            label.add_css_class("error");
            label.set_label(
                "Paste the original link for this role, including its private fragment.",
            );
        }
    });
}

fn speed(rate: f64) -> String {
    if rate < 1.0 {
        format!("{rate:.1}")
    } else {
        crate::format::seed_rate(rate)
    }
}

fn metrics(rate: f64, tested: u64, matches: u64) -> String {
    use crate::format::group_digits;
    let noun = if matches == 1 { "match" } else { "matches" };
    format!(
        "{} seeds/s · {} tested · {} {noun}",
        speed(rate),
        group_digits(tested),
        group_digits(matches)
    )
}

fn confirm(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    body: &str,
    action: &str,
    accept: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(title), Some(body));
    dialog.add_responses(&[("cancel", "Cancel"), ("confirm", action)]);
    dialog.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    dialog.connect_response(Some("confirm"), move |_, _| accept());
    dialog.present(Some(parent));
}

fn note(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .margin_top(12)
        .build()
}

fn button(label: &str, style: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .css_classes(["pill", style])
        .halign(gtk::Align::Center)
        .margin_top(18)
        .build()
}
