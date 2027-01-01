// SPDX-License-Identifier: GPL-3.0-or-later

//! Seed Guild volunteering and recurring local-time windows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use shpd_seedfinder_cluster::{DayOfWeek, GuildSnapshot, VolunteerSchedule};

use super::super::guild::{self, GuildState};
use super::super::ui::{button, note, speed};
use super::widgets::{ScheduleRows, worker_row};
use crate::format::group_digits;

pub(super) struct GuildInvite {
    group: adw::PreferencesGroup,
    pub start: gtk::Button,
    editor: Rc<Editor>,
    pub error: gtk::Label,
}

impl GuildInvite {
    pub(super) fn new(page: &adw::PreferencesPage) -> Self {
        let group = adw::PreferencesGroup::builder().title("Seed Guild").build();
        let start = gtk::Button::builder()
            .label("Volunteer")
            .css_classes(["suggested-action", "pill"])
            .valign(gtk::Align::Center)
            .build();
        let row = adw::ActionRow::builder()
            .title("Boost public searches")
            .subtitle("Automatically help where needed")
            .activatable_widget(&start)
            .build();
        row.add_suffix(&start);
        group.add(&row);
        let editor = Editor::new(&group, Some(start.clone()));
        let error = note("");
        error.add_css_class("error");
        error.set_visible(false);
        group.add(&error);
        page.add(&group);
        Self {
            group,
            start,
            editor,
            error,
        }
    }

    pub(super) fn volunteer(&self, origin: &str) -> Option<GuildSnapshot> {
        self.editor.workers.update();
        let schedule = self.editor.rows.validate().ok()?;
        Some(guild::start(Some(origin), self.editor.count(), &schedule))
    }

    pub(super) fn update(&self, snap: &GuildSnapshot, idle: bool, was_live: bool) {
        self.group.set_visible(idle);
        if was_live && idle {
            self.editor
                .sync(guild::load_workers(), &guild::load_schedule());
        }
        if GuildState::parse(snap.state) == GuildState::Error {
            self.error
                .set_label(snap.error.as_deref().unwrap_or("Unable to volunteer"));
            self.error.set_visible(true);
        } else if !idle {
            self.error.set_visible(false);
            self.editor.expander.set_expanded(false);
        }
    }
}

pub(super) struct GuildLive {
    pub group: adw::PreferencesGroup,
    pub stop: gtk::Button,
    status: adw::ActionRow,
    counters: [gtk::Label; 3],
    editor: Rc<Editor>,
}

impl GuildLive {
    pub(super) fn new(page: &adw::PreferencesPage) -> Self {
        let group = adw::PreferencesGroup::builder()
            .title("Seed Guild")
            .visible(false)
            .build();
        let status = adw::ActionRow::builder()
            .title("Volunteering")
            .use_markup(false)
            .build();
        group.add(&status);
        let (strip, counters) = guild_counters();
        group.add(&strip);
        let editor = Editor::new(&group, None);
        let stop = button("Stop Volunteering", "destructive-action");
        group.add(&stop);
        page.add(&group);
        Self {
            group,
            stop,
            status,
            counters,
            editor,
        }
    }

    pub(super) fn update(&self, snap: &GuildSnapshot) {
        self.status.set_subtitle(&guild::status_detail(snap));
        let [rate, tested, volunteers] = &self.counters;
        rate.set_label(&speed(snap.rate));
        tested.set_label(&group_digits(snap.tested));
        volunteers.set_label(&snap.volunteers.to_string());
        // Keep an unfinished edit across polls of the same applied schedule.
        if !self.group.get_visible()
            || *self.editor.applied.borrow() != snap.schedule
            || self.editor.count() != snap.workers
        {
            self.editor.sync(snap.workers, &snap.schedule);
        }
    }
}

struct Editor {
    workers: adw::SpinRow,
    expander: adw::ExpanderRow,
    rows: ScheduleRows,
    start: Option<gtk::Button>,
    updating: Cell<bool>,
    applied: RefCell<VolunteerSchedule>,
}

