// SPDX-License-Identifier: GPL-3.0-or-later

//! Live helper status group shown while connected to a controller.

use adw::prelude::*;

use super::super::helper::Snapshot;
use super::super::{button, speed};
use crate::format::group_digits;

pub(super) struct LiveGroup {
    group: adw::PreferencesGroup,
    pub(super) device: adw::ActionRow,
    pub(super) workers: adw::ActionRow,
    pub(super) tested: gtk::Label,
    pub(super) matches: gtk::Label,
    pub(super) speed: gtk::Label,
    stop: gtk::Button,
}

impl LiveGroup {
    pub(super) fn new(page: &adw::PreferencesPage) -> Self {
        let group = adw::PreferencesGroup::builder()
            .description("The controller assigns work. Closing this panel stops helping.")
            .visible(false)
            .build();
        let device = adw::ActionRow::builder().use_markup(false).build();
        let workers = adw::ActionRow::builder().title("Workers").build();
        group.add(&device);
        group.add(&workers);
        let tested = metric(&group, "Seeds tested");
        let matches = metric(&group, "Matches");
        let speed = metric(&group, "Seeds per second");
        let stop = button("Stop Helping", "destructive-action");
        group.add(&stop);
        page.add(&group);
        Self {
            group,
            device,
            workers,
            tested,
            matches,
            speed,
            stop,
        }
    }

    pub(super) fn connect_stop(&self, on_stop: impl Fn() + 'static) {
        self.stop.connect_clicked(move |_| on_stop());
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.group.set_visible(visible);
    }

    pub(super) fn get_visible(&self) -> bool {
        self.group.get_visible()
    }

    pub(super) fn update(&self, view: &Snapshot) {
        self.group.set_visible(true);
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
