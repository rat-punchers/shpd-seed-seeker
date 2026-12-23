// SPDX-License-Identifier: GPL-3.0-or-later

//! The GPU acceleration row of the Performance group.

use std::cell::RefCell;

use adw::prelude::*;

use super::setting::{self, GpuSetting, RowView, Switch};

pub struct GpuRow {
    pub row: adw::SwitchRow,
    pub retry: gtk::Button,
    pub setting: RefCell<GpuSetting>,
}

impl GpuRow {
    pub fn new() -> Self {
        // The subtitle can carry the name a driver gives its device, which is
        // text and not markup.
        let row = adw::SwitchRow::builder()
            .use_markup(false)
            .title(setting::TITLE)
            .build();
        let retry = gtk::Button::builder()
            .label(setting::TRY_AGAIN)
            .css_classes(["flat"])
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        row.add_suffix(&retry);
        // Ahead of the switch, which keeps its place at the end of the row
        // when the button comes and goes.
        if let Some(suffixes) = retry.parent().and_downcast::<gtk::Box>() {
            suffixes.reorder_child_after(&retry, None::<&gtk::Widget>);
        }
        Self {
            row,
            retry,
            setting: RefCell::new(GpuSetting::new()),
        }
    }

    /// Copies the setting onto the row and returns what it shows, so its
    /// group can follow. The caller keeps the switch from echoing this back
    /// as the user's own change.
    pub fn render(&self) -> RowView {
        let view = self.setting.borrow().view();
        self.row.set_visible(view.switch != Switch::Hidden);
        self.row.set_sensitive(view.switch != Switch::Unavailable);
        self.row.set_active(view.switch == Switch::On);
        self.row.set_subtitle(&view.subtitle);
        self.retry.set_visible(view.can_retry);
        view
    }
}
