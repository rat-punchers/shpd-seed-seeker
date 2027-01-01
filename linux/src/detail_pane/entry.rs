// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::glib;
use gtk::prelude::*;
use shpd_seedfinder_core::seed::{DungeonSeed, format_input};

pub(super) fn connect(entry: &gtk::Entry, button: &gtk::Button) {
    let button = button.clone();
    entry.connect_changed(move |entry| {
        let raw = entry.text();
        let formatted = format_input(&raw);
        button.set_sensitive(DungeonSeed::from_scout_input(&formatted).is_ok());
        if raw.as_str() == formatted {
            return;
        }
        // GtkText is still recording the edit. Replacing its contents here
        // starts an irreversible action inside the current user action.
        let weak = entry.downgrade();
        glib::idle_add_local_once(move || {
            let Some(entry) = weak.upgrade() else {
                return;
            };
            if entry.text() != raw {
                return;
            }
            let position = usize::try_from(entry.position()).unwrap_or(0);
            let prefix: String = raw.chars().take(position).collect();
            let caret = format_input(&prefix).len();
            entry.set_text(&formatted);
            entry.set_position(i32::try_from(caret).unwrap_or(-1));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a GTK display"]
    fn pending_formatting_keeps_the_latest_edit_and_caret() {
        gtk::init().unwrap();
        let field = gtk::Entry::new();
        let button = gtk::Button::new();
        connect(&field, &button);
        let settle = || {
            let context = glib::MainContext::default();
            while context.pending() {
                context.iteration(false);
            }
        };
        field.set_text("202402");
        assert!(!button.is_sensitive());
        field.set_text("20240229");
        field.set_position(8);
        assert!(button.is_sensitive());
        settle();
        assert_eq!(field.text(), "2024-02-29");
        assert_eq!(field.position(), 10);
        field.set_text("abcdefghi");
        field.set_position(4);
        settle();
        assert_eq!(field.text(), "ABC-DEF-GHI");
        assert_eq!(field.position(), 5);
    }
}
