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
