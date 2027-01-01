// SPDX-License-Identifier: GPL-3.0-or-later

//! Shared widgets and metric formatting for the Environments dialog.

use adw::prelude::*;

use super::controller;

pub(super) fn preview(link: &adw::PasswordEntryRow, label: &gtk::Label, button: &gtk::Button) {
    label.set_visible(false);
    button.set_sensitive(false);
    let label = label.clone();
    let button = button.clone();
    link.connect_changed(move |entry| {
        let text = entry.text();
        let origin = controller::preview_origin(&text);
        button.set_sensitive(origin.is_some());
        label.set_visible(!text.trim().is_empty());
        if let Some(origin) = origin {
            label.remove_css_class("error");
            label.set_label(&format!("Connect to {origin}"));
        } else {
            label.add_css_class("error");
            label.set_label("Paste the private controller link, including its #host= fragment.");
        }
    });
}

pub(super) fn toast(widget: &impl IsA<gtk::Widget>, title: &str) {
    if let Some(dialog) = widget
        .ancestor(adw::PreferencesDialog::static_type())
        .and_downcast::<adw::PreferencesDialog>()
    {
        dialog.add_toast(adw::Toast::new(title));
    }
}

pub(super) fn speed(rate: f64) -> String {
    if rate < 1.0 {
        format!("{rate:.1}")
    } else {
        crate::format::seed_rate(rate)
    }
}

pub(super) fn metrics(rate: f64, tested: u64, matches: u64) -> String {
    use crate::format::group_digits;
    let noun = if matches == 1 { "match" } else { "matches" };
    format!(
        "{} seeds/s · {} tested · {} {noun}",
        speed(rate),
        group_digits(tested),
        group_digits(matches)
    )
}

pub(super) fn confirm(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    body: &str,
    action: &str,
    accept: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(title), Some(body));
    dialog.add_responses(&[("cancel", "Cancel"), ("confirm", action)]);
    dialog.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    dialog.connect_response(Some("confirm"), move |_, _| accept());
    dialog.present(Some(parent));
}

pub(super) fn note(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .margin_top(12)
        .build()
}

pub(super) fn button(label: &str, style: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .css_classes(["pill", style])
        .halign(gtk::Align::Center)
        .margin_top(18)
        .build()
}

/// A compact role description that wraps down to phone-width dialogs.
pub(super) fn intro(icon: &str, title: &str, explanation: &str) -> gtk::Box {
    let root = gtk::Box::builder()
        .css_classes(["cluster-intro"])
        .spacing(14)
        .build();
    let symbol = gtk::Image::builder()
        .icon_name(icon)
        .pixel_size(28)
        .css_classes(["cluster-symbol"])
        .valign(gtk::Align::Center)
        .build();
    root.append(&symbol);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 4);
    words.append(
        &gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .wrap(true)
            .css_classes(["title-2"])
            .build(),
    );
    words.append(
        &gtk::Label::builder()
            .label(explanation)
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build(),
    );
    root.append(&words);
    root
}

pub(super) fn paste_button(entry: &impl IsA<gtk::Editable>) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("edit-paste-symbolic")
        .tooltip_text("Paste from Clipboard")
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let weak = entry.as_ref().downgrade();
    button.connect_clicked(move |button| {
        let clipboard = button.clipboard();
        let weak = weak.clone();
        let button = button.downgrade();
        gtk::glib::spawn_future_local(async move {
            let text = clipboard.read_text_future().await;
            let (Some(button), Some(entry)) = (button.upgrade(), weak.upgrade()) else {
                return;
            };
            if !button.is_mapped() || !button.is_sensitive() {
                return;
            }
            if let Ok(Some(text)) = text
                && !text.trim().is_empty()
            {
                button.set_tooltip_text(Some("Paste from Clipboard"));
                entry.set_text(text.trim());
            } else {
                button.set_tooltip_text(Some("No text on the clipboard"));
                toast(&button, "No text on the clipboard");
            }
        });
    });
    button
}

/// Keep the values in the same place even when the digits change every second.
pub(super) fn counters() -> (gtk::Box, [gtk::Label; 3]) {
    let box_ = gtk::Box::builder()
        .homogeneous(true)
        .spacing(4)
        .margin_top(8)
        .build();
    let values = ["Seeds/s", "Tested", "Matches"].map(|caption| {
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
        box_.append(&tile);
        value
    });
    (box_, values)
}
