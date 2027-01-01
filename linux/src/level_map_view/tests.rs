// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use shpd_seedfinder_core::trinkets::trinket_order;

#[test]
#[ignore = "requires a GTK display"]
#[allow(clippy::float_cmp)] // Exact viewport state must survive scene reloads unchanged.
fn maps_load_expand_navigate_and_keep_the_floor_after_a_trinket_change() {
    adw::init().unwrap();
    gtk::gio::resources_register_include!("dev.seedseeker.SeedSeeker.gresource").unwrap();
    crate::load_stylesheet();
    let seed = DungeonSeed::from_code("AAA-AAA-AAA").unwrap();
    let profile = MapProfile {
        seed,
        challenges: Challenges::NONE,
        trinket: None,
    };
    let view = FloorMapView::new(profile, 9, level_map::SUPPORTED_DEPTHS.to_vec(), |_| {});
    let window = gtk::Window::builder()
        .default_width(480)
        .default_height(650)
        .child(&view.widget)
        .build();
    window.present();
    let settle = || {
        let context = glib::MainContext::default();
        let deadline = Instant::now() + Duration::from_secs(15);
        while view.map.borrow().is_none() && Instant::now() < deadline {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        for _ in 0..25 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            view.stack.visible_child_name().as_deref(),
            Some("map"),
            "{}",
            view.status.text()
        );
    };
    settle();
    assert!(!view.previous.is_visible());
    assert!(!view.next.is_visible());
    view.expand();
    assert!(view.previous.is_visible());
    view.navigate(1);
    settle();
    assert_eq!(view.depth.get(), 11); // Unsupported floor 10 is skipped.
    assert!(view.dialog.borrow().is_some());
    view.zoom.set(2.0);
    view.pan.set((10.0, -10.0));
    switch_trinkets(&view, profile, &settle);
    view.request(); // Retrying the same location also retains the viewport.
    settle();
    assert_eq!(view.zoom.get(), 2.0);
    assert_eq!(view.pan.get(), (10.0, -10.0));
    view.secrets_button.set_active(true);
    view.zoom.set(2.0);
    view.pan.set((10.0, -10.0));
    view.zoom_at(2.0, (40.0, 20.0));
    assert_eq!(view.pan.get(), (-20.0, -40.0)); // Keep the anchor's map point fixed.
    view.zoom_by(2.0);
    view.pan.set((10_000.0, -10_000.0));
    settle();
    assert!(view.pan.get().0 < 10_000.0);
    view.close();
    settle();
    assert_eq!(view.depth.get(), 9);
    assert_eq!(view.zoom.get(), 1.0);
    assert_eq!(view.pan.get(), (0.0, 0.0));
    assert!(view.dialog.borrow().is_none());
    assert_eq!(
        view.content.parent().as_ref(),
        Some(view.widget.upcast_ref())
    );
    view.expand();
    settle();
    assert!(view.title.is_mapped());
    view.close();
    settle();
    // Exercise complete v3 art, emitters and native controls in a saved review image.
    let snapshot = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(&window)).snapshot(
        &snapshot,
        f64::from(window.width()),
        f64::from(window.height()),
    );
    if let Some(node) = snapshot.to_node() {
        let texture = window.renderer().unwrap().render_texture(&node, None);
        let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/gtk-native/map-previews");
        std::fs::create_dir_all(&output).unwrap();
        texture.save_to_png(output.join("inline-map.png")).unwrap();
    }
    window.close();
}

#[allow(clippy::float_cmp)] // Changing trinkets preserves the viewport exactly.
fn switch_trinkets(view: &Rc<FloorMapView>, profile: MapProfile, settle: &impl Fn()) {
    view.set_trinket_handler(glib::clone!(
        #[weak]
        view,
        move |trinket| view.update_profile(MapProfile { trinket, ..profile })
    ));
    let picker = || {
        view.trinkets
            .first_child()
            .unwrap()
            .downcast::<gtk::DropDown>()
            .unwrap()
    };
    assert_eq!(picker().selected(), 0);
    picker().set_selected(1);
    settle();
    assert_eq!(view.depth.get(), 11);
    assert_eq!(
        view.map.borrow().as_ref().unwrap().selected_trinket,
        Some(trinket_order(profile.seed)[0])
    );
    assert!(view.dialog.borrow().is_some());
    assert_eq!(view.zoom.get(), 2.0);
    assert_eq!(view.pan.get(), (10.0, -10.0));
    assert_eq!(picker().selected(), 1);
    picker().set_selected(0);
    settle();
    assert_eq!(view.map.borrow().as_ref().unwrap().selected_trinket, None);
    assert_eq!(view.depth.get(), 11);
}
