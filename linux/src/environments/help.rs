// SPDX-License-Identifier: GPL-3.0-or-later

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use shpd_seedfinder_session::available_workers;

use super::helper::{Request, Snapshot, valid_name};
use super::{button, note, preview, speed};
use crate::format::group_digits;

pub(super) struct Panel {
    role: adw::ToggleGroup,
    form: adw::PreferencesGroup,
    link: adw::PasswordEntryRow,
    name: adw::EntryRow,
    cpu: adw::SpinRow,
    message: gtk::Label,
    live: adw::PreferencesGroup,
    device: adw::ActionRow,
    workers: adw::ActionRow,
    tested: gtk::Label,
    matches: gtk::Label,
    speed: gtk::Label,
}

impl Panel {
    pub(super) fn new(page: &adw::PreferencesPage, role: &adw::ToggleGroup) -> Rc<Self> {
        let form = adw::PreferencesGroup::builder()
            .title("Join as a helper")
            .description("Ask the controller to pair a device in Environments. Paste the original invitation here before opening it in a browser.")
            .visible(false)
            .build();
        let link = adw::PasswordEntryRow::builder()
            .title("One-use helper link")
            .enable_undo(false)
            .build();
        let name = adw::EntryRow::builder()
            .title("Device name")
            .text("Linux PC")
            .build();
        let max = u16::try_from(available_workers().min(1024)).unwrap();
        let cpu = adw::SpinRow::with_range(1.0, f64::from(max), 1.0);
        cpu.set_title("CPU limit");
        cpu.set_subtitle("Maximum number of workers");
        cpu.set_value(1.0);
        cpu.set_sensitive(max > 1);
        form.add(&link);
        form.add(&name);
        form.add(&cpu);

        let guidance = note(
            "Only join a trusted controller on a private network. It can run seed searches \
             on this computer and receive matches. Closing this panel stops helping.",
        );
        form.add(&guidance);
        let host = note("");
        form.add(&host);
        let message = note("");
        message.add_css_class("error");
        form.add(&message);
        let join = button("Join as Helper", "suggested-action");
        form.add(&join);
        page.add(&form);

        let live = adw::PreferencesGroup::builder()
            .description("The controller assigns work. Closing this panel stops helping.")
            .visible(false)
            .build();
        let device = adw::ActionRow::builder().use_markup(false).build();
        let workers = adw::ActionRow::builder().title("Workers").build();
        live.add(&device);
        live.add(&workers);
        let tested = metric(&live, "Seeds tested");
        let matches = metric(&live, "Matches");
        let speed = metric(&live, "Seeds per second");
        let stop = button("Stop Helping", "destructive-action");
        live.add(&stop);
        page.add(&live);

        preview(&link, &host, &join, "/join#join=");
        let panel = Rc::new(Self {
            role: role.clone(),
            form,
            link,
            name,
            cpu,
            message,
            live,
            device,
            workers,
            tested,
            matches,
            speed,
        });
        join.connect_clicked(glib::clone!(
            #[weak]
            panel,
            move |_| panel.join()
        ));
        stop.connect_clicked(glib::clone!(
            #[weak]
            panel,
            move |_| panel.refresh(Request::Leave)
        ));
        panel
    }

    pub(super) fn select(&self, selected: bool) {
        self.link.set_text("");
        if selected {
            self.refresh(Request::Status);
        } else {
            let _ = Request::Leave.send();
            self.form.set_visible(false);
        }
    }

    pub(super) fn poll(&self) {
        if self.live.get_visible() {
            self.refresh(Request::Status);
        }
    }

    pub(super) fn close(&self) {
        self.link.set_text("");
        if self.role.active() == 1 {
            let _ = Request::Leave.send();
        }
    }

