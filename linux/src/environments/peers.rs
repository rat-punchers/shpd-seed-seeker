// SPDX-License-Identifier: GPL-3.0-or-later

//! Reconcile by the opaque helper ID. Replacing the entire group on each
//! poll would lose focus, expansion and unfinished edits.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::controller::{Peer, Request};
use super::{Monitor, confirm, helper::valid_name, metrics};

#[derive(Default)]
pub(super) struct Rows(HashMap<String, Rc<Row>>);

impl Rows {
    pub(super) fn clear(&mut self, group: &adw::PreferencesGroup) {
        for (_, row) in self.0.drain() {
            group.remove(&row.expander);
        }
    }

    pub(super) fn update(
        &mut self,
        group: &adw::PreferencesGroup,
        peers: &[Peer],
        monitor: &Rc<Monitor>,
    ) {
        self.0.retain(|id, row| {
            let keep = peers.iter().any(|peer| peer.id == *id);
            if !keep {
                group.remove(&row.expander);
            }
            keep
        });
        for peer in peers {
            let row = self.0.entry(peer.id.clone()).or_insert_with(|| {
                let row = Row::new(peer, monitor);
                group.add(&row.expander);
                row
            });
            row.update(peer);
        }
    }
}

#[derive(PartialEq)]
struct Settings {
    name: String,
    enabled: bool,
    workers: u16,
}

impl From<&Peer> for Settings {
    fn from(peer: &Peer) -> Self {
        Self {
            name: peer.name.clone(),
            enabled: peer.enabled,
            workers: peer.workers,
        }
    }
}

struct Row {
    expander: adw::ExpanderRow,
    enabled: adw::SwitchRow,
    name: adw::EntryRow,
    workers: adw::SpinRow,
    apply: gtk::Button,
    confirmed: RefCell<Settings>,
}

impl Row {
    fn new(peer: &Peer, monitor: &Rc<Monitor>) -> Rc<Self> {
        let expander = adw::ExpanderRow::builder()
            .use_markup(false)
            .subtitle_lines(0)
            .build();
        expander.add_prefix(&gtk::Image::from_icon_name("computer-symbolic"));
        let enabled = adw::SwitchRow::builder()
            .title("Use for searches")
            .active(peer.enabled)
            .build();
        let name = adw::EntryRow::builder()
            .title("Device name")
            .text(&peer.name)
            .build();
        let workers = adw::SpinRow::with_range(1.0, f64::from(peer.capacity), 1.0);
        workers.set_title("Workers");
        workers.set_subtitle(&format!("Up to {}", peer.capacity));
        workers.set_sensitive(peer.capacity > 1);
        workers.set_value(f64::from(peer.workers));
        expander.add_row(&enabled);
        expander.add_row(&name);
        expander.add_row(&workers);

        let buttons = gtk::Box::builder()
            .spacing(12)
            .margin_top(12)
            .margin_bottom(12)
            .halign(gtk::Align::Center)
            .build();
        let forget = gtk::Button::builder()
            .label("Forget…")
            .css_classes(["flat", "error"])
            .build();
        let apply = gtk::Button::builder()
            .label("Apply Changes")
            .css_classes(["suggested-action"])
            .sensitive(false)
            .build();
        buttons.append(&forget);
        buttons.append(&apply);
        expander.add_row(&buttons);

        let row = Rc::new(Self {
            expander,
            enabled,
            name,
            workers,
            apply,
            confirmed: RefCell::new(Settings::from(peer)),
        });
        row.name.connect_changed(glib::clone!(
            #[weak]
            row,
            move |_| row.validate()
        ));
        row.workers.connect_changed(glib::clone!(
            #[weak]
            row,
            move |_| row.validate()
        ));
        row.enabled.connect_active_notify(glib::clone!(
            #[weak]
            row,
            move |_| row.validate()
        ));

        let id = peer.id.clone();
        row.apply.connect_clicked(glib::clone!(
            #[weak]
            row,
            #[weak]
            monitor,
            move |_| {
                row.workers.update();
                let settings = row.settings();
                if valid_name(&settings.name) {
                    monitor.send(Request::Configure {
                        id: &id,
                        enabled: settings.enabled,
                        name: &settings.name,
                        workers: settings.workers,
                    });
                }
            }
        ));
        let id = peer.id.clone();
        forget.connect_clicked(glib::clone!(
            #[weak] monitor,
            move |button| {
                let id = id.clone();
                confirm(
                    button,
                    "Forget this helper?",
                    "This disconnects and removes the helper from the roster. It can join again later.",
                    "Forget",
                    move || monitor.send(Request::Forget { id: &id }),
                );
            }
        ));
        row
    }

    fn settings(&self) -> Settings {
        // The spin row is bounded by the approved capacity (at most 1024).
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let workers = self.workers.value().round() as u16;
        Settings {
            name: self.name.text().trim().to_owned(),
            enabled: self.enabled.is_active(),
            workers,
        }
    }

    fn validate(&self) {
        let settings = self.settings();
        let valid = valid_name(&settings.name);
        if valid {
            self.name.remove_css_class("error");
            self.name.set_title("Device name");
        } else {
            self.name.add_css_class("error");
            self.name
                .set_title("Choose 1–40 characters. Emoji may count twice.");
        }
        // Typed digits are committed to the adjustment only on focus loss
        // or activation. Allow Apply to commit them via SpinRow::update.
        let edited = workers_text_edited(&self.workers.text(), settings.workers);
        self.apply
            .set_sensitive(valid && (edited || settings != *self.confirmed.borrow()));
    }

    fn update(&self, peer: &Peer) {
        let state = if !peer.online {
            "Offline"
        } else if !peer.enabled {
            "Disabled"
        } else if peer.error.is_some() {
            "Error"
        } else if peer.active > 0 {
            "Searching"
        } else {
            "Ready"
        };
        let counts = metrics(peer.rate, peer.tested, peer.matches);
        let mut subtitle = format!(
            "{state} · {} · {}/{} workers active\n{counts}",
            peer.kind, peer.active, peer.workers
        );
        if let Some(message) = &peer.error {
            subtitle.push('\n');
            subtitle.push_str(message);
        }
        self.expander.set_title(&peer.name);
        self.expander.set_subtitle(&subtitle);

        let next = Settings::from(peer);
        if next == *self.confirmed.borrow() {
            return;
        }
        let old = self.confirmed.replace(next);
        let current = self.settings();
        if current == old && !workers_text_uncommitted(&self.workers.text(), current.workers) {
            self.name.set_text(&peer.name);
            self.enabled.set_active(peer.enabled);
            self.workers.set_value(f64::from(peer.workers));
        }
        self.validate();
    }
}

fn workers_text_edited(text: &str, committed: u16) -> bool {
    text.parse::<u16>().is_ok_and(|n| n != committed)
}

fn workers_text_uncommitted(text: &str, committed: u16) -> bool {
    text.trim().parse::<u16>().ok() != Some(committed)
}

#[cfg(test)]
mod tests {
    use super::{workers_text_edited, workers_text_uncommitted};

    #[test]
    fn uncommitted_worker_digits_are_detected() {
        assert!(!workers_text_edited("2", 2));
        assert!(!workers_text_uncommitted("2", 2));
        assert!(workers_text_edited("3", 2));
        assert!(workers_text_uncommitted("3", 2));
        assert!(!workers_text_edited("", 2));
        assert!(workers_text_uncommitted("", 2));
        assert!(!workers_text_edited("abc", 2));
        assert!(workers_text_uncommitted("abc", 2));
    }
}
