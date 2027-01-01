// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gtk::gio;

pub(super) fn picker(title: &str) -> gtk::FileDialog {
    let json = gtk::FileFilter::new();
    json.set_name(Some("Seed Seeker searches and results"));
    json.add_suffix("json");
    json.add_mime_type("application/json");
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&json);
    filters.append(&all);
    gtk::FileDialog::builder()
        .title(title)
        .filters(&filters)
        .default_filter(&json)
        .build()
}

pub(super) fn exported(overlay: &adw::ToastOverlay, file: &gio::File, count: usize) {
    let noun = if count == 1 { "seed" } else { "seeds" };
    let toast = adw::Toast::builder()
        .title(format!("Exported {count} {noun}"))
        .button_label("Show in Files")
        .build();
    let launcher = gtk::FileLauncher::new(Some(file));
    let weak = overlay.downgrade();
    toast.connect_button_clicked(move |_| {
        if let Some(overlay) = weak.upgrade() {
            let parent = overlay.root().and_downcast::<gtk::Window>();
            launcher.open_containing_folder(
                parent.as_ref(),
                gio::Cancellable::NONE,
                move |result| {
                    if result.is_err() {
                        overlay.add_toast(adw::Toast::new("Could not open the export folder"));
                    }
                },
            );
        }
    });
    overlay.add_toast(toast);
}
