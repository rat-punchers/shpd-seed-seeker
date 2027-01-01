// SPDX-License-Identifier: GPL-3.0-or-later
//! Expanded maps can go directly to any available floor, including bosses.

use adw::prelude::*;
use gtk::glib;
use std::rc::Rc;

use super::FloorMapView;

pub(super) fn add_to(view: &Rc<FloorMapView>) {
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .row_spacing(4)
        .column_spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().child(&grid).build();
    let mut entries = Vec::new();
    for &depth in &view.floors {
        let button = gtk::Button::builder()
            .label(depth.to_string())
            .tooltip_text(format!("Floor {depth} · {}", crate::state::region(depth)))
            .build();
        let index = i32::from(depth) - 1;
        grid.attach(&button, index % 5, index / 5, 1, 1);
        button.connect_clicked(glib::clone!(
            #[weak]
            view,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                if view.depth.get() != depth {
                    view.depth.set(depth);
                    view.branch.set(0);
                    view.request();
                }
                view.area.grab_focus();
            }
        ));
        entries.push((depth, button));
    }
    popover.connect_show(glib::clone!(
        #[weak]
        view,
        move |_| {
            for (depth, button) in &entries {
                if *depth == view.depth.get() {
                    button.add_css_class("suggested-action");
                    button.grab_focus();
                } else {
                    button.remove_css_class("suggested-action");
                }
            }
        }
    ));
    let choice = gtk::MenuButton::builder()
        .icon_name("view-grid-symbolic")
        .tooltip_text("Jump to Floor")
        .popover(&popover)
        .build();
    view.toolbar.insert_child_after(&choice, Some(&view.title));
}
