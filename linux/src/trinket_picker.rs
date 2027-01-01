// SPDX-License-Identifier: GPL-3.0-or-later

//! The seed header and expanded map share the same four named choices.

use adw::prelude::*;
use shpd_seedfinder_core::catalog::{ItemId, item};
use shpd_seedfinder_core::seed::DungeonSeed;
use shpd_seedfinder_core::trinkets::trinket_order;

pub fn picker(
    seed: DungeonSeed,
    selected: Option<ItemId>,
    apply: impl Fn(Option<ItemId>) + 'static,
) -> gtk::DropDown {
    let order = trinket_order(seed);
    let choices = [
        None,
        Some(order[0]),
        Some(order[1]),
        Some(order[2]),
        Some(order[3]),
    ];
    let names = choices.map(|id| id.map_or("No trinket", |id| item(id).name));
    let picker = gtk::DropDown::from_strings(&names);
    picker.update_property(&[gtk::accessible::Property::Label("Trinket")]);
    picker.set_tooltip_text(Some("Choose a starting trinket at +3"));
    if let Some(index) = choices.iter().position(|&id| id == selected) {
        picker.set_selected(u32::try_from(index).expect("five trinket options"));
    }
    picker.connect_selected_notify(move |picker| {
        if let Some(&id) = choices.get(picker.selected() as usize) {
            apply(id);
        }
    });
    picker
}
