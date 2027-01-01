// SPDX-License-Identifier: GPL-3.0-or-later

mod discovered;
mod live;
#[cfg(test)]
#[path = "help_tests.rs"]
pub(super) mod tests;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gio, glib};
use shpd_seedfinder_session::available_workers;

use super::helper::{self, DiscoveredHost, Request, Snapshot, valid_name};
use super::{button, note};
use discovered::DiscoveredGroup;
use live::LiveGroup;

type CommandFn = Box<dyn Fn(Request<'_>) -> serde_json::Result<Snapshot>>;
type DiscoverFn = Arc<dyn Fn() -> serde_json::Result<Vec<DiscoveredHost>> + Send + Sync>;

pub(super) struct Panel {
    role: adw::ToggleGroup,
    command: CommandFn,
    discover_fn: DiscoverFn,
    discovery_gen: Cell<u64>,
    discovered: DiscoveredGroup,
    form: adw::PreferencesGroup,
    address: adw::EntryRow,
    name: adw::EntryRow,
    cpu: adw::SpinRow,
    message: gtk::Label,
    live: LiveGroup,
}

impl Panel {
    pub(super) fn new(page: &adw::PreferencesPage, role: &adw::ToggleGroup) -> Rc<Self> {
        Self::with_backend(page, role, helper::send, Arc::new(helper::discover))
    }

    fn with_backend(
        page: &adw::PreferencesPage,
        role: &adw::ToggleGroup,
        command: impl Fn(Request<'_>) -> serde_json::Result<Snapshot> + 'static,
        discover_fn: DiscoverFn,
    ) -> Rc<Self> {
        let discovered = DiscoveredGroup::new(page);
        let form = adw::PreferencesGroup::builder()
            .title("Join by Address")
            .description("Closing this panel stops helping.")
            .visible(false)
            .build();
        let name = adw::EntryRow::builder()
            .title("Device name")
            .text("Linux PC")
            .build();
        let max = u16::try_from(available_workers().min(1024)).unwrap();
        let cpu = adw::SpinRow::with_range(1.0, f64::from(max), 1.0);
        cpu.set_title("CPU limit");
        cpu.set_subtitle(&format!("Up to {max} workers on this computer"));
        cpu.set_value(1.0);
        cpu.set_sensitive(max > 1);
        let address = adw::EntryRow::builder().title("Host address").build();
        address.add_suffix(&super::ui::paste_button(&address));
        form.add(&name);
        form.add(&cpu);
        form.add(&address);
        address.set_tooltip_text(Some("For example, 192.168.1.20:46003"));
        let message = note("");
        message.add_css_class("error");
        message.set_visible(false);
        form.add(&message);
        let join = button("Join cluster", "suggested-action");
        join.set_sensitive(false);
        form.add(&join);
        page.add(&form);

        let live = LiveGroup::new(page);
        address.connect_changed(glib::clone!(
            #[weak]
            join,
            move |entry| join.set_sensitive(!entry.text().trim().is_empty())
        ));
        let panel = Rc::new(Self {
            role: role.clone(),
            command: Box::new(command),
            discover_fn,
            discovery_gen: Cell::new(0),
            discovered,
            form,
            address,
            name,
            cpu,
            message,
            live,
        });
        let weak = Rc::downgrade(&panel);
        panel.discovered.connect_refresh(move || {
            if let Some(panel) = weak.upgrade() {
                panel.start_discover();
            }
        });
        let weak = Rc::downgrade(&panel);
        panel.live.connect_stop(move || {
            if let Some(panel) = weak.upgrade() {
                panel.refresh(Request::Leave);
            }
        });
        join.connect_clicked(glib::clone!(
            #[weak]
            panel,
            move |_| panel.join_manual()
        ));
        panel.address.connect_entry_activated(glib::clone!(
            #[weak]
            panel,
            move |_| panel.join_manual()
        ));
        panel
    }

    pub(super) fn select(self: &Rc<Self>, selected: bool) {
        if selected {
            self.refresh(Request::Status);
            if self.form.get_visible() {
                self.start_discover();
            }
        } else {
            self.cancel_discovery();
            let _ = (self.command)(Request::Leave);
            self.discovered.set_visible(false);
            self.form.set_visible(false);
            self.live.set_visible(false);
        }
    }

    pub(super) fn poll(&self) {
        if self.live.get_visible() {
            self.refresh(Request::Status);
        }
    }

    pub(super) fn close(&self) {
        self.cancel_discovery();
        if self.role.active() == 1 {
            let _ = (self.command)(Request::Leave);
        }
    }

    fn cancel_discovery(&self) {
        self.discovery_gen
            .set(self.discovery_gen.get().wrapping_add(1));
        self.discovered.set_discovering(false);
    }

    fn start_discover(self: &Rc<Self>) {
        if self.discovered.is_discovering() {
            return;
        }
        let generation = self.discovery_gen.get().wrapping_add(1);
        self.discovery_gen.set(generation);
        self.discovered.set_discovering(true);
        let discover_fn = Arc::clone(&self.discover_fn);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let hosts = gio::spawn_blocking(move || discover_fn())
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            let Some(panel) = weak.upgrade() else {
                return;
            };
            if panel.discovery_gen.get() != generation {
                return;
            }
            panel.apply_discovered(hosts);
        });
    }

    fn apply_discovered(self: &Rc<Self>, hosts: Vec<DiscoveredHost>) {
        let weak = Rc::downgrade(self);
        self.discovered.set_hosts(hosts, move |origin| {
            if let Some(panel) = weak.upgrade() {
                panel.join_address(origin);
            }
        });
    }

    fn join_manual(&self) {
        let address = self.address.text();
        self.join_address(&address);
    }

    fn join_address(&self, address: &str) {
        if super::guild::active() {
            self.show_form(Some(
                "Stop volunteering for Seed Guild before joining a cluster.",
            ));
            return;
        }
        let name = self.name.text();
        if !valid_name(&name) {
            self.show_form(Some(
                "Choose a device name of 1–40 characters. Emoji may count twice.",
            ));
            self.name.grab_focus();
            return;
        }
        let address = address.trim();
        if address.is_empty() {
            self.show_form(Some(
                "Enter a LAN or Tailnet host address (for example 192.168.1.20:46003).",
            ));
            self.address.grab_focus();
            return;
        }
        self.cpu.update();
        // SpinRow bounds the value to the machine's limit, at most 1024.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let capacity = self.cpu.value().round() as u16;
        self.refresh(Request::Join {
            address,
            name: name.trim(),
            capacity,
        });
    }

    fn show_form(&self, error: Option<&str>) {
        self.role.set_sensitive(true);
        self.live.set_visible(false);
        self.discovered.set_visible(true);
        self.form.set_visible(true);
        self.message.set_label(error.unwrap_or_default());
        self.message.set_visible(error.is_some());
    }

    fn refresh(&self, request: Request<'_>) {
        match (self.command)(request) {
            Ok(view) if view.state.can_join() => self.show_form(view.error.as_deref()),
            Ok(view) => self.show_live(&view),
            Err(_) => {
                // Don't leave workers running if the UI can't track them.
                let _ = (self.command)(Request::Leave);
                self.show_form(Some("Could not read helper status. Helping has stopped."));
            }
        }
    }

    fn show_live(&self, view: &Snapshot) {
        self.cancel_discovery();
        self.role.set_sensitive(false);
        self.discovered.set_visible(false);
        self.form.set_visible(false);
        self.live.update(view);
    }
}