impl Editor {
    fn new(group: &adw::PreferencesGroup, start: Option<gtk::Button>) -> Rc<Self> {
        let workers = worker_row();
        let expander = adw::ExpanderRow::builder().use_markup(false).build();
        if start.is_some() {
            expander.set_title("Workers & Schedule");
            expander.add_row(&workers);
        } else {
            expander.set_title("Schedule");
            group.add(&workers);
        }
        let rows = ScheduleRows::new(&expander);
        group.add(&expander);
        let editor = Rc::new(Self {
            workers,
            expander,
            rows,
            start,
            updating: Cell::new(false),
            applied: RefCell::default(),
        });
        if editor.start.is_some() {
            editor.sync(guild::load_workers(), &guild::load_schedule());
        }
        editor.wire();
        editor
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn count(&self) -> usize {
        self.workers.value().round() as usize
    }

    fn sync(&self, count: usize, schedule: &VolunteerSchedule) {
        self.updating.set(true);
        self.workers
            .set_value(f64::from(u16::try_from(count).unwrap_or(1)));
        self.rows.set(schedule);
        self.applied.replace(schedule.clone());
        self.changed();
        self.updating.set(false);
    }

    fn wire(self: &Rc<Self>) {
        self.workers.connect_value_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| {
                if editor.updating.get() {
                    return;
                }
                if editor.start.is_some() {
                    guild::save_workers(editor.count());
                    if editor.rows.validate().is_ok() {
                        editor.summary();
                    }
                } else {
                    let _ = guild::configure(Some(editor.count()), None);
                }
            }
        ));
        let changed = glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move || {
                if !editor.updating.get() {
                    editor.changed();
                }
            }
        );
        for button in &self.rows.days {
            let changed = changed.clone();
            button.connect_toggled(move |_| changed());
        }
        for entry in [&self.rows.start, &self.rows.end] {
            let changed = changed.clone();
            entry.connect_changed(move |_| changed());
        }
        self.rows.enabled.connect_active_notify(move |_| changed());
        let presets: [&[_]; 3] = [&DayOfWeek::ALL, &DayOfWeek::WEEKDAYS, &DayOfWeek::WEEKENDS];
        for (button, days) in self.rows.presets.iter().zip(presets) {
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_| {
                    editor.updating.set(true);
                    editor.rows.select_days(days);
                    editor.updating.set(false);
                    editor.changed();
                }
            ));
        }
    }

    fn changed(&self) {
        if !self.rows.enabled.is_active() && !self.updating.get() {
            // Discard incomplete edits when returning to always-on mode.
            let mut schedule = self.applied.borrow().clone();
            schedule.enabled = false;
            self.updating.set(true);
            self.rows.set(&schedule);
            self.updating.set(false);
        }
        let result = self.rows.validate();
        if let Some(start) = &self.start {
            start.set_sensitive(result.is_ok());
        }
        let Ok(schedule) = result else {
            self.expander.set_subtitle("Check the schedule");
            return;
        };
        if !self.updating.get() {
            if self.start.is_some() {
                guild::save_schedule(&schedule);
            } else {
                let _ = guild::configure(None, Some(&schedule));
            }
            self.applied.replace(schedule);
        }
        self.summary();
    }

    fn summary(&self) {
        let mut summary = self.applied.borrow().summary();
        if self.start.is_some() {
            let count = self.count();
            let noun = if count == 1 { "worker" } else { "workers" };
            summary = format!("{count} CPU {noun} · {summary}");
        }
        self.expander.set_subtitle(&summary);
    }
}

fn guild_counters() -> (gtk::Box, [gtk::Label; 3]) {
    let strip = gtk::Box::builder()
        .homogeneous(true)
        .spacing(4)
        .margin_top(8)
        .build();
    let values = ["Seeds/s", "Tested", "Volunteers"].map(|caption| {
        let tile = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .css_classes(["cluster-counter"])
            .build();
        let value = gtk::Label::builder()
            .css_classes(["heading", "numeric"])
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        value
            .bind_property("label", &value, "tooltip-text")
            .sync_create()
            .build();
        tile.append(&value);
        tile.append(
            &gtk::Label::builder()
                .css_classes(["dim-label", "caption"])
                .label(caption)
                .build(),
        );
        strip.append(&tile);
        value
    });
    (strip, values)
}
