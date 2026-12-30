// SPDX-License-Identifier: GPL-3.0-or-later

//! Top-level Community view for lending CPU to public or shared searches.

mod widgets;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use shpd_seedfinder_cluster::{Snapshot, join, leave, status};

use super::helper::valid_name;
use super::lobby::{self, PublicSearchListing};
use widgets::{
    IntroWidgets, LiveStatus, SettingsWidgets, ShareWidgets, build_intro, build_settings,
    build_share, empty_row, listing_row, loading_row,
};

pub(super) fn view() -> gtk::Widget {
    let error_banner = adw::Banner::builder()
        .button_label("Retry")
        .use_markup(false)
        .build();
    let page = adw::PreferencesPage::new();
    let intro = build_intro(&page);
    let (live, stop_button) = LiveStatus::new(&page);
    let settings = build_settings(&page);
    let searches_group = adw::PreferencesGroup::builder()
        .title("Active public searches")
        .build();
    page.add(&searches_group);
    let share = build_share(&page);
    page.add(&super::sidebar_group());

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&error_banner);
    toolbar.set_content(Some(&page));

    let panel = Rc::new(CommunityPanel {
        origin: lobby::origin(),
        error_banner,
        intro,
        live,
        settings,
        searches_group,
        share,
        listings: RefCell::new(Vec::new()),
        listing_rows: RefCell::new(Vec::new()),
        active_title: RefCell::new(None),
        loading: Cell::new(true),
        helping: Cell::new(false),
    });

    panel.wire(&stop_button, &toolbar);
    panel.apply_snapshot(&status());
    panel.render_listings();
    panel.refresh_lobby();
    toolbar.upcast()
}

struct CommunityPanel {
    origin: String,
    error_banner: adw::Banner,
    intro: IntroWidgets,
    live: LiveStatus,
    settings: SettingsWidgets,
    searches_group: adw::PreferencesGroup,
    share: ShareWidgets,
    listings: RefCell<Vec<PublicSearchListing>>,
    listing_rows: RefCell<Vec<adw::ActionRow>>,
    active_title: RefCell<Option<String>>,
    loading: Cell<bool>,
    helping: Cell<bool>,
}

