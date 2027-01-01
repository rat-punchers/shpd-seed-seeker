// SPDX-License-Identifier: GPL-3.0-or-later

//! Preset loading, saving, and deletion.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::persist::UserPreset;
use crate::state::AppState;
use crate::{persist, presets, sprites};
use shpd_seedfinder_core::catalog::item;

fn preview(name: &str, state: &AppState) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(name)
        .use_markup(false)
        .subtitle(format!(
            "{} · Through floor {}",
            description(state),
            state.max_depth
        ))
        .subtitle_lines(2)
        .build();
    if let Some(first) = state.requirements.first() {
        let req = &first.requirement;
        let icon = match req.item {
            Some(id) => {
                sprites::item_image_sized(sprites::ItemSprite::from_catalog(item(id)), None, 36)
            }
            None => sprites::wildcard_image(req.kind, req.weapon_category),
        };
        row.add_prefix(&icon);
    } else if state.needs_resin() {
        row.add_prefix(&sprites::arcane_resin_image());
    } else {
        row.add_prefix(&gtk::Image::from_icon_name("starred-symbolic"));
    }
    row
}

fn description(state: &AppState) -> String {
    let mut parts = Vec::new();
    for requirement in &state.requirements {
        if let Some(id) = requirement.requirement.item {
            let name = item(id).name;
            if !parts.contains(&name) {
                parts.push(name);
            }
        }
        if parts.len() == 2 {
            break;
        }
    }
    if state.needs_resin() {
        parts.push("Arcane Resin");
    }
    if parts.is_empty() {
        return "Custom search".into();
    }
    parts.join(" · ")
}

