// SPDX-License-Identifier: GPL-3.0-or-later

//! Controller setup groups: direct native hosting and external host connection.

use std::net::Ipv4Addr;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::super::controller::{DEFAULT_HOST, DEFAULT_PORT, Request, normalize_host, parse_port};
use super::super::helper::valid_name;
use super::super::ui::paste_button;
use super::super::{Monitor, button, note, preview};

const HOST_DESCRIPTION: &str = "Nearby devices can discover this host on your LAN or Tailnet.";
const CONNECT_DESCRIPTION: &str = "Connecting replaces any other controller.";
const HOST_LOCKED: &str =
    "Stop the current search or wait for it to finish before hosting or connecting.";
const CONNECT_LOCKED: &str = "Stop the current search or wait for it to finish before connecting.";

pub(super) struct Setup {
    host_group: adw::PreferencesGroup,
    bind_host: adw::EntryRow,
    connect_group: adw::PreferencesGroup,
    link: adw::PasswordEntryRow,
    error: gtk::Label,
}

impl Setup {
    pub(super) fn new(page: &adw::PreferencesPage, monitor: &Rc<Monitor>) -> Self {
        let host_group = adw::PreferencesGroup::builder()
            .title("Host on This Computer")
            .description(HOST_DESCRIPTION)
            .build();
        let bind_host = adw::EntryRow::builder()
            .title("Bind IPv4")
            .text(DEFAULT_HOST)
            .build();
        let port = adw::EntryRow::builder()
            .title("Port")
            .text(DEFAULT_PORT.to_string())
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let name = adw::EntryRow::builder()
            .title("Host name (optional)")
            .build();
        let error = note("");
        error.add_css_class("error");
        error.set_visible(false);
        let start_hosting = button("Start Hosting", "suggested-action");
        let options = adw::ExpanderRow::builder()
            .title("Network Settings")
            .subtitle("All LAN and Tailnet interfaces · Port 46003")
            .build();
        options.add_prefix(&gtk::Image::from_icon_name("network-wired-symbolic"));
        options.add_row(&bind_host);
        options.add_row(&port);
        options.add_row(
            &adw::ActionRow::builder()
                .title("Use 0.0.0.0 or leave the address blank to listen on all local interfaces.")
                .css_classes(["caption", "dim-label"])
                .build(),
        );
        wire_network_summary(&options, &bind_host, &port);
        bind_host.connect_changed(glib::clone!(
            #[weak]
            host_group,
            move |row| {
                if host_group.is_sensitive() {
                    host_group.set_description(Some(host_description(row)));
                }
            }
        ));
        host_group.add(&name);
        host_group.add(&options);
        host_group.add(&error);
        host_group.add(&start_hosting);
        page.add(&host_group);

        wire_host_form(&bind_host, &port, &name, &start_hosting, monitor);

        let connect_group = adw::PreferencesGroup::builder()
            .title("External Host")
            .description(CONNECT_DESCRIPTION)
            .build();
        let link = adw::PasswordEntryRow::builder()
            .title("Private controller link")
            .enable_undo(false)
            .build();
        link.add_suffix(&paste_button(&link));
        let connect = gtk::Button::builder()
            .label("Connect")
            .valign(gtk::Align::Center)
            .build();
        connect_group.set_header_suffix(Some(&connect));
        connect_group.add(&link);
        let destination = note("");
        connect_group.add(&destination);
        connect_group.add(&note(
            "Only use a trusted network. Keep your controller link private.",
        ));
        preview(&link, &destination, &connect);
        link.connect_entry_activated(glib::clone!(
            #[weak]
            connect,
            move |_| {
                if connect.is_sensitive() {
                    connect.emit_clicked();
                }
            }
        ));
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
            bind_host,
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
                host_description(&self.bind_host)
            }));
            self.connect_group.set_description(Some(if running {
                CONNECT_LOCKED
            } else {
                CONNECT_DESCRIPTION
            }));
        }
    }
}

fn host_description(host: &adw::EntryRow) -> &'static str {
    if normalize_host(&host.text())
        .parse::<Ipv4Addr>()
        .is_ok_and(|ip| ip.is_loopback())
    {
        "Only this computer can connect. Use a LAN or Tailnet address to invite helpers."
    } else {
        HOST_DESCRIPTION
    }
}

fn wire_host_form(
    bind_host: &adw::EntryRow,
    port: &adw::EntryRow,
    name: &adw::EntryRow,
    start_hosting: &gtk::Button,
    monitor: &Rc<Monitor>,
) {
    let update_host_ready = {
        let port = port.downgrade();
        let name = name.downgrade();
        let start_hosting = start_hosting.downgrade();
        move || {
            let (Some(port), Some(name), Some(start_hosting)) =
                (port.upgrade(), name.upgrade(), start_hosting.upgrade())
            else {
                return;
            };
            let text = name.text();
            let trimmed = text.trim();
            let name_ok = trimmed.is_empty() || valid_name(trimmed);
            if name_ok {
                name.remove_css_class("error");
                name.set_title("Host name (optional)");
            } else {
                name.add_css_class("error");
                name.set_title("Choose 1–40 characters. Emoji may count twice.");
            }
            start_hosting.set_sensitive(parse_port(&port.text()).is_some() && name_ok);
        }
    };
    update_host_ready();
    port.connect_changed({
        let update_host_ready = update_host_ready.clone();
        move |_| update_host_ready()
    });
    name.connect_changed(move |_| update_host_ready());
    start_hosting.connect_clicked(glib::clone!(
        #[weak]
        monitor,
        #[weak]
        bind_host,
        #[weak]
        port,
        #[weak]
        name,
        move |_| {
            let raw_host = bind_host.text();
            let host = normalize_host(&raw_host);
            let raw_name = name.text();
            let trimmed_name = raw_name.trim();
            let host_name = (!trimmed_name.is_empty()).then_some(trimmed_name);
            if let Some(port) = parse_port(&port.text())
                && host_name.is_none_or(valid_name)
            {
                monitor.send(Request::Host {
                    host,
                    port,
                    name: host_name,
                });
            }
        }
    ));
}

fn wire_network_summary(options: &adw::ExpanderRow, host: &adw::EntryRow, port: &adw::EntryRow) {
    options.set_use_markup(false);
    let update = glib::clone!(
        #[weak]
        options,
        #[weak]
        host,
        #[weak]
        port,
        move |_: &adw::EntryRow| {
            let address = host.text();
            let address = match normalize_host(&address) {
                DEFAULT_HOST => "All LAN and Tailnet interfaces",
                other => other,
            };
            if let Some(value) = parse_port(&port.text()) {
                options.set_subtitle(&format!("{address} · Port {value}"));
                port.remove_css_class("error");
            } else {
                options.set_subtitle("Enter a port from 1 to 65535");
                port.add_css_class("error");
            }
        }
    );
    host.connect_changed(update.clone());
    port.connect_changed(update);
}