impl CommunityPanel {
    fn wire(self: &Rc<Self>, stop_button: &gtk::Button, root: &adw::ToolbarView) {
        let refresh = glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move || panel.refresh_lobby()
        );
        self.intro.refresh_button.connect_clicked({
            let refresh = refresh.clone();
            move |_| refresh()
        });
        self.error_banner.connect_button_clicked(move |_| refresh());
        self.intro.auto_join_button.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                if let Some(first) = panel.listings.borrow().first().cloned() {
                    panel.join_listing(&first);
                }
            }
        ));
        self.share.entry.connect_changed(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.update_join_sensitivity()
        ));
        self.share.entry.connect_entry_activated(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.join_from_entry()
        ));
        self.share.join_button.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.join_from_entry()
        ));
        stop_button.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                panel.active_title.replace(None);
                panel.apply_snapshot(&leave());
            }
        ));

        let poll_id = Rc::new(Cell::new(None));
        poll_id.set(Some(glib::timeout_add_local(Duration::from_secs(1), {
            let panel = Rc::downgrade(self);
            let poll_id = Rc::downgrade(&poll_id);
            move || {
                let Some(panel) = panel.upgrade() else {
                    if let Some(poll_id) = poll_id.upgrade() {
                        poll_id.set(None);
                    }
                    return glib::ControlFlow::Break;
                };
                panel.apply_snapshot(&status());
                glib::ControlFlow::Continue
            }
        })));
        root.connect_destroy(move |_| {
            if let Some(id) = poll_id.take() {
                id.remove();
            }
        });
    }

    fn refresh_lobby(self: &Rc<Self>) {
        self.loading.set(true);
        self.intro.refresh_button.set_sensitive(false);
        self.error_banner.set_revealed(false);
        if self.listings.borrow().is_empty() {
            self.render_listings();
        }
        let origin = self.origin.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let fetched = gio::spawn_blocking(move || lobby::fetch(&origin)).await;
            let Some(panel) = weak.upgrade() else { return };
            panel.loading.set(false);
            panel.intro.refresh_button.set_sensitive(true);
            match fetched {
                Ok(Ok(listings)) => {
                    panel.error_banner.set_revealed(false);
                    panel.listings.replace(listings);
                }
                Ok(Err(message)) => {
                    panel.error_banner.set_title(&message);
                    panel.error_banner.set_revealed(true);
                }
                Err(_) => {
                    panel
                        .error_banner
                        .set_title("Could not load public searches.");
                    panel.error_banner.set_revealed(true);
                }
            }
            panel.render_listings();
        });
    }

    fn join_listing(self: &Rc<Self>, listing: &PublicSearchListing) {
        let link = lobby::join_link(&self.origin, listing);
        self.start_helping(&link, Some(listing.title.clone()), false);
    }

    fn join_from_entry(self: &Rc<Self>) {
        let link = self.share.entry.text();
        if !link.trim().is_empty() {
            self.start_helping(link.trim(), None, true);
        }
    }

    fn start_helping(self: &Rc<Self>, link: &str, title: Option<String>, clear_entry: bool) {
        let name = self.settings.name_row.text();
        if !valid_name(&name) {
            self.show_helper_error(Some(
                "Choose a device name of 1–40 characters. Emoji may count twice.",
            ));
            self.settings.name_row.grab_focus();
            return;
        }
        self.settings.cpu_row.update();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let capacity = self.settings.cpu_row.value().round().max(1.0) as usize;
        self.active_title.replace(title);
        let snap = join(link, name.trim(), capacity);
        if clear_entry && is_helping(snap.state) {
            self.share.entry.set_text("");
        }
        self.apply_snapshot(&snap);
    }

    fn apply_snapshot(self: &Rc<Self>, snap: &Snapshot) {
        let helping = is_helping(snap.state);
        let changed = self.helping.replace(helping) != helping;
        self.live.group.set_visible(helping);
        self.settings.name_row.set_sensitive(!helping);
        self.settings
            .cpu_row
            .set_sensitive(!helping && self.settings.max_workers > 1);
        self.share.entry.set_sensitive(!helping);
        self.update_join_sensitivity();

        if helping {
            self.show_helper_error(None);
            self.live
                .update(snap, self.active_title.borrow().as_deref());
        } else {
            self.active_title.replace(None);
            if snap.state == "error" {
                self.show_helper_error(snap.error.as_deref());
            } else if changed {
                self.show_helper_error(None);
            }
        }
        if changed {
            self.render_listings();
        }
    }

    fn render_listings(self: &Rc<Self>) {
        for row in self.listing_rows.borrow_mut().drain(..) {
            self.searches_group.remove(&row);
        }
        let listings = self.listings.borrow().clone();
        let helping = self.helping.get();
        if let Some(first) = listings.first().filter(|_| !helping) {
            self.intro
                .auto_join_label
                .set_label(&format!("Auto-join: {}", first.title));
            self.intro.auto_join_button.set_visible(true);
        } else {
            self.intro.auto_join_button.set_visible(false);
        }

        let mut rows = Vec::new();
        if self.loading.get() && listings.is_empty() {
            rows.push(loading_row());
        } else if listings.is_empty() {
            rows.push(empty_row());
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
            self.searches_group.add(row);
        }
        self.listing_rows.replace(rows);
    }

    fn show_helper_error(&self, message: Option<&str>) {
        self.intro
            .helper_error
            .set_label(message.unwrap_or_default());
        self.intro.helper_error.set_visible(message.is_some());
    }

    fn update_join_sensitivity(&self) {
        self.share
            .join_button
            .set_sensitive(!self.helping.get() && !self.share.entry.text().trim().is_empty());
    }
}

fn is_helping(state: &str) -> bool {
    !matches!(state, "idle" | "error")
}
