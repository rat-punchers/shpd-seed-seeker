// SPDX-License-Identifier: GPL-3.0-or-later

//! A searchable index of the scouted dungeon. Jump through the live
//! manifest, keeping any open map and the selected trinket intact.

use super::{
    BTreeMap, DetailPane, GeneratedWorld, ItemKind, ItemSprite, Rc, RowMatch, ScoutMatches, item,
    region, sprites,
};
use adw::prelude::*;

struct Loot {
    name: &'static str,
    sprite: ItemSprite,
    terms: String,
    matched: bool,
}

struct Floor {
    depth: u8,
    loot: Vec<Loot>,
}

impl Floor {
    fn hits(&self, query: &str, only_matches: bool) -> Option<Vec<&Loot>> {
        let number = query.strip_prefix("floor ").unwrap_or(query);
        let number = number
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| number.parse::<u8>().ok())
            .flatten();
        if number.is_some_and(|value| value != self.depth) {
            return None;
        }
        let whole_floor = query.is_empty()
            || number.is_some()
            || region(self.depth).to_lowercase().contains(query);
        let hits: Vec<_> = self
            .loot
            .iter()
            .filter(|entry| !only_matches || entry.matched)
            .filter(|entry| {
                whole_floor
                    || query
                        .split_whitespace()
                        .all(|word| entry.terms.contains(word))
            })
            .collect();
        // Empty boss floors still have maps.
        (!hits.is_empty() || whole_floor && !only_matches).then_some(hits)
    }
}

fn index(
    world: &GeneratedWorld,
    by_depth: &BTreeMap<u8, Vec<usize>>,
    marks: &ScoutMatches,
) -> Vec<Floor> {
    by_depth
        .iter()
        .map(|(&depth, indices)| {
            let loot = indices
                .iter()
                .map(|&n| {
                    let entry = &world.items[n];
                    let definition = item(entry.item);
                    let mut terms = format!(
                        "{} {} +{}",
                        definition.name,
                        entry.source.label(),
                        entry.displayed_upgrade()
                    );
                    if definition.kind == ItemKind::Trinket {
                        terms.push_str(" trinket catalyst");
                    }
                    if let Some(effect) = entry.effect {
                        terms.push(' ');
                        terms.push_str(effect.wire_name());
                    }
                    if entry.cursed {
                        terms.push_str(" cursed");
                    }
                    if entry.secret {
                        terms.push_str(" secret");
                    }
                    Loot {
                        name: definition.name,
                        sprite: ItemSprite::in_run(definition, world.ring_gems),
                        terms: terms.to_lowercase(),
                        matched: RowMatch::of(marks, n) != RowMatch::Unmatched,
                    }
                })
                .collect();
            Floor { depth, loot }
        })
        .collect()
}

fn render(
    list: &gtk::ListBox,
    floors: &[Floor],
    query: &str,
    only_matches: bool,
    pane: &Rc<DetailPane>,
) {
    list.remove_all();
    let query = query.trim().to_lowercase();
    for floor in floors {
        let Some(hits) = floor.hits(&query, only_matches) else {
            continue;
        };
        let depth = floor.depth;
        let row = adw::ActionRow::builder()
            .title(format!("Floor {depth} · {}", region(depth)))
            .use_markup(false)
            .activatable(true)
            .subtitle_lines(2)
            .build();
        if let Some(first) = hits
            .iter()
            .find(|entry| entry.matched)
            .or_else(|| hits.first())
        {
            row.add_prefix(&sprites::item_image(first.sprite, None));
            let extra = hits.len() - 1;
            let subtitle = if extra == 0 {
                first.name.to_string()
            } else {
                format!("{} · {extra} more", first.name)
            };
            row.set_subtitle(&subtitle);
            if first.matched {
                let check = gtk::Image::from_icon_name("object-select-symbolic");
                check.add_css_class("success");
                check.set_tooltip_text(Some("Meets a requirement"));
                row.add_suffix(&check);
            }
        } else {
            row.add_prefix(&gtk::Image::from_icon_name("mark-location-symbolic"));
            row.set_subtitle("No notable items");
        }
        let weak = Rc::downgrade(pane);
        row.connect_activated(move |_| {
            if let Some(pane) = weak.upgrade() {
                pane.jump(depth);
            }
        });
        list.append(&row);
    }
}