#[allow(clippy::too_many_lines)] // Dialog assembly is declarative and linear.
pub fn present(
    parent: &adw::ApplicationWindow,
    toasts: &adw::ToastOverlay,
    state: &Rc<RefCell<AppState>>,
    user_presets: &Rc<RefCell<Vec<UserPreset>>>,
    on_changed: &Rc<dyn Fn()>,
) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Presets")
        .content_width(540)
        .content_height(670)
        .build();
    let page = adw::PreferencesPage::new();

    let included_group = adw::PreferencesGroup::builder()
        .title("Included")
        .description("Ready-made queries shipped with Seed Seeker.")
        .build();
    for preset in presets::built_in() {
        let row = preview(preset.name, &preset.state);
        let load = gtk::Button::builder()
            .label("Load")
            .valign(gtk::Align::Center)
            .build();
        row.set_activatable_widget(Some(&load));
        row.add_suffix(&load);
        load.connect_clicked({
            let weak_dialog = dialog.downgrade();
            let state = Rc::clone(state);
            let on_changed = Rc::clone(on_changed);
            move |_| {
                let Some(dialog) = weak_dialog.upgrade() else {
                    return;
                };
                *state.borrow_mut() = preset.state.clone();
                on_changed();
                let _ = dialog.close();
            }
        });
        included_group.add(&row);
    }
    page.add(&included_group);

    let saved_group = adw::PreferencesGroup::builder()
        .title("Saved")
        .description(if user_presets.borrow().is_empty() {
            "No saved presets yet."
        } else {
            "Presets created on this device."
        })
        .build();
    for preset in user_presets.borrow().iter().cloned() {
        let row = preview(&preset.name, &preset.state);
        let load = gtk::Button::builder()
            .label("Load")
            .valign(gtk::Align::Center)
            .build();
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .css_classes(["flat"])
            .valign(gtk::Align::Center)
            .tooltip_text("Delete Preset")
            .build();
        row.set_activatable_widget(Some(&load));
        row.add_suffix(&load);
        row.add_suffix(&delete);

        load.connect_clicked({
            let weak_dialog = dialog.downgrade();
            let state = Rc::clone(state);
            let on_changed = Rc::clone(on_changed);
            let preset_state = preset.state.clone();
            move |_| {
                let Some(dialog) = weak_dialog.upgrade() else {
                    return;
                };
                *state.borrow_mut() = preset_state.clone();
                on_changed();
                let _ = dialog.close();
            }
        });
        delete.connect_clicked({
            let weak_dialog = dialog.downgrade();
            let toasts = toasts.clone();
            let user_presets = Rc::clone(user_presets);
            let preset_name = preset.name.clone();
            move |_| {
                let Some(dialog) = weak_dialog.upgrade() else {
                    return;
                };
                let Some(index) = user_presets
                    .borrow()
                    .iter()
                    .position(|saved| saved.name == preset_name)
                else {
                    return;
                };
                let removed = user_presets.borrow_mut().remove(index);
                persist::save_presets(&user_presets.borrow());
                let toast = adw::Toast::builder()
                    .title("Preset deleted")
                    .button_label("Undo")
                    .build();
                let user_presets = Rc::clone(&user_presets);
                let overlay = toasts.clone();
                toast.connect_button_clicked(move |_| {
                    let mut presets = user_presets.borrow_mut();
                    if presets
                        .iter()
                        .any(|saved| saved.name.eq_ignore_ascii_case(&removed.name))
                    {
                        overlay.add_toast(adw::Toast::new("That preset name is now in use"));
                        return;
                    }
                    let position = index.min(presets.len());
                    presets.insert(position, removed.clone());
                    persist::save_presets(&presets);
                });
                toasts.add_toast(toast);
                let _ = dialog.close();
            }
        });
        saved_group.add(&row);
    }
    page.add(&saved_group);

    let create_group = adw::PreferencesGroup::builder()
        .title("Save Current Query")
        .description("Using an existing name updates that saved preset.")
        .build();
    let name = adw::EntryRow::builder().title("Preset name").build();
    let save = gtk::Button::builder()
        .label("Save")
        .css_classes(["suggested-action"])
        .valign(gtk::Align::Center)
        .build();
    save.set_sensitive(false);
    name.add_suffix(&save);
    name.connect_changed(glib::clone!(
        #[weak]
        save,
        #[strong]
        user_presets,
        move |entry| {
            let raw = entry.text();
            let value = raw.trim();
            save.set_sensitive(!value.is_empty());
            let exists = user_presets
                .borrow()
                .iter()
                .any(|preset| preset.name.eq_ignore_ascii_case(value));
            save.set_label(if exists { "Update" } else { "Save" });
        }
    ));
    name.connect_entry_activated(glib::clone!(
        #[weak]
        save,
        move |_| if save.is_sensitive() {
            save.emit_clicked();
        }
    ));
    save.connect_clicked({
        let weak_dialog = dialog.downgrade();
        let weak_name = name.downgrade();
        let state = Rc::clone(state);
        let toasts = toasts.clone();
        let user_presets = Rc::clone(user_presets);
        move |_| {
            let (Some(name), Some(dialog)) = (weak_name.upgrade(), weak_dialog.upgrade()) else {
                return;
            };
            let clean_name = name.text().trim().to_owned();
            if clean_name.is_empty() {
                toasts.add_toast(adw::Toast::new("Enter a preset name"));
                return;
            }
            if presets::built_in()
                .iter()
                .any(|preset| preset.name.eq_ignore_ascii_case(&clean_name))
            {
                dialog.add_toast(adw::Toast::new("That name belongs to an included preset"));
                return;
            }

            let mut saved = user_presets.borrow_mut();
            if let Some(existing) = saved
                .iter_mut()
                .find(|preset| preset.name.eq_ignore_ascii_case(&clean_name))
            {
                existing.state = state.borrow().clone();
            } else {
                saved.push(UserPreset {
                    name: clean_name,
                    state: state.borrow().clone(),
                });
            }
            persist::save_presets(&saved);
            drop(saved);
            toasts.add_toast(adw::Toast::new("Preset saved"));
            let _ = dialog.close();
        }
    });
    create_group.add(&name);
    page.add(&create_group);

    dialog.add(&page);
    dialog.present(Some(parent));
}
