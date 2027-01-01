// SPDX-License-Identifier: GPL-3.0-or-later

//! Top-level Community view for lending CPU to public or shared searches.

mod guild_widgets;
mod listings;
mod share;
mod widgets;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use shpd_seedfinder_cluster::{GuildSnapshot, Snapshot, join, leave, status};

use super::guild::{self, GuildState};
use super::helper::valid_name;
use super::lobby::{self, PublicSearchListing};
use crate::results_pane::ResultsPane;
use guild_widgets::{GuildInvite, GuildLive};
use listings::Lobby;
use share::{ShareWidgets, build_share};
use widgets::{LiveStatus, SettingsWidgets, build_settings};

pub(super) fn view(results: Weak<ResultsPane>) -> gtk::Widget {
    let error_banner = adw::Banner::builder()
        .button_label("Retry")
        .use_markup(false)
        .build();
    let page = adw::PreferencesPage::new();
    let lobby = Lobby::new(&page);
    let invite = GuildInvite::new(&page);
    let guild_live = GuildLive::new(&page);
    let (live, stop_button) = LiveStatus::new(&page);
    let share = build_share(&page);
    let settings = build_settings(&page);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&error_banner);
    toolbar.set_content(Some(&page));

    let panel = Rc::new(CommunityPanel {
        origin: lobby::origin(),
        results,
        error_banner,
        lobby,
        invite,
        guild_live,
        live,
        settings,
        share,
        listings: RefCell::new(Vec::new()),
        listing_rows: RefCell::new(Vec::new()),
        active_title: RefCell::new(None),
        loading: Cell::new(false),
        helping: Cell::new(false),
    });

    panel.wire(&stop_button, &toolbar);
    panel.apply_snapshot(&status(), &guild::status());
    panel.render_listings();

    toolbar.upcast()
}

struct CommunityPanel {
    origin: String,
    results: Weak<ResultsPane>,
    error_banner: adw::Banner,
    lobby: Lobby,
    invite: GuildInvite,
    guild_live: GuildLive,
    live: LiveStatus,
    settings: SettingsWidgets,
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
        self.lobby.refresh_button.connect_clicked({
            let refresh = refresh.clone();
            move |_| refresh()
        });
        self.error_banner.connect_button_clicked(move |_| refresh());
        self.lobby.auto_join_button.connect_clicked(glib::clone!(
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
                panel.apply_snapshot(&leave(), &guild::status());
            }
        ));
        self.invite.start.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| {
                if panel.results.upgrade().is_some_and(|r| r.is_running()) {
                    let err = &panel.invite.error;
                    err.set_label("Stop the current search before volunteering.");
                    err.set_visible(true);
                } else if let Some(snap) = panel.invite.volunteer(&panel.origin) {
                    panel.apply_snapshot(&status(), &snap);
                }
            }
        ));
        self.guild_live.stop.connect_clicked(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            move |_| panel.apply_snapshot(&status(), &guild::stop())
        ));

        // The toolbar owns the panel. The widgets and async callbacks above
        // refer to it weakly, so it would otherwise drop before the first reply.
        root.connect_map({
            let panel = Rc::clone(self);
            move |_| {
                if !panel.helping.get() {
                    panel.refresh_lobby();
                }
            }
        });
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
                panel.apply_snapshot(&status(), &guild::status());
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
        if self.loading.replace(true) {
            return;
        }
        self.lobby.refresh_button.set_sensitive(false);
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
            panel.lobby.refresh_button.set_sensitive(true);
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
        if self.share.join_button.is_sensitive() && !link.trim().is_empty() {
            self.start_helping(link.trim(), None, true);
        }
    }

    fn start_helping(self: &Rc<Self>, link: &str, title: Option<String>, clear_entry: bool) {
        let name = self.settings.name_row.text();
        if !valid_name(&name) {
            self.show_helper_error(Some(
                "Choose a device name of 1–40 characters. Emoji may count twice.",
            ));
            self.settings.expander.set_expanded(true);
            self.settings.name_row.grab_focus();
            return;
        }
        self.settings.cpu_row.update();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let capacity = self.settings.cpu_row.value().round().max(1.0) as usize;
        self.active_title.replace(title);
        let snap = join(link, name.trim(), capacity);
        if clear_entry && !matches!(snap.state, "idle" | "error") {
            self.share.entry.set_text("");
        }
        self.apply_snapshot(&snap, &guild::status());
    }

    fn apply_snapshot(self: &Rc<Self>, snap: &Snapshot, pool: &GuildSnapshot) {
        let volunteering = GuildState::parse(pool.state).is_active();
        let helping = !volunteering && !matches!(snap.state, "idle" | "error");
        let busy = helping || volunteering;
        let changed = self.helping.replace(busy) != busy;
        self.invite
            .update(pool, !busy, self.guild_live.group.get_visible());
        if volunteering {
            self.guild_live.update(pool);
        }
        self.guild_live.group.set_visible(volunteering);
        self.live.group.set_visible(helping);
        self.error_banner.set_visible(!busy);
        self.lobby.group.set_visible(!busy);
        self.share.group.set_visible(!busy);
        self.settings.group.set_visible(!busy);
        self.settings.group.set_sensitive(!busy);
        if busy {
            self.share.invite.set_expanded(false);
        }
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

    fn show_helper_error(&self, message: Option<&str>) {
        self.lobby
            .helper_error
            .set_label(message.unwrap_or_default());
        self.lobby.helper_error.set_visible(message.is_some());
    }

    fn update_join_sensitivity(&self) {
        self.share.update(self.helping.get());
    }
}