    fn join(&self) {
        let name = self.name.text();
        if !valid_name(&name) {
            self.show_form(Some(
                "Choose a device name of 1–40 characters. Emoji may count twice.",
            ));
            self.name.grab_focus();
            return;
        }
        let link = self.link.text();
        self.link.set_text("");
        self.cpu.update();
        // SpinRow bounds the value to the machine's limit, at most 1024.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let capacity = self.cpu.value().round() as u16;
        self.refresh(Request::Join {
            link: link.trim(),
            name: name.trim(),
            capacity,
        });
    }

    fn show_form(&self, error: Option<&str>) {
        self.role.set_sensitive(true);
        self.live.set_visible(false);
        self.form.set_visible(true);
        self.message.set_label(error.unwrap_or_default());
        self.message.set_visible(error.is_some());
    }

    fn refresh(&self, request: Request<'_>) {
        match request.send() {
            Ok(view) if view.state.can_join() => self.show_form(view.error.as_deref()),
            Ok(view) => self.show_live(&view),
            Err(_) => {
                // Don't leave workers running if the UI can't track them.
                let _ = Request::Leave.send();
                self.show_form(Some("Could not read helper status. Helping has stopped."));
            }
        }
    }

    fn show_live(&self, view: &Snapshot) {
        self.role.set_sensitive(false);
        self.form.set_visible(false);
        self.live.set_visible(true);
        self.device.set_title(&view.name);
        self.device.set_subtitle(view.state.label());
        self.workers.set_subtitle(&format!(
            "{} active · {} assigned · {} maximum",
            view.active, view.workers, view.capacity
        ));
        self.tested.set_label(&group_digits(view.tested));
        self.matches.set_label(&group_digits(view.matches));
        self.speed.set_label(&speed(view.rate));
    }
}

fn metric(group: &adw::PreferencesGroup, title: &str) -> gtk::Label {
    let row = adw::ActionRow::builder().title(title).build();
    let value = gtk::Label::new(None);
    value.add_css_class("numeric");
    row.add_suffix(&value);
    group.add(&row);
    value
}

#[cfg(test)]
pub(super) fn exercise_joining() {
    use super::helper::State;
    use super::widget_tests::find;

    let page = adw::PreferencesPage::new();
    let role = adw::ToggleGroup::new();
    let panel = Panel::new(&page, &role);
    let button = |label| {
        find::<gtk::Button>(page.upcast_ref(), &|b| b.label().as_deref() == Some(label)).unwrap()
    };
    let join = button("Join as Helper");
    let stop = button("Stop Helping");
    panel.refresh(Request::Status);
    assert!(panel.form.get_visible() && !panel.live.get_visible());
    assert!(!join.is_sensitive());
    assert!((panel.cpu.value() - 1.0).abs() < f64::EPSILON);
    assert!(!panel.link.enables_undo());

    panel.link.set_text("invalid");
    assert!(!join.is_sensitive());
    panel
        .link
        .set_text("http://127.0.0.1:46003/join#join=invalid");
    assert!(join.is_sensitive());
    join.emit_clicked();
    assert!(panel.link.text().is_empty());
    assert!(!join.is_sensitive());
    assert!(panel.message.get_visible());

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
    assert_eq!(panel.device.title(), "R&D <Desk>");
    assert_eq!(panel.device.subtitle().as_deref(), Some("Searching"));
    assert_eq!(panel.tested.label(), "1\u{202f}234");
    assert_eq!(panel.matches.label(), "5");
    assert_eq!(panel.speed.label(), "120");

    view.state = State::Disabled;
    view.name = "New name".to_owned();
    view.workers = 1;
    view.active = 0;
    panel.show_live(&view);
    assert_eq!(panel.device.title(), "New name");
    assert_eq!(
        panel.device.subtitle().as_deref(),
        Some("Disabled by controller")
    );
    assert_eq!(
        panel.workers.subtitle().as_deref(),
        Some("0 active · 1 assigned · 4 maximum")
    );
    stop.emit_clicked();
    assert!(role.is_sensitive());
    assert!(panel.form.get_visible() && !panel.live.get_visible());
    assert!(!join.is_sensitive());
}
