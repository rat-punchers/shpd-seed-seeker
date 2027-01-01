// SPDX-License-Identifier: GPL-3.0-or-later

//! Separate world-changing challenges from the rules that only affect play.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use shpd_seedfinder_core::challenges::Challenges;

use crate::state::{ALL_CHALLENGES, AppState};

pub fn present(
    parent: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    on_changed: &Rc<dyn Fn()>,
) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Challenges")
        .content_width(480)
        .content_height(710)
        .search_enabled(false)
        .build();
    let page = adw::PreferencesPage::new();
    let reset = gtk::Button::builder()
        .label("Clear All")
        .css_classes(["flat"])
        .build();
    let generation = adw::PreferencesGroup::builder()
        .title("Dungeon Layout")
        .description("These can change the items and rooms in a seed.")
        .header_suffix(&reset)
        .build();
    let rules = adw::PreferencesGroup::builder()
        .title("Gameplay Rules")
        .description("Included in your search without changing seed contents.")
        .build();
    page.add(&generation);
    page.add(&rules);
    let resetting = Rc::new(Cell::new(false));
    let mut switches = Vec::new();
    reset.set_sensitive(state.borrow().challenges != Challenges::NONE);
    for info in ALL_CHALLENGES {
        let row = adw::SwitchRow::builder()
            .title(info.label)
            .active(state.borrow().challenges.contains(info.challenge))
            .build();
        if info.challenge.changes_level_generation() {
            generation.add(&row);
        } else {
            rules.add(&row);
        }
        let state = Rc::clone(state);
        let on_changed = Rc::clone(on_changed);
        let resetting = Rc::clone(&resetting);
        let weak = reset.downgrade();
        row.connect_active_notify(move |row| {
            if resetting.get() {
                return;
            }
            {
                let mut state = state.borrow_mut();
                let bits = if row.is_active() {
                    state.challenges.bits() | info.challenge.bits()
                } else {
                    state.challenges.bits() & !info.challenge.bits()
                };
                state.challenges = Challenges::new(bits).unwrap_or(Challenges::NONE);
                if let Some(reset) = weak.upgrade() {
                    reset.set_sensitive(state.challenges != Challenges::NONE);
                }
            }
            on_changed();
        });
        switches.push(row);
    }
    let state = Rc::clone(state);
    let on_changed = Rc::clone(on_changed);
    reset.connect_clicked(move |reset| {
        resetting.set(true);
        for row in &switches {
            row.set_active(false);
        }
        resetting.set(false);
        state.borrow_mut().challenges = Challenges::NONE;
        on_changed();
        reset.set_sensitive(false);
    });
    dialog.add(&page);
    dialog.present(Some(parent));
}
