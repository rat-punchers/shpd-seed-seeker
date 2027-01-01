// SPDX-License-Identifier: GPL-3.0-or-later

mod setup;

use std::cell::{Cell, RefCell};
use std::net::Ipv4Addr;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::controller::{Request, Snapshot, State};
use super::ui::{counters, speed};
use super::{Monitor, confirm, metrics, note, peers, toast};
use crate::format::group_digits;
use setup::Setup;

pub(super) struct Panel {
    monitor: Rc<Monitor>,
    role: adw::ToggleGroup,
    setup: Setup,
    live: adw::PreferencesGroup,
    host: adw::ActionRow,
    disconnect: gtk::Button,
    summary: adw::ActionRow,
    counters: [gtk::Label; 3],
    local: adw::SwitchRow,
    updating: Cell<bool>,
    searching: Cell<bool>,
    hosting: Cell<bool>,
    origin: RefCell<Option<String>>,
    issue: gtk::Label,
    helpers: adw::PreferencesGroup,
    broadcast: adw::ActionRow,
    copy: gtk::Button,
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
        host.add_prefix(&gtk::Image::from_icon_name("network-server-symbolic"));
        live.add(&host);
        let summary = adw::ActionRow::new();
        let (strip, counters) = counters();
        summary.add_prefix(&gtk::Image::from_icon_name(
            "network-transmit-receive-symbolic",
        ));
        live.add(&summary);
        live.add(&strip);
        let local = adw::SwitchRow::builder()
            .title("Scan on this computer")
            .build();
        local.add_prefix(&gtk::Image::from_icon_name("computer-symbolic"));
        live.add(&local);
        let issue = note("");
        issue.add_css_class("error");
        live.add(&issue);
        page.add(&live);

        let helpers = adw::PreferencesGroup::builder().title("Helpers").build();
        let broadcast = adw::ActionRow::builder().use_markup(false).build();
        let copy = gtk::Button::builder()
            .label("Copy Address")
            .valign(gtk::Align::Center)
            .build();
        broadcast.add_suffix(&copy);
        helpers.add(&broadcast);
        page.add(&helpers);

        let panel = Rc::new(Self {
            monitor: Rc::clone(monitor),
            role: role.clone(),
            setup,
            live,
            host,
            disconnect,
            summary,
            counters,
            local,
            updating: Cell::default(),
            searching: Cell::default(),
            hosting: Cell::default(),
            origin: RefCell::default(),
            issue,
            helpers,
            broadcast,
            copy,
            rows: RefCell::default(),
        });
        panel.connect_buttons();
        panel
    }

    fn connect_buttons(self: &Rc<Self>) {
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
        self.copy.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |button| {
                if let Some(origin) = panel.origin.borrow().as_deref() {
                    button.clipboard().set_text(origin);
                    toast(button, "Cluster address copied");
                }
            }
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
        self.setup
            .update_lock(self.monitor.finding() || super::guild::active());
    }

    pub(super) fn show_form(&self, message: Option<&str>) {
        self.origin.replace(None);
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
        self.origin.replace(view.origin.clone());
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
        self.summary.set_title(&view.banner_title());
        let [rate, tested, matches] = &self.counters;
        rate.set_label(&speed(view.live_rate()));
        tested.set_label(&group_digits(view.tested));
        matches.set_label(&group_digits(view.matches));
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
        self.helpers
            .set_title(&format!("Helpers ({})", view.peers.len()));
        // An all-interfaces host can also report loopback when no route is available.
        let loopback = view.hosting
            && view.origin.as_deref().is_some_and(|origin| {
                glib::Uri::parse(origin, glib::UriFlags::NONE)
                    .ok()
                    .and_then(|uri| uri.host())
                    .and_then(|host| host.parse::<Ipv4Addr>().ok())
                    .is_some_and(|ip| ip.is_loopback())
            });
        self.broadcast.set_title(if loopback {
            "Address for this computer only"
        } else if view.hosting {
            "Broadcasting on LAN & Tailnet"
        } else {
            "Cluster address"
        });
        self.broadcast
            .set_subtitle(view.origin.as_deref().unwrap_or_default());
        self.broadcast.set_visible(view.origin.is_some());
        self.copy.set_sensitive(online && view.origin.is_some());
        self.helpers.set_description(Some(if view.peers.is_empty() {
            if loopback {
                "Use a LAN or Tailnet address to connect helpers on other devices."
            } else if view.hosting {
                "Other Seed Seeker devices on your LAN or Tailnet discover this host \
                 automatically, or can join by address."
            } else {
                "Helpers on your LAN or Tailnet can discover this cluster or join by address."
            }
        } else {
            "Expand a helper to change its name, worker count or availability."
        }));
        self.rows
            .borrow_mut()
            .update(&self.helpers, &view.peers, &self.monitor);
    }
}
