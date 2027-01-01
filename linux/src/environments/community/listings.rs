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
    pub invite: gtk::ToggleButton,
    pub helper_error: gtk::Label,
    empty: gtk::Box,
    title: gtk::Label,
    description: gtk::Label,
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
        let empty = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["card"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        let scene = gtk::Picture::for_resource("/dev/seedseeker/SeedSeeker/campfire.svg");
        scene.set_content_fit(gtk::ContentFit::Cover);
        scene.set_can_shrink(true);
        empty.append(&scene);
        let title = gtk::Label::builder()
            .margin_top(22)
            .css_classes(["title-1"])
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        let description = gtk::Label::builder()
            .margin_top(8)
            .margin_start(18)
            .margin_end(18)
            .margin_bottom(24)
            .max_width_chars(46)
            .wrap(true)
            .justify(gtk::Justification::Center)
            .halign(gtk::Align::Center)
            .build();
        empty.append(&title);
        empty.append(&description);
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

        let actions = adw::WrapBox::builder()
            .align(0.5)
            .child_spacing(12)
            .line_spacing(8)
            .margin_top(18)
            .build();
        let host = gtk::Button::builder()
            .label("Host a Search")
            .action_name("app.environments")
            .css_classes(["pill"])
            .tooltip_text("Open Environments to host on this computer")
            .build();
        let invite = gtk::ToggleButton::builder()
            .label("Join by Link")
            .css_classes(["pill", "suggested-action"])
            .build();
        actions.append(&host);
        actions.append(&invite);
        group.add(&actions);
        let helper_error = super::super::ui::note("");
        helper_error.add_css_class("error");
        helper_error.set_visible(false);
        group.add(&helper_error);
        page.add(&group);
        Self {
            group,
            refresh_button,
            auto_join_button,
            invite,
            helper_error,
            empty,
            title,
            description,
            auto_join_label,
        }
    }

    fn show_empty(&self, failed: bool) {
        if failed {
            self.title.set_label("Lobby unavailable");
            self.description.set_label(
                "Retry when you’re online. You can still host on this network or join a nearby device by address.",
            );
        } else {
            self.title.set_label("No public searches");
            self.description.set_label(
                "When a player needs a hand, their search will appear here. You can also host on your network or join a friend.",
            );
        }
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
        self.lobby.group.set_description(
            available
                .then_some("Lend spare CPU time to a player’s search. You can stop at any time."),
        );
        self.lobby.auto_join_button.set_visible(available);
        if let Some(first) = listings.first() {
            self.lobby
                .auto_join_label
                .set_label(&format!("Help now · {}", first.title));
            self.lobby.invite.remove_css_class("suggested-action");
        } else {
            self.lobby.invite.add_css_class("suggested-action");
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
