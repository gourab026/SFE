// SPDX-License-Identifier: MIT

use std::time::Duration;

use gtk::prelude::*;

use crate::{
    assets::{icons, interface_icon_pack_id, primary_icon},
    services::icon_packs,
    test_support::gtk_test,
    ui::{preferences::PreferenceManager, theme::ThemeManager},
};

const TABLER_X: &[u8] = include_bytes!("tabler-x.svg");

fn settle_until(done: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() && std::time::Instant::now() < deadline {
        crate::storage::writer::settle();
        context.iteration(false);
    }
}

fn install_tabler_x() {
    let folder = icon_packs::directory().join("tabler");
    std::fs::create_dir_all(&folder).expect("pack folder");
    std::fs::write(folder.join("x.svg"), TABLER_X).expect("pinned icon");
}

fn seed_settings(contents: &str) {
    let settings = crate::ui::preferences::config_directory().join("settings.toml");
    std::fs::create_dir_all(settings.parent().expect("config directory"))
        .expect("config directory");
    std::fs::write(&settings, contents).expect("seed settings");
}

#[test]
fn icon_pack_applies_before_settings_open_and_follows_changes_live() {
    gtk_test(
        "ui::theme::icon_pack::tests::icon_pack_applies_before_settings_open_and_follows_changes_live",
        || {
            install_tabler_x();
            seed_settings("interface_icon_pack = \"tabler\"\n");
            let preferences = PreferenceManager::shared();
            let _manager = ThemeManager::shared();
            assert_eq!(interface_icon_pack_id().as_deref(), Some("tabler"));

            let windows: Vec<_> = (0..2)
                .map(|_| {
                    let image = primary_icon(icons::X, 18);
                    gtk::Window::builder().child(&image).build().present();
                    image
                })
                .collect();
            let drawn = || {
                windows
                    .iter()
                    .map(|image| image.paintable().expect("icon texture"))
                    .collect::<Vec<_>>()
            };
            let tabler = drawn();
            assert_eq!(tabler[0], tabler[1]);

            preferences.set_interface_icon_pack(None);
            settle_until(|| interface_icon_pack_id().is_none());
            assert_eq!(interface_icon_pack_id(), None);
            for (now, before) in drawn().iter().zip(&tabler) {
                assert_ne!(now, before, "every window goes back to Lucide");
            }

            preferences.set_interface_icon_pack(Some("tabler".into()));
            settle_until(|| interface_icon_pack_id().is_some());
            assert_eq!(drawn(), tabler, "every window shows the pack again");
            let rebuilt = primary_icon(icons::X, 18)
                .paintable()
                .expect("icon texture");
            assert_eq!(rebuilt, tabler[0], "icons built later use the pack");
        },
    );
}

#[test]
fn a_pack_that_is_missing_or_changed_keeps_the_bundled_icons() {
    gtk_test(
        "ui::theme::icon_pack::tests::a_pack_that_is_missing_or_changed_keeps_the_bundled_icons",
        || {
            let folder = icon_packs::directory().join("tabler");
            std::fs::create_dir_all(&folder).expect("pack folder");
            let mut changed = TABLER_X.to_vec();
            changed[0] = b' ';
            std::fs::write(folder.join("x.svg"), changed).expect("changed icon");
            seed_settings("interface_icon_pack = \"tabler\"\n");
            let preferences = PreferenceManager::shared();
            let _manager = ThemeManager::shared();
            assert_eq!(interface_icon_pack_id(), None);
            assert_eq!(preferences.interface_icon_pack().as_deref(), Some("tabler"));

            preferences.set_interface_icon_pack(Some("not-a-pack".into()));
            crate::storage::writer::settle();
            for _ in 0..50 {
                glib::MainContext::default().iteration(false);
            }
            assert_eq!(interface_icon_pack_id(), None);
        },
    );
}
