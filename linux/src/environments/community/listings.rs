// SPDX-License-Identifier: GPL-3.0-or-later

//! Keep the lobby useful while no one is looking for help or the service is offline.

use adw::prelude::*;
use gtk::glib;
use std::rc::Rc;

use super::CommunityPanel;
use super::widgets::{listing_row, loading_row};

pub(super) struct Lobby {
    pub group: adw::PreferencesGroup,
    pub refresh_button: gtk::Button,
    pub auto_join_button: gtk::Button,
    pub helper_error: gtk::Label,
    empty: adw::ActionRow,
    auto_join_label: gtk::Label,
}

impl Lobby {
    pub(super) fn new(page: &adw::PreferencesPage) -> Self {
        let refresh_button = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .css_classes(["flat"])
            .tooltip_text("Refresh Public Searches")
            .build();
        let group = adw::PreferencesGroup::builder()
            .title("Public Searches")
            .header_suffix(&refresh_button)
            .build();
        let empty = adw::ActionRow::builder()
            .title("No public searches")
            .activatable_widget(&refresh_button)
            .build();
        group.add(&empty);
        let auto_join_label = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(36)
            .build();
        let auto_join_button = gtk::Button::builder()
            .child(&auto_join_label)
            .css_classes(["pill", "suggested-action"])
            .halign(gtk::Align::Center)
            .margin_top(12)
            .visible(false)
            .build();
        group.add(&auto_join_button);

        let helper_error = super::super::ui::note("");
        helper_error.add_css_class("error");
        helper_error.set_visible(false);
        group.add(&helper_error);
        page.add(&group);
        Self {
            group,
            refresh_button,
            auto_join_button,
            helper_error,
            empty,
            auto_join_label,
        }
    }

    fn show_empty(&self, failed: bool) {
        self.empty.set_title(if failed {
            "Public searches unavailable"
        } else {
            "No public searches"
        });
        self.empty.set_subtitle(if failed {
            "You can still host or join a private search."
        } else {
            "Refresh to check for players who need help."
        });
    }
}

impl CommunityPanel {
    pub(super) fn render_listings(self: &Rc<Self>) {
        for row in self.listing_rows.borrow_mut().drain(..) {
            self.lobby.group.remove(&row);
        }
        let listings = self.listings.borrow().clone();
        let helping = self.helping.get();
        let available = !listings.is_empty();
        self.lobby.auto_join_button.set_visible(available);
        if let Some(first) = listings.first() {
            self.lobby
                .auto_join_label
                .set_label(&format!("Help now · {}", first.title));
        }

        let mut rows = Vec::new();
        self.lobby
            .empty
            .set_visible(!available && !self.loading.get());
        if self.loading.get() && !available {
            rows.push(loading_row());
        } else if !available {
            self.lobby.show_empty(self.error_banner.is_revealed());
        } else {
            for listing in listings {
                let row = listing_row(
                    listing,
                    !helping,
                    glib::clone!(
                        #[weak(rename_to = panel)]
                        self,
                        move |item| panel.join_listing(item)
                    ),
                );
                rows.push(row);
            }
        }
        for row in &rows {
            self.lobby.group.add(row);
        }
        self.listing_rows.replace(rows);
    }
}
