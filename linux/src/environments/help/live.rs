// SPDX-License-Identifier: GPL-3.0-or-later

//! Live helper status group shown while connected to a controller.

use adw::prelude::*;

use super::super::helper::Snapshot;
use super::super::{button, speed, ui::counters};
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
            .title("Helping a Device")
            .description("The controller assigns work. Closing this panel stops helping.")
            .visible(false)
            .build();
        let device = adw::ActionRow::builder().use_markup(false).build();
        let workers = adw::ActionRow::builder().title("Workers").build();
        group.add(&device);
        group.add(&workers);
        device.add_prefix(&gtk::Image::from_icon_name("computer-symbolic"));
        workers.add_prefix(&gtk::Image::from_icon_name("system-run-symbolic"));
        let (strip, [speed, tested, matches]) = counters();
        group.add(&strip);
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
