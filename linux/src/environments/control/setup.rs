// SPDX-License-Identifier: GPL-3.0-or-later

//! Controller setup groups: direct native hosting and external host connection.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::super::controller::{Request, parse_port, suggest_host};
use super::super::{Monitor, button, note, preview};

const HOST_DESCRIPTION: &str = "Host a private cluster on this computer so other native Seed \
    Seeker apps or CLI workers on your LAN or tailnet can help.";
const CONNECT_DESCRIPTION: &str = "Paste the private controller link printed by an external \
    cluster host. Connecting replaces any other controller.";
const HOST_LOCKED: &str =
    "Stop the current search or wait for it to finish before hosting or connecting.";
const CONNECT_LOCKED: &str = "Stop the current search or wait for it to finish before connecting.";

pub(super) struct Setup {
    host_group: adw::PreferencesGroup,
    connect_group: adw::PreferencesGroup,
    link: adw::PasswordEntryRow,
    error: gtk::Label,
}

impl Setup {
    pub(super) fn new(page: &adw::PreferencesPage, monitor: &Rc<Monitor>) -> Self {
        let suggestion = suggest_host();
        let host_group = adw::PreferencesGroup::builder()
            .title("Host on this computer")
            .description(HOST_DESCRIPTION)
            .build();
        let bind_host = adw::EntryRow::builder()
            .title("Bind IPv4")
            .text(&suggestion.host)
            .build();
        let port = adw::EntryRow::builder()
            .title("Port")
            .text(suggestion.port.to_string())
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let error = note("");
        error.add_css_class("error");
        error.set_visible(false);
        let start_hosting = button("Start Hosting", "suggested-action");
        host_group.add(&bind_host);
        host_group.add(&port);
        host_group.add(&error);
        host_group.add(&start_hosting);
        page.add(&host_group);

        wire_host_form(&bind_host, &port, &start_hosting, monitor);

        let connect_group = adw::PreferencesGroup::builder()
            .title("Connect to external host")
            .description(CONNECT_DESCRIPTION)
            .build();
        let link = adw::PasswordEntryRow::builder()
            .title("Private controller link")
            .enable_undo(false)
            .build();
        connect_group.add(&link);
        let destination = note("");
        connect_group.add(&destination);
        connect_group.add(&note(
            "Use a trusted private network. The host and helpers receive your search. \
             Keep this link private and invite helpers separately.",
        ));
        let connect = gtk::Button::builder()
            .label("Connect")
            .css_classes(["pill"])
            .halign(gtk::Align::Center)
            .margin_top(18)
            .build();
        preview(&link, &destination, &connect, "/#host=");
        connect_group.add(&connect);
        page.add(&connect_group);

        connect.connect_clicked(glib::clone!(
            #[weak]
            monitor,
            #[weak]
            link,
            move |_| {
                let value = link.text();
                link.set_text("");
                monitor.send(Request::Control { link: value.trim() });
            }
        ));

        Self {
            host_group,
            connect_group,
            link,
            error,
        }
    }

    pub(super) fn clear_link(&self) {
        self.link.set_text("");
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.host_group.set_visible(visible);
        self.connect_group.set_visible(visible);
    }

    pub(super) fn set_error(&self, message: Option<&str>) {
        self.error.set_label(message.unwrap_or_default());
        self.error.set_visible(message.is_some());
    }

    pub(super) fn update_lock(&self, running: bool) {
        if self.host_group.get_visible() {
            self.host_group.set_sensitive(!running);
            self.connect_group.set_sensitive(!running);
            self.host_group.set_description(Some(if running {
                HOST_LOCKED
            } else {
                HOST_DESCRIPTION
            }));
            self.connect_group.set_description(Some(if running {
                CONNECT_LOCKED
            } else {
                CONNECT_DESCRIPTION
            }));
        }
    }
}

fn wire_host_form(
    bind_host: &adw::EntryRow,
    port: &adw::EntryRow,
    start_hosting: &gtk::Button,
    monitor: &Rc<Monitor>,
) {
    let update_host_ready = {
        let bind_host = bind_host.downgrade();
        let port = port.downgrade();
        let start_hosting = start_hosting.downgrade();
        move || {
            let (Some(bind_host), Some(port), Some(start_hosting)) =
                (bind_host.upgrade(), port.upgrade(), start_hosting.upgrade())
            else {
                return;
            };
            let ready = !bind_host.text().trim().is_empty() && parse_port(&port.text()).is_some();
            start_hosting.set_sensitive(ready);
        }
    };
    update_host_ready();
    bind_host.connect_changed({
        let update_host_ready = update_host_ready.clone();
        move |_| update_host_ready()
    });
    port.connect_changed(move |_| update_host_ready());
    start_hosting.connect_clicked(glib::clone!(
        #[weak]
        monitor,
        #[weak]
        bind_host,
        #[weak]
        port,
        move |_| {
            let host = bind_host.text();
            let host = host.trim();
            if !host.is_empty()
                && let Some(port) = parse_port(&port.text())
            {
                monitor.send(Request::Host { host, port });
            }
        }
    ));
}
