// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::controller::{Request, Snapshot, State};
use super::{Monitor, button, confirm, metrics, note, peers, preview};

pub(super) struct Panel {
    monitor: Rc<Monitor>,
    role: adw::ToggleGroup,
    form: adw::PreferencesGroup,
    link: adw::PasswordEntryRow,
    error: gtk::Label,
    live: adw::PreferencesGroup,
    host: adw::ActionRow,
    summary: adw::ActionRow,
    local: adw::SwitchRow,
    updating: Cell<bool>,
    searching: Cell<bool>,
    issue: gtk::Label,
    helpers: adw::PreferencesGroup,
    pair: gtk::Button,
    invite: adw::ActionRow,
    rows: RefCell<peers::Rows>,
}

impl Panel {
    pub(super) fn new(
        page: &adw::PreferencesPage,
        role: &adw::ToggleGroup,
        monitor: &Rc<Monitor>,
    ) -> Rc<Self> {
        let form = adw::PreferencesGroup::builder()
            .title("Control searches")
            .build();
        let link = adw::PasswordEntryRow::builder()
            .title("Private controller link")
            .enable_undo(false)
            .build();
        form.add(&link);
        let destination = note("");
        form.add(&destination);
        form.add(&note("Use a trusted private network. The host and helpers receive your search. Keep this link private and invite helpers separately."));
        let error = note("");
        error.add_css_class("error");
        form.add(&error);
        let connect = button("Connect", "suggested-action");
        preview(&link, &destination, &connect, "/#host=");
        form.add(&connect);
        page.add(&form);

        let live = adw::PreferencesGroup::builder()
            .title("Distributed search")
            .build();
        let host = adw::ActionRow::builder()
            .title("Cluster host")
            .use_markup(false)
            .build();
        let disconnect = gtk::Button::builder()
            .label("Disconnect")
            .css_classes(["flat", "error"])
            .valign(gtk::Align::Center)
            .build();
        host.add_suffix(&disconnect);
        live.add(&host);
        let summary = adw::ActionRow::new();
        live.add(&summary);
        let local = adw::SwitchRow::builder()
            .title("Scan on this computer")
            .build();
        live.add(&local);
        let issue = note("");
        issue.add_css_class("error");
        live.add(&issue);
        page.add(&live);

        let pair = gtk::Button::builder().label("Pair Device").build();
        let helpers = adw::PreferencesGroup::builder()
            .title("Helpers")
            .header_suffix(&pair)
            .build();
        let invite = adw::ActionRow::builder().title("One-use link").build();
        let copy = gtk::Button::builder()
            .label("Copy Link")
            .valign(gtk::Align::Center)
            .css_classes(["suggested-action"])
            .build();
        let revoke = gtk::Button::builder()
            .label("Revoke")
            .valign(gtk::Align::Center)
            .css_classes(["flat", "error"])
            .build();
        invite.add_suffix(&copy);
        invite.add_suffix(&revoke);
        helpers.add(&invite);
        page.add(&helpers);

        let panel = Rc::new(Self {
            monitor: Rc::clone(monitor),
            role: role.clone(),
            form,
            link,
            error,
            live,
            host,
            summary,
            local,
            updating: Cell::default(),
            searching: Cell::default(),
            issue,
            helpers,
            pair,
            invite,
            rows: RefCell::default(),
        });
        panel.connect_buttons(&connect, &disconnect, &copy, &revoke);
        panel
    }