impl DetailPane {
    fn jump(&self, depth: u8) {
        self.find_button.popdown();
        self.focus_floor(depth);
        if let Some((_, section)) = self.sections.borrow().iter().find(|(d, _)| *d == depth)
            && let Some(content) = self.manifest_box.parent()
            && let Some(bounds) = section.compute_bounds(&content)
        {
            self.scroller.vadjustment().set_value(f64::from(bounds.y()));
        }
    }

    pub fn find(&self) {
        if self.find_button.is_mapped() {
            self.find_button.popup();
        }
    }

    pub(super) fn set_floors(
        self: &Rc<Self>,
        world: &GeneratedWorld,
        by_depth: &BTreeMap<u8, Vec<usize>>,
        marks: &ScoutMatches,
    ) {
        let floors = index(world, by_depth, marks);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        // ScrolledWindow ignores minimum content width with horizontal
        // scrolling disabled. Size the popover body itself, even on zero hits.
        body.set_width_request((self.page.width() - 40).clamp(280, 320));
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Item, region or floor")
            .build();
        body.append(&search);
        let only = gtk::CheckButton::with_label("Only matched items");
        only.set_visible(
            floors
                .iter()
                .any(|floor| floor.loot.iter().any(|entry| entry.matched)),
        );
        body.append(&only);
        let list = gtk::ListBox::builder()
            .css_classes(["navigation-sidebar"])
            .selection_mode(gtk::SelectionMode::None)
            .build();
        list.set_placeholder(Some(&gtk::Label::new(Some("No floors found"))));
        let scroller = gtk::ScrolledWindow::builder()
            .child(&list)
            .min_content_height(264)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        body.append(&scroller);
        let popover = gtk::Popover::builder().child(&body).build();
        let refresh = Rc::new({
            let pane = Rc::downgrade(self);
            let list = list.clone();
            let search = search.downgrade();
            let only = only.downgrade();
            move || {
                if let (Some(pane), Some(search), Some(only)) =
                    (pane.upgrade(), search.upgrade(), only.upgrade())
                {
                    render(&list, &floors, &search.text(), only.is_active(), &pane);
                    scroller.vadjustment().set_value(0.0);
                }
            }
        });
        search.connect_changed({
            let refresh = Rc::clone(&refresh);
            move |_| refresh()
        });
        only.connect_toggled({
            let refresh = Rc::clone(&refresh);
            move |_| refresh()
        });
        search.connect_stop_search({
            let popover = popover.downgrade();
            move |_| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
            }
        });
        search.connect_activate(move |_| {
            if let Some(row) = list.row_at_index(0).and_downcast::<adw::ActionRow>() {
                ActionRowExt::activate(&row);
            }
        });
        popover.connect_map(move |_| {
            refresh();
            search.grab_focus();
            search.select_region(0, -1);
        });
        self.find_button.set_popover(Some(&popover));
        self.find_button.set_visible(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shpd_seedfinder_core::catalog::ItemId;

    #[test]
    fn jump_distinguishes_floor_numbers_and_combines_terms_on_one_item() {
        let floor = Floor {
            depth: 10,
            loot: [
                (ItemId::RingWealth, "ring wealth", true),
                (ItemId::WandDisintegration, "secret wand +2", false),
            ]
            .map(|(id, terms, matched)| Loot {
                name: item(id).name,
                sprite: ItemSprite::from_catalog(item(id)),
                terms: terms.to_owned(),
                matched,
            })
            .into(),
        };
        assert!(floor.hits("1", false).is_none());
        assert_eq!(floor.hits("floor 10", false).unwrap().len(), 2);
        assert_eq!(floor.hits("prison", true).unwrap().len(), 1);
        assert!(floor.hits("wand", true).is_none());
        assert!(floor.hits("secret ring", false).is_none());
        assert_eq!(floor.hits("wand +2", false).unwrap().len(), 1);
        assert_eq!(floor.hits("+2", false).unwrap().len(), 1);
        let boss = Floor {
            depth: 5,
            loot: vec![],
        };
        assert!(boss.hits("5", false).is_some());
        assert!(boss.hits("5", true).is_none());
    }
}
