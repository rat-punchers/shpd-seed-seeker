// SPDX-License-Identifier: GPL-3.0-or-later

mod invite;
mod setup;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::controller::{Request, Snapshot, State};
use super::{Monitor, confirm, metrics, note, peers};
use invite::InviteGuard;
use setup::Setup;

pub(super) struct Panel {
    monitor: Rc<Monitor>,
    role: adw::ToggleGroup,
    setup: Setup,
    live: adw::PreferencesGroup,
    host: adw::ActionRow,
    disconnect: gtk::Button,
    summary: adw::ActionRow,
    local: adw::SwitchRow,
    updating: Cell<bool>,
    searching: Cell<bool>,
    hosting: Cell<bool>,
    issue: gtk::Label,
    helpers: adw::PreferencesGroup,
    pair: gtk::Button,
    requesting_invite: InviteGuard,
    invite: adw::ActionRow,
    rows: RefCell<peers::Rows>,
}

impl Panel {
    pub(super) fn new(
        page: &adw::PreferencesPage,
        role: &adw::ToggleGroup,
        monitor: &Rc<Monitor>,
    ) -> Rc<Self> {
        let setup = Setup::new(page, monitor);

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
            setup,
            live,
            host,
            disconnect,
            summary,
            local,
            updating: Cell::default(),
            searching: Cell::default(),
            hosting: Cell::default(),
            issue,
            helpers,
            pair,
            requesting_invite: InviteGuard::default(),
            invite,
            rows: RefCell::default(),
        });
        panel.connect_buttons(&copy, &revoke);
        panel
    }

    fn connect_buttons(self: &Rc<Self>, copy: &gtk::Button, revoke: &gtk::Button) {
        self.disconnect.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |button| {
                let monitor = Rc::clone(&panel.monitor);
                if panel.searching.get() || monitor.finding() {
                    let (title, body, action) = if panel.hosting.get() {
                        (
                            "Stop hosting the cluster?",
                            "This will stop the distributed search and disconnect all helpers.",
                            "Stop Hosting",
                        )
                    } else {
                        (
                            "Disconnect from the cluster?",
                            "This will stop the distributed search.",
                            "Disconnect",
                        )
                    };
                    confirm(button, title, body, action, move || {
                        monitor.send(Request::Disconnect);
                    });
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
            move |_| {
                // The host replies asynchronously. Keep Pair Device insensitive
                // across polls until an invitation arrives, offline, revoke, or timeout.
                panel.requesting_invite.begin();
                panel.monitor.send(Request::Invite);
            }
        ));
        revoke.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                panel.requesting_invite.clear();
                panel.monitor.send(Request::Revoke);
            }
        ));
        copy.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |button| invite::copy(&panel.monitor, button)
        ));
    }

    pub(super) fn clear_link(&self) {
        self.setup.clear_link();
    }

    pub(super) fn select(&self, selected: bool) {
        self.clear_link();
        if selected {
            self.monitor.send(Request::Controller);
        } else {
            self.setup.set_visible(false);
        }
    }

    pub(super) fn update_lock(&self) {
        self.setup.update_lock(self.monitor.finding());
    }

    pub(super) fn show_form(&self, message: Option<&str>) {
        self.requesting_invite.clear();
        self.role.set_sensitive(true);
        self.live.set_visible(false);
        self.helpers.set_visible(false);
        self.rows.borrow_mut().clear(&self.helpers);
        self.setup.set_visible(true);
        self.update_lock();
        self.setup.set_error(message);
    }

    pub(super) fn update(&self, view: &Snapshot) {
        if !view.state.active() {
            self.show_form(view.error.as_deref());
            return;
        }
        self.role.set_sensitive(false);
        self.setup.set_visible(false);
        self.live.set_visible(true);
        self.helpers.set_visible(true);
        self.searching.set(view.searching);
        self.hosting.set(view.hosting);
        self.live.set_description(Some(if view.waiting {
            "Turn on scanning here or enable an online helper to keep searching."
        } else if view.searching {
            "Close this panel to see results or stop the search. You can return from the window banner."
        } else {
            "Close this panel and start a search as usual. Local scans use this computer's worker count and GPU setting."
        }));
        self.host.set_title(if view.hosting {
            "Local cluster host"
        } else {
            "Cluster host"
        });
        self.host
            .set_subtitle(view.origin.as_deref().unwrap_or_default());
        self.disconnect.set_label(if view.hosting {
            "Stop Hosting"
        } else {
            "Disconnect"
        });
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
        let requesting = self
            .requesting_invite
            .in_flight(online, view.invite.is_some());
        self.helpers.set_sensitive(online);
        self.pair
            .set_sensitive(view.peers.len() < 16 && !requesting);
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
