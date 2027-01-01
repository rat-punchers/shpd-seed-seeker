// SPDX-License-Identifier: GPL-3.0-or-later

//! Find a specific item across every family offered by this editor. Inspect
//! alternative drafts here so dismissing the picker keeps the old filters.
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use shpd_seedfinder_core::catalog::{ItemId, item};
use shpd_seedfinder_core::editor::{Change, Draft, ItemChoice, KindName};

use super::{Editor, Sheet, apply_form};
use crate::sprites::{self, ItemSprite};

struct Choice {
    kind: KindName,
    id: ItemId,
    family: String,
    title: String,
}

fn choices(draft: &Draft) -> Vec<Choice> {
    let current = Sheet::new(draft.clone());
    let mut choices = Vec::new();
    for family in &current.form().kind.options {
        let kind = family.value;
        let mut candidate = Sheet::new(draft.clone());
        if current.form().kind.value != kind {
            candidate.change(&Change::SetKind(kind.family(), kind.weapon_category()));
        }
        for option in &candidate.form().item.options {
            if let ItemChoice::Item(id) = option.value
                && !choices.iter().any(|other: &Choice| other.id == id)
            {
                choices.push(Choice {
                    kind,
                    id,
                    family: family.label.clone(),
                    title: option.label.clone(),
                });
            }
        }
    }
    choices
}

fn matches(terms: &str, query: &str) -> bool {
    query
        .to_lowercase()
        .split_whitespace()
        .all(|term| terms.contains(term))
}

pub(super) fn picker(editor: &Rc<Editor>) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("system-search-symbolic")
        .tooltip_text("Search All Items")
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Search All Items")]);
    button.connect_clicked(glib::clone!(
        #[weak]
        editor,
        move |_| present(&editor)
    ));
    button
}

#[allow(clippy::too_many_lines)] // Full catalog and its keyboard search share one set of rows.
fn present(editor: &Rc<Editor>) {
    let dialog = adw::Dialog::builder()
        .title("Find an Item")
        .content_width(460)
        .content_height(570)
        .build();
    let entry = gtk::SearchEntry::builder()
        .placeholder_text("Search all items and categories")
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(8)
        .search_delay(0)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .build();
    let mut rows = vec![];
    for choice in choices(editor.sheet.borrow().draft()) {
        let row = adw::ActionRow::builder()
            .title(&choice.title)
            .subtitle(&choice.family)
            .use_markup(false)
            .activatable(true)
            .build();
        row.add_prefix(&sprites::item_image(
            ItemSprite::from_catalog(item(choice.id)),
            None,
        ));
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        row.connect_activated(glib::clone!(
            #[weak]
            editor,
            #[weak]
            dialog,
            move |_| {
                let mut sheet = editor.sheet.borrow_mut();
                if sheet.form().kind.value != choice.kind {
                    sheet.change(&Change::SetKind(
                        choice.kind.family(),
                        choice.kind.weapon_category(),
                    ));
                }
                sheet.change(&Change::SetItem(ItemChoice::Item(choice.id)));
                drop(sheet);
                editor.banner.set_revealed(false);
                apply_form(&editor);
                dialog.close();
            }
        ));
        list.append(&row);
        rows.push((
            row,
            format!("{} {}", choice.title, choice.family).to_lowercase(),
        ));
    }
    let rows = Rc::new(rows);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let empty = adw::StatusPage::builder()
        .title("No Items Found")
        .icon_name("system-search-symbolic")
        .description("Try a shorter name or a different category.")
        .build();
    let stack = gtk::Stack::new();
    stack.add_named(&scroll, Some("items"));
    stack.add_named(&empty, Some("empty"));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.add_top_bar(&entry);
    view.set_content(Some(&stack));
    dialog.set_child(Some(&view));
    entry.connect_search_changed(glib::clone!(
        #[strong]
        rows,
        move |entry| {
            let query = entry.text();
            let mut found = false;
            for (row, terms) in rows.iter() {
                let visible = matches(terms, &query);
                row.set_visible(visible);
                found |= visible;
            }
            stack.set_visible_child_name(if found { "items" } else { "empty" });
            scroll.vadjustment().set_value(0.);
        }
    ));
    entry.connect_activate(move |entry| {
        if let Some((row, _)) = rows.iter().find(|(_, terms)| matches(terms, &entry.text())) {
            ActionRowExt::activate(row);
        }
    });
    entry.connect_stop_search(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    dialog.present(Some(&editor.dialog));
    entry.grab_focus();
}

#[test]
fn catalog_uses_the_current_sheet_and_deduplicates_weapons() {
    let draft = crate::state::AppState::default().open_sheet(None, false);
    let options = choices(&draft);
    assert_eq!(
        options
            .iter()
            .filter(|c| c.id == ItemId::AssassinsBlade)
            .count(),
        1
    );
    let wealth = options
        .iter()
        .find(|option| option.id == ItemId::RingWealth)
        .unwrap();
    assert!(matches(&wealth.title.to_lowercase(), "wealth ring"));
    let mut sheet = Sheet::new(draft);
    sheet.change(&Change::SetKind(
        wealth.kind.family(),
        wealth.kind.weapon_category(),
    ));
    sheet.change(&Change::SetItem(ItemChoice::Item(wealth.id)));
    assert_eq!(sheet.form().item.value, ItemChoice::Item(wealth.id));
}