    fn connect_buttons(
        self: &Rc<Self>,
        connect: &gtk::Button,
        disconnect: &gtk::Button,
        copy: &gtk::Button,
        revoke: &gtk::Button,
    ) {
        connect.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                let link = panel.link.text();
                panel.clear_link();
                panel.monitor.send(Request::Control { link: link.trim() });
            }
        ));
        disconnect.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |button| {
                let monitor = Rc::clone(&panel.monitor);
                if panel.searching.get() || monitor.finding() {
                    confirm(
                        button,
                        "Disconnect from the cluster?",
                        "This will stop the distributed search.",
                        "Disconnect",
                        move || monitor.send(Request::Disconnect),
                    );
                } else {
                    monitor.send(Request::Disconnect);
                }
            }
        ));
        self.local.connect_active_notify(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |row| {
                if !panel.updating.get() {
                    panel.monitor.send(Request::Local {
                        enabled: row.is_active(),
                    });
                }
            }
        ));
        self.pair.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |button| {
                panel.monitor.send(Request::Invite);
                // The host replies asynchronously. Avoid issuing two links
                // on a double click while waiting for the next poll.
                button.set_sensitive(false);
            }
        ));
        revoke.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.monitor.send(Request::Revoke)
        ));
        copy.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |button| panel.copy_invite(button)
        ));
    }

    fn copy_invite(&self, button: &gtk::Button) {
        let copied = if let Ok(view) = (self.monitor.command)(Request::Controller)
            && view.state == State::Online
            && let Some((link, _)) = view.invitation()
        {
            button.clipboard().set_text(link);
            "One-use helper link copied"
        } else {
            self.monitor.send(Request::Controller);
            "Link unavailable. Pair a device to get a new link."
        };
        if let Some(dialog) = button
            .ancestor(adw::PreferencesDialog::static_type())
            .and_downcast::<adw::PreferencesDialog>()
        {
            dialog.add_toast(adw::Toast::new(copied));
        }
    }

    pub(super) fn clear_link(&self) {
        self.link.set_text("");
    }

    pub(super) fn select(&self, selected: bool) {
        self.clear_link();
        if selected {
            self.monitor.send(Request::Controller);
        } else {
            self.form.set_visible(false);
        }
    }

    pub(super) fn update_lock(&self) {
        if self.form.get_visible() {
            let running = self.monitor.finding();
            self.form.set_sensitive(!running);
            self.form.set_description(Some(if running {
                "Stop the current search or wait for it to finish before connecting."
            } else {
                "Paste the private controller link printed by your cluster host. Connecting replaces any other controller."
            }));
        }
    }

    pub(super) fn show_form(&self, message: Option<&str>) {
        self.role.set_sensitive(true);
        self.live.set_visible(false);
        self.helpers.set_visible(false);
        self.rows.borrow_mut().clear(&self.helpers);
        self.form.set_visible(true);
        self.update_lock();
        self.error.set_label(message.unwrap_or_default());
        self.error.set_visible(message.is_some());
    }

    pub(super) fn update(&self, view: &Snapshot) {
        if !view.state.active() {
            self.show_form(view.error.as_deref());
            return;
        }
        self.role.set_sensitive(false);
        self.form.set_visible(false);
        self.live.set_visible(true);
        self.helpers.set_visible(true);
        self.searching.set(view.searching);
        self.live.set_description(Some(if view.waiting {
            "Turn on scanning here or enable an online helper to keep searching."
        } else if view.searching {
            "Close this panel to see results or stop the search. You can return from the window banner."
        } else {
            "Close this panel and start a search as usual. Distributed searches use CPU workers."
        }));
        self.host
            .set_subtitle(view.origin.as_deref().unwrap_or_default());
        self.summary.set_title(view.status());
        self.summary
            .set_subtitle(&metrics(view.live_rate(), view.tested, view.matches));
        self.updating.set(true);
        self.local.set_active(view.local);
        self.updating.set(false);
        self.local.set_subtitle(&metrics(
            view.local_rate,
            view.local_tested,
            view.local_matches,
        ));
        self.issue
            .set_label(view.error.as_deref().unwrap_or_default());
        self.issue.set_visible(view.error.is_some());

        let online = view.state == State::Online;
        self.helpers.set_sensitive(online);
        self.pair.set_sensitive(view.peers.len() < 16);
        let invite = view.invitation();
        self.pair.set_visible(invite.is_none());
        self.invite.set_visible(invite.is_some());
        if let Some((_, seconds)) = invite {
            self.invite
                .set_subtitle(&format!("Expires in {}:{:02}", seconds / 60, seconds % 60));
        }
        self.helpers.set_description(Some(if view.peers.is_empty() {
            "Share a one-use link with a trusted helper. It expires in five minutes."
        } else {
            "Expand a helper to change its name, worker count or availability."
        }));
        self.rows
            .borrow_mut()
            .update(&self.helpers, &view.peers, &self.monitor);
    }
}
