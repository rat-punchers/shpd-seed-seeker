// SPDX-License-Identifier: GPL-3.0-or-later

//! Small, editable searches for the empty results pane. The five included
//! presets are advanced builds, which can take much longer to find.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::{gio, glib};
use shpd_seedfinder_core::{
    catalog::{ItemId, item},
    editor::Row,
    query::{Requirement, UpgradeRequirement},
};

use crate::{
    results_pane::ResultsPane,
    sprites::{ItemSprite, item_image_sized},
    state::AppState,
};

const STARTERS: [(ItemId, u8); 4] = [
    (ItemId::WandDisintegration, 4),
    (ItemId::RingWealth, 4),
    (ItemId::DriedRose, 9),
    (ItemId::AssassinsBlade, 9),
];

fn starter(id: ItemId, depth: u8) -> AppState {
    let mut state = AppState::default();
    state.max_depth = depth;
    let key = state.claim_key();
    state.requirements.push(Row {
        key,
        requirement: Requirement {
            item: Some(id),
            upgrade: if id == ItemId::WandDisintegration {
                UpgradeRequirement::AtLeast(1)
            } else {
                UpgradeRequirement::Any
            },
            ..Requirement::any(item(id).kind)
        },
    });
    state
}

pub fn page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let starters = adw::PreferencesGroup::builder()
        .title("Quick Searches")
        .description("Choose a starting point, then adjust the requirements before searching.")
        .build();
    for (id, depth) in STARTERS {
        let definition = item(id);
        let subtitle = if id == ItemId::WandDisintegration {
            format!("+1 or better by floor {depth}")
        } else {
            format!("By floor {depth}")
        };
        let row = adw::ActionRow::builder()
            .title(definition.name)
            .subtitle(subtitle)
            .activatable(true)
            .use_markup(false)
            .build();
        row.set_action_target_value(Some(&definition.name.to_variant()));
        row.set_action_name(Some("win.load-starter"));
        row.add_prefix(&item_image_sized(
            ItemSprite::from_catalog(definition),
            None,
            32,
        ));
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        starters.add(&row);
    }
    page.add(&starters);
    let more = adw::PreferencesGroup::new();
    for (label, icon, action) in [
        ("Browse Presets", "starred-symbolic", "win.presets"),
        (
            "Open Results…",
            "results-import-symbolic",
            "win.import-results",
        ),
    ] {
        let row = adw::ActionRow::builder()
            .title(label)
            .activatable(true)
            .action_name(action)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name(icon));
        more.add(&row);
    }
    page.add(&more);
    page
}

pub fn install(
    window: &adw::ApplicationWindow,
    outer: &adw::NavigationSplitView,
    state: &Rc<RefCell<AppState>>,
    results: &Rc<ResultsPane>,
    toasts: &adw::ToastOverlay,
    refresh: &Rc<dyn Fn()>,
) {
    let load = gio::SimpleAction::new("load-starter", Some(glib::VariantTy::STRING));
    let state = Rc::clone(state);
    let results = Rc::clone(results);
    let toasts = toasts.clone();
    let refresh = Rc::clone(refresh);
    let outer = outer.clone();
    load.connect_activate(move |_, parameter| {
        let Some(name) = parameter.and_then(glib::Variant::str) else {
            return;
        };
        let Some((id, depth)) = STARTERS.into_iter().find(|(id, _)| item(*id).name == name) else {
            return;
        };
        if results.is_running() {
            return;
        }
        let next = starter(id, depth);
        let loaded = next.unvalidated_query();
        outer.set_show_content(false);
        if state.borrow().unvalidated_query() == loaded {
            return;
        }
        let previous = state.replace(next);
        refresh();

        // A delayed Undo must never discard edits made since this click.
        let toast = adw::Toast::builder()
            .title(format!("Loaded {name}"))
            .button_label("Undo")
            .priority(adw::ToastPriority::High)
            .build();
        toast.connect_button_clicked({
            let state = Rc::clone(&state);
            let refresh = Rc::clone(&refresh);
            let results = Rc::clone(&results);
            let toasts = toasts.clone();
            move |_| {
                if results.is_running() || state.borrow().unvalidated_query() != loaded {
                    toasts.add_toast(adw::Toast::new("The search has changed"));
                    return;
                }
                state.replace(previous.clone());
                refresh();
            }
        });
        toasts.add_toast(toast);
    });
    window.add_action(&load);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_searches_can_be_started_as_shown() {
        for (id, depth) in STARTERS {
            let query = starter(id, depth).to_query().unwrap();
            assert_eq!(query.max_depth, depth);
            assert_eq!(query.requirements.len(), 1);
            assert_eq!(query.requirements[0].item, Some(id));
            assert_eq!(
                query.requirements[0].upgrade == UpgradeRequirement::AtLeast(1),
                id == ItemId::WandDisintegration
            );
        }
    }
}
