// SPDX-License-Identifier: GPL-3.0-or-later

//! The first scout can start with today's UTC run, a random code, or a
//! pasted code. All three go through the same entry as a typed seed.

use adw::prelude::*;
use gtk::{gdk, glib};
use shpd_seedfinder_core::{
    catalog::item,
    seed::{DungeonSeed, TOTAL_SEEDS},
    trinkets::trinket_order,
};
use std::hash::{BuildHasher, RandomState};

use crate::sprites::{ItemSprite, item_image_sized};

pub(super) fn today() -> Option<DungeonSeed> {
    let seconds = glib::DateTime::now_utc().ok()?.to_unix();
    DungeonSeed::daily_at_unix_seconds(seconds.try_into().ok()?).ok()
}

/// External text must be a complete code or date. The interactive entry
/// formatter truncates extra characters, which could turn prose into a seed.
fn external_seed(text: &str) -> Option<DungeonSeed> {
    let text = text.trim();
    if text.len() > 64 {
        return None;
    }
    DungeonSeed::from_scout_input(&text.to_ascii_uppercase()).ok()
}

fn open(entry: &gtk::Entry, seed: DungeonSeed) {
    entry.set_text(&seed.to_code());
    entry.emit_activate();
}

fn action(icon: &str, caption: &str) -> gtk::Button {
    gtk::Button::builder()
        .child(
            &adw::ButtonContent::builder()
                .icon_name(icon)
                .label(caption)
                .build(),
        )
        .build()
}

fn daily_card(entry: &gtk::Entry) -> gtk::Box {
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["card", "daily-card"])
        .spacing(6)
        .build();
    let heading = gtk::Label::builder()
        .label("Daily Run")
        .accessible_role(gtk::AccessibleRole::Heading)
        .css_classes(["title-1"])
        .build();
    card.append(&heading);
    let date = gtk::Label::builder()
        .css_classes(["dim-label"])
        .wrap(true)
        .build();
    card.append(&date);
    let offers = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .margin_top(14)
        .build();
    card.append(&offers);
    card.append(
        &gtk::Label::builder()
            .label("Starting trinket choices")
            .css_classes(["caption", "dim-label"])
            .margin_bottom(14)
            .build(),
    );
    let scout = gtk::Button::builder()
        .label("Scout Today’s Run")
        .halign(gtk::Align::Center)
        .css_classes(["suggested-action", "pill"])
        .build();
    scout.connect_clicked({
        let entry = entry.downgrade();
        move |_| {
            if let (Some(entry), Some(seed)) = (entry.upgrade(), today()) {
                open(&entry, seed);
            }
        }
    });
    card.append(&scout);

    // Keep a long-running window accurate across midnight and suspend.
    let refresh = {
        let card = card.downgrade();
        let last = std::rc::Rc::new(std::cell::Cell::new(None));
        move || {
            let Some(card) = card.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if card.is_mapped()
                && let Some(seed) = today()
                && last.replace(Some(seed)) != Some(seed)
            {
                let label = glib::DateTime::now_utc()
                    .and_then(|day| day.format("%A, %e %B %Y"))
                    .map_or_else(|_| seed.to_code(), |text| text.to_string());
                date.set_label(&format!("{label} · UTC"));
                while let Some(child) = offers.first_child() {
                    offers.remove(&child);
                }
                for &id in &trinket_order(seed)[..4] {
                    let tile = gtk::Box::builder()
                        .css_classes(["daily-offer"])
                        .tooltip_text(item(id).name)
                        .build();
                    tile.append(&item_image_sized(
                        ItemSprite::from_catalog(item(id)),
                        None,
                        38,
                    ));
                    offers.append(&tile);
                }
            }
            glib::ControlFlow::Continue
        }
    };
    let on_map = refresh.clone();
    card.connect_map(move |_| {
        let _ = on_map();
    });
    glib::timeout_add_seconds_local(30, refresh);

    card
}

pub(super) fn page(entry: &gtk::Entry, toasts: &adw::ToastOverlay) -> gtk::ScrolledWindow {
    let stack = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .valign(gtk::Align::Center)
        .margin_start(18)
        .margin_end(18)
        .margin_top(18)
        .margin_bottom(18)
        .build();
    stack.append(&daily_card(entry));

    let paste = action("edit-paste-symbolic", "Paste Seed");
    paste.connect_clicked({
        let entry = entry.downgrade();
        let toasts = toasts.downgrade();
        move |button| {
            let entry = entry.clone();
            let toasts = toasts.clone();
            button
                .clipboard()
                .read_text_async(gtk::gio::Cancellable::NONE, move |result| {
                    if let (Some(entry), Some(toasts)) = (entry.upgrade(), toasts.upgrade()) {
                        if let Some(seed) =
                            result.ok().flatten().and_then(|text| external_seed(&text))
                        {
                            open(&entry, seed);
                        } else {
                            toasts.add_toast(adw::Toast::new(
                                "Copy a seed code or a YYYY-MM-DD date first",
                            ));
                        }
                    }
                });
        }
    });
    let random = action("media-playlist-shuffle-symbolic", "Random Seed");
    random.connect_clicked({
        let entry = entry.downgrade();
        move |_| {
            if let Some(entry) = entry.upgrade() {
                let value = RandomState::new().hash_one(0_u8) % TOTAL_SEEDS;
                open(
                    &entry,
                    DungeonSeed::new(value).expect("within the seed space"),
                );
            }
        }
    });
    let buttons = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .halign(gtk::Align::Center)
        .build();
    buttons.append(&paste);
    buttons.append(&random);
    stack.append(&buttons);
    stack.append(
        &gtk::Label::builder()
            .label("Drop a seed here or press Ctrl+L to type one")
            .wrap(true)
            .justify(gtk::Justification::Center)
            .css_classes(["dim-label", "caption"])
            .build(),
    );
    gtk::ScrolledWindow::builder()
        .child(
            &adw::Clamp::builder()
                .child(&stack)
                .maximum_size(418)
                .build(),
        )
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}

pub(super) fn accept_drops(target: &gtk::Stack, entry: &gtk::Entry, toasts: &adw::ToastOverlay) {
    let drop = gtk::DropTarget::new(String::static_type(), gdk::DragAction::COPY);
    let entry = entry.downgrade();
    let toasts = toasts.downgrade();
    drop.connect_drop(move |_, value, _, _| {
        let Some(entry) = entry.upgrade() else {
            return false;
        };
        if let Some(seed) = value
            .get::<String>()
            .ok()
            .and_then(|text| external_seed(&text))
        {
            open(&entry, seed);
            true
        } else {
            if let Some(toasts) = toasts.upgrade() {
                toasts.add_toast(adw::Toast::new("Drop a seed code or a YYYY-MM-DD date"));
            }
            false
        }
    });
    target.add_controller(drop);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_input_preserves_date_and_seed_identity() {
        assert_eq!(
            external_seed(" abcdefghi\n").unwrap().to_code(),
            "ABC-DEF-GHI"
        );
        assert_eq!(
            external_seed(" 2024-02-29 ").unwrap().to_code(),
            "2024-02-29"
        );
        assert!(external_seed("2023-02-29").is_none());
        assert!(external_seed("ABC-DEF-GHI and more").is_none());
        assert!(external_seed("AA-333-AAA").is_none());
    }
}
