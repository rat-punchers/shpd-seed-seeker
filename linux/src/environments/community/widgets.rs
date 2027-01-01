// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK/libadwaita widget builders for the Community tab.

use adw::prelude::*;
use gtk::glib;
use shpd_seedfinder_cluster::{DayOfWeek, MAX_WORKERS, Snapshot, VolunteerSchedule};
use shpd_seedfinder_session::available_workers;

use super::super::lobby::PublicSearchListing;
use super::super::ui::{button, counters, speed};
use crate::format::group_digits;

pub(super) struct SettingsWidgets {
    pub group: adw::PreferencesGroup,
    pub expander: adw::ExpanderRow,
    pub name_row: adw::EntryRow,
    pub cpu_row: adw::SpinRow,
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
        let (strip, [rate, tested, matches]) = counters();
        group.add(&strip);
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

pub(super) fn worker_row() -> adw::SpinRow {
    let max = u16::try_from(available_workers().clamp(1, MAX_WORKERS)).unwrap_or(1);
    let row = adw::SpinRow::with_range(1.0, f64::from(max), 1.0);
    row.set_title("CPU workers");
    row.set_sensitive(max > 1);
    row
}

pub(super) fn build_settings(page: &adw::PreferencesPage) -> SettingsWidgets {
    let group = adw::PreferencesGroup::builder().build();
    let name_row = adw::EntryRow::builder()
        .title("Device name")
        .text("Linux PC")
        .build();
    let cpu_row = worker_row();
    cpu_row.set_subtitle("Maximum number of workers");
    cpu_row.set_value(1.0);
    let expander = adw::ExpanderRow::builder()
        .title("This Computer")
        .use_markup(false)
        .build();
    expander.add_prefix(&gtk::Image::from_icon_name("computer-symbolic"));
    expander.add_row(&name_row);
    expander.add_row(&cpu_row);
    let update = glib::clone!(
        #[weak]
        expander,
        #[weak]
        name_row,
        #[weak]
        cpu_row,
        move || {
            let value = cpu_row.value();
            let noun = if (value - 1.0).abs() < f64::EPSILON {
                "worker"
            } else {
                "workers"
            };
            expander.set_subtitle(&format!(
                "{} · {value:.0} CPU {noun}",
                name_row.text().trim()
            ));
        }
    );
    update();
    name_row.connect_changed({
        let update = update.clone();
        move |_| update()
    });
    cpu_row.connect_value_notify(move |_| update());
    group.add(&expander);
    page.add(&group);
    SettingsWidgets {
        group,
        expander,
        name_row,
        cpu_row,
    }
}

pub(super) fn loading_row() -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title("Loading active searches…")
        .build();
    row.add_prefix(&gtk::Spinner::builder().spinning(true).build());
    row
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
    let icon = if listing.searching {
        "system-search-symbolic"
    } else {
        "alarm-symbolic"
    };
    row.add_prefix(&gtk::Image::from_icon_name(icon));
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

pub(super) struct ScheduleRows {
    pub enabled: adw::SwitchRow,
    pub presets: [gtk::Button; 3],
    pub days: [gtk::ToggleButton; 7],
    pub start: adw::EntryRow,
    pub end: adw::EntryRow,
    note: adw::ActionRow,
}

impl ScheduleRows {
    pub(super) fn new(expander: &adw::ExpanderRow) -> Self {
        let enabled = adw::SwitchRow::new();
        enabled.set_title("Limit to a schedule");
        expander.add_row(&enabled);
        let choices = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        let wrap = || {
            let buttons = adw::WrapBox::builder()
                .child_spacing(4)
                .line_spacing(4)
                .justify(adw::JustifyMode::Fill)
                .justify_last_line(true)
                .build();
            choices.append(&buttons);
            buttons
        };
        let shortcuts = wrap();
        let presets = ["Every day", "Weekdays", "Weekends"].map(|label| {
            let button = gtk::Button::with_label(label);
            button.add_css_class("flat");
            shortcuts.append(&button);
            button
        });
        let toggles = wrap();
        let days = DayOfWeek::ALL.map(|day| {
            let button = gtk::ToggleButton::with_label(day.short_label());
            toggles.append(&button);
            button
        });
        let row = gtk::ListBoxRow::builder()
            .child(&choices)
            .activatable(false)
            .selectable(false)
            .focusable(false)
            .build();
        let time = |title: &str| adw::EntryRow::builder().title(title).build();
        let start = time("Start · local time (HH:MM)");
        let end = time("End · local time (HH:MM)");
        for child in [
            row.upcast_ref::<gtk::Widget>(),
            start.upcast_ref(),
            end.upcast_ref(),
        ] {
            enabled
                .bind_property("active", child, "visible")
                .sync_create()
                .build();
            expander.add_row(child);
        }
        let note = adw::ActionRow::new();
        note.add_css_class("caption");
        expander.add_row(&note);
        Self {
            enabled,
            presets,
            days,
            start,
            end,
            note,
        }
    }

    pub(super) fn select_days(&self, days: &[DayOfWeek]) {
        for (day, button) in DayOfWeek::ALL.into_iter().zip(&self.days) {
            button.set_active(days.contains(&day));
        }
    }

    pub(super) fn set(&self, schedule: &VolunteerSchedule) {
        self.enabled.set_active(schedule.enabled);
        self.select_days(&schedule.days);
        self.start.set_text(&schedule.start);
        self.end.set_text(&schedule.end);
    }

    pub(super) fn validate(&self) -> Result<VolunteerSchedule, String> {
        let schedule = VolunteerSchedule {
            enabled: self.enabled.is_active(),
            days: DayOfWeek::ALL
                .into_iter()
                .filter(|day| self.days[day.index()].is_active())
                .collect(),
            start: self.start.text().into(),
            end: self.end.text().into(),
        }
        .validated();
        let message = match &schedule {
            Err(error) => error.as_str(),
            Ok(s) if s.enabled && s.start > s.end => "Overnight — ends next day",
            Ok(s) if s.enabled && s.start == s.end => "All day on selected days",
            Ok(_) => "",
        };
        if schedule.is_err() {
            self.note.add_css_class("error");
        } else {
            self.note.remove_css_class("error");
        }
        self.note.set_title(message);
        self.note.set_visible(!message.is_empty());
        schedule
    }
}
