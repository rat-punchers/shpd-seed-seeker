// SPDX-License-Identifier: GPL-3.0-or-later

//! Nearby controllers discovered over LAN broadcast and Tailnet.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use super::super::helper::{DiscoveredHost, discovered_subtitle};

pub(super) struct DiscoveredGroup {
    intro: adw::PreferencesGroup,
    group: adw::PreferencesGroup,
    refresh: gtk::Button,
    rows: RefCell<Vec<adw::ActionRow>>,
    hosts: RefCell<Vec<DiscoveredHost>>,
    discovering: Cell<bool>,
}

impl DiscoveredGroup {
    pub(super) fn new(page: &adw::PreferencesPage) -> Self {
        let intro = adw::PreferencesGroup::builder().visible(false).build();
        intro.add(&super::super::ui::intro(
            "computer-symbolic",
            "Lend CPU Time",
            "Choose a trusted controller on your LAN or Tailnet.",
        ));
        page.add(&intro);
        let refresh = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Refresh Nearby Controllers")
            .css_classes(["flat"])
            .build();
        let group = adw::PreferencesGroup::builder()
            .title("Nearby controllers")
            .header_suffix(&refresh)
            .visible(false)
            .build();
        page.add(&group);
        let section = Self {
            intro,
            group,
            refresh,
            rows: RefCell::default(),
            hosts: RefCell::default(),
            discovering: Cell::new(false),
        };
        section.update_description();
        section
    }

    pub(super) fn connect_refresh(&self, on_refresh: impl Fn() + 'static) {
        self.refresh.connect_clicked(move |_| on_refresh());
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.intro.set_visible(visible);
        self.group.set_visible(visible);
    }

    #[cfg(test)]
    pub(super) fn get_visible(&self) -> bool {
        self.group.get_visible()
    }

    pub(super) fn is_discovering(&self) -> bool {
        self.discovering.get()
    }

    pub(super) fn set_discovering(&self, discovering: bool) {
        self.discovering.set(discovering);
        self.refresh.set_sensitive(!discovering);
        self.update_description();
    }

    pub(super) fn set_hosts(&self, hosts: Vec<DiscoveredHost>, on_join: impl Fn(&str) + 'static) {
        self.discovering.set(false);
        self.refresh.set_sensitive(true);
        for row in self.rows.borrow_mut().drain(..) {
            self.group.remove(&row);
        }
        let on_join: Rc<dyn Fn(&str)> = Rc::new(on_join);
        let mut rows = Vec::with_capacity(hosts.len());
        for host in &hosts {
            let row = adw::ActionRow::builder()
                .title(&host.name)
                .subtitle(discovered_subtitle(host))
                .use_markup(false)
                .build();
            row.add_prefix(&gtk::Image::from_icon_name("network-server-symbolic"));
            if host.compatible {
                let join = gtk::Button::builder()
                    .label("Join")
                    .css_classes(["suggested-action"])
                    .valign(gtk::Align::Center)
                    .build();
                let origin = host.origin.clone();
                let on_join = Rc::clone(&on_join);
                join.connect_clicked(move |_| on_join(&origin));
                row.add_suffix(&join);
            } else {
                let incompatible = gtk::Label::builder()
                    .label("Incompatible")
                    .css_classes(["dim-label"])
                    .valign(gtk::Align::Center)
                    .sensitive(false)
                    .build();
                row.add_suffix(&incompatible);
            }
            self.group.add(&row);
            rows.push(row);
        }
        self.hosts.replace(hosts);
        self.rows.replace(rows);
        self.update_description();
    }

    fn update_description(&self) {
        let empty = self.hosts.borrow().is_empty();
        let discovering = self.discovering.get();
        let text = match (empty, discovering) {
            (true, true) => "Searching LAN and Tailnet for open Seed Seeker clusters…",
            (true, false) => "No controllers found. Refresh or enter an address below.",
            (false, true) => "Refreshing nearby controllers…",
            (false, false) => "Choose Join to start helping with the CPU limit below.",
        };
        self.group.set_description(Some(text));
    }
}
