// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK/libadwaita widget builders for the Community tab.

use adw::prelude::*;
use gtk::pango;
use shpd_seedfinder_cluster::{MAX_WORKERS, Snapshot};
use shpd_seedfinder_session::available_workers;

use super::super::lobby::PublicSearchListing;
use super::super::ui::{button, note, speed};
use crate::format::group_digits;

pub(super) struct IntroWidgets {
    pub refresh_button: gtk::Button,
    pub auto_join_button: gtk::Button,
    pub auto_join_label: gtk::Label,
    pub helper_error: gtk::Label,
}

pub(super) struct SettingsWidgets {
    pub name_row: adw::EntryRow,
    pub cpu_row: adw::SpinRow,
    pub max_workers: u16,
}

pub(super) struct ShareWidgets {
    pub entry: adw::EntryRow,
    pub join_button: gtk::Button,
}

pub(super) struct LiveStatus {
    pub group: adw::PreferencesGroup,
    status_row: adw::ActionRow,
    workers_row: adw::ActionRow,
    rate: gtk::Label,
    tested: gtk::Label,
    matches: gtk::Label,
}

impl LiveStatus {
    pub(super) fn new(page: &adw::PreferencesPage) -> (Self, gtk::Button) {
        let group = adw::PreferencesGroup::builder()
            .title("Helping now")
            .description("The search controller assigns seed ranges automatically.")
            .visible(false)
            .build();
        let status_row = adw::ActionRow::builder().use_markup(false).build();
        let workers_row = adw::ActionRow::builder().title("Active workers").build();
        group.add(&status_row);
        group.add(&workers_row);
        let rate = metric_row(&group, "Seeds per second");
        let tested = metric_row(&group, "Seeds tested");
        let matches = metric_row(&group, "Matches");
        let stop = button("Stop Helping", "destructive-action");
        group.add(&stop);
        page.add(&group);
        let live = Self {
            group,
            status_row,
            workers_row,
            rate,
            tested,
            matches,
        };
        (live, stop)
    }

    pub(super) fn update(&self, snap: &Snapshot, active_title: Option<&str>) {
        let title = active_title
            .filter(|title| !title.is_empty())
            .unwrap_or(&snap.name);
        self.status_row.set_title(title);
        self.status_row.set_subtitle(state_label(snap.state));
        self.workers_row.set_subtitle(&format!(
            "{} active · {} assigned · {} maximum",
            snap.active, snap.workers, snap.capacity
        ));
        self.rate.set_label(&speed(snap.rate));
        self.tested.set_label(&group_digits(snap.tested));
        self.matches.set_label(&group_digits(snap.matches));
    }
}

pub(super) fn build_intro(page: &adw::PreferencesPage) -> IntroWidgets {
    let refresh_content = adw::ButtonContent::builder()
        .icon_name("view-refresh-symbolic")
        .label("Refresh")
        .build();
    let refresh_button = gtk::Button::builder()
        .child(&refresh_content)
        .css_classes(["flat"])
        .tooltip_text("Refresh public searches")
        .build();
    let group = adw::PreferencesGroup::builder()
        .title("Community Search")
        .description(
            "Volunteer spare CPU cores to help other players find rare Shattered Pixel Dungeon \
             seeds. Your computer only runs the local seed engine, and you can stop anytime.",
        )
        .header_suffix(&refresh_button)
        .build();
    let auto_join_label = gtk::Label::builder()
        .ellipsize(pango::EllipsizeMode::End)
        .max_width_chars(44)
        .build();
    let content = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .build();
    content.append(&gtk::Image::from_icon_name("system-users-symbolic"));
    content.append(&auto_join_label);
    let auto_join_button = gtk::Button::builder()
        .child(&content)
        .css_classes(["pill", "suggested-action"])
        .halign(gtk::Align::Center)
        .margin_top(12)
        .visible(false)
        .build();
    group.add(&auto_join_button);
    let helper_error = note("");
    helper_error.add_css_class("error");
    helper_error.set_visible(false);
    group.add(&helper_error);
    page.add(&group);
    IntroWidgets {
        refresh_button,
        auto_join_button,
        auto_join_label,
        helper_error,
    }
}

pub(super) fn build_settings(page: &adw::PreferencesPage) -> SettingsWidgets {
    let group = adw::PreferencesGroup::builder()
        .title("Helper settings")
        .build();
    let name_row = adw::EntryRow::builder()
        .title("Device name")
        .text("Linux PC")
        .build();
    let max_workers = u16::try_from(available_workers().clamp(1, MAX_WORKERS)).unwrap_or(1);
    let cpu_row = adw::SpinRow::with_range(1.0, f64::from(max_workers), 1.0);
    cpu_row.set_title("CPU workers");
    cpu_row.set_subtitle("Maximum number of workers");
    cpu_row.set_value(1.0);
    cpu_row.set_sensitive(max_workers > 1);
    group.add(&name_row);
    group.add(&cpu_row);
    page.add(&group);
    SettingsWidgets {
        name_row,
        cpu_row,
        max_workers,
    }
}

pub(super) fn build_share(page: &adw::PreferencesPage) -> ShareWidgets {
    let group = adw::PreferencesGroup::builder()
        .title("Have a share link?")
        .description("Paste a community share link or LAN/Tailnet host address.")
        .build();
    let entry = adw::EntryRow::builder().title("Share link").build();
    let join_button = gtk::Button::builder()
        .label("Join")
        .css_classes(["suggested-action"])
        .valign(gtk::Align::Center)
        .sensitive(false)
        .build();
    entry.add_suffix(&join_button);
    group.add(&entry);
    page.add(&group);
    ShareWidgets { entry, join_button }
}

pub(super) fn loading_row() -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title("Loading active searches…")
        .build();
    row.add_prefix(&gtk::Spinner::builder().spinning(true).build());
    row
}

pub(super) fn empty_row() -> adw::ActionRow {
    adw::ActionRow::builder()
        .title("No public searches right now")
        .subtitle("Start a cloud cluster in Environments and toggle List in public lobby.")
        .build()
}

pub(super) fn listing_row(
    listing: PublicSearchListing,
    can_join: bool,
    on_help: impl Fn(&PublicSearchListing) + 'static,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(&listing.title)
        .subtitle(listing.subtitle())
        .build();
    let help = gtk::Button::builder()
        .label("Help")
        .css_classes(["suggested-action"])
        .valign(gtk::Align::Center)
        .sensitive(can_join)
        .build();
    help.connect_clicked(move |_| on_help(&listing));
    row.add_suffix(&help);
    row
}

fn metric_row(group: &adw::PreferencesGroup, title: &str) -> gtk::Label {
    let row = adw::ActionRow::builder().title(title).build();
    let value = gtk::Label::new(None);
    value.add_css_class("numeric");
    row.add_suffix(&value);
    group.add(&row);
    value
}

fn state_label(state: &str) -> &'static str {
    match state {
        "idle" => "Idle",
        "connecting" => "Connecting…",
        "ready" => "Ready for searches",
        "searching" => "Searching",
        "disabled" => "Disabled by controller",
        "reconnecting" => "Reconnecting…",
        "error" => "Unable to help",
        _ => "Helping",
    }
}
