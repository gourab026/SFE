// SPDX-License-Identifier: MIT

use std::time::Duration;

use super::*;
use crate::test_support::gtk_test;

fn settle_until(done: impl Fn() -> bool) {
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() && std::time::Instant::now() < deadline {
        crate::storage::writer::settle();
        context.iteration(false);
    }
}

fn fake_install(directory: &std::path::Path, pack: &IconPack) {
    let folder = directory.join(&pack.id);
    std::fs::create_dir_all(&folder).expect("pack folder");
    for (name, icon) in &pack.icons {
        let bytes = vec![b' '; usize::try_from(icon.size).expect("size")];
        std::fs::write(folder.join(format!("{name}.svg")), bytes).expect("pinned size");
    }
}

#[test]
fn choosing_and_removing_a_pack_updates_the_saved_choice_and_every_row() {
    gtk_test(
        "ui::settings::theme::icon_packs::tests::choosing_and_removing_a_pack_updates_the_saved_choice_and_every_row",
        || {
            let directory = tempfile::tempdir().expect("packs");
            let tabler = icon_packs::pack("tabler").expect("Tabler");
            fake_install(directory.path(), tabler);
            let preferences = PreferenceManager::shared();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let rows = icon_pack_rows(
                &content,
                &preferences,
                directory.path().to_path_buf(),
                icon_packs::packs(),
            );
            let lucide = rows
                .iter()
                .find(|row| row.pack.is_none())
                .expect("Lucide")
                .clone();
            let pack = rows
                .iter()
                .find(|row| row.id() == Some("tabler"))
                .expect("Tabler row")
                .clone();
            assert_eq!(lucide.actions.shown(), "In use");
            assert_eq!(pack.actions.shown(), "Use");

            pack.actions.main.emit_clicked();
            assert_eq!(preferences.interface_icon_pack().as_deref(), Some("tabler"));
            assert_eq!(pack.actions.shown(), "In use");
            assert_eq!(lucide.actions.shown(), "Use");

            pack.actions.remove.emit_clicked();
            settle_until(|| pack.actions.shown() == "Download");
            assert!(!icon_packs::is_installed(tabler, directory.path()));
            assert_eq!(preferences.interface_icon_pack(), None);
            assert_eq!(lucide.actions.shown(), "In use");
            assert_eq!(
                pack.detail.text(),
                "Removed. The interface icons are back to Lucide."
            );
        },
    );
}

#[test]
fn downloading_the_pack_already_chosen_applies_it_without_a_restart() {
    gtk_test(
        "ui::settings::theme::icon_packs::tests::downloading_the_pack_already_chosen_applies_it_without_a_restart",
        || {
            let preferences = PreferenceManager::shared();
            preferences.set_interface_icon_pack(Some("tabler".into()));
            let _themes = crate::ui::theme::ThemeManager::shared();
            assert_eq!(
                crate::assets::interface_icon_pack_id(),
                None,
                "nothing downloaded yet"
            );

            let folder = icon_packs::directory().join("tabler");
            std::fs::create_dir_all(&folder).expect("pack folder");
            std::fs::write(
                folder.join("x.svg"),
                include_bytes!("../../../theme/icon_pack/tabler-x.svg"),
            )
            .expect("pinned icon");
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let rows = icon_pack_rows(
                &content,
                &preferences,
                icon_packs::directory(),
                icon_packs::packs(),
            );
            let pack = rows
                .iter()
                .find(|row| row.id() == Some("tabler"))
                .expect("Tabler row");
            pack.finish(Ok(()));
            settle_until(|| crate::assets::interface_icon_pack_id().is_some());
            assert_eq!(
                crate::assets::interface_icon_pack_id().as_deref(),
                Some("tabler")
            );
        },
    );
}

#[test]
fn searching_does_not_bring_back_the_packs_a_pixel_theme_replaces() {
    gtk_test(
        "ui::settings::theme::icon_packs::tests::searching_does_not_bring_back_the_packs_a_pixel_theme_replaces",
        || {
            let directory = tempfile::tempdir().expect("packs");
            let themes = crate::ui::theme::ThemeManager::shared();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            icon_pack_rows(
                &content,
                &PreferenceManager::shared(),
                directory.path().to_path_buf(),
                icon_packs::packs(),
            );
            let list = content
                .last_child()
                .and_then(|group| group.last_child())
                .expect("pack list");
            let clear_search = || {
                let state = super::super::super::search::State::default();
                super::super::super::search::apply(&content, &state);
            };
            themes.select_theme("8bit-dark");
            clear_search();
            assert!(!list.is_visible());
            themes.select_theme("tokyo-night");
            clear_search();
            assert!(list.is_visible());
        },
    );
}
