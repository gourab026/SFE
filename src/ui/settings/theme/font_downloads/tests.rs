// SPDX-License-Identifier: MIT

use std::time::Duration;

use super::*;
use crate::test_support::gtk_test;

fn settle_until(done: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() && std::time::Instant::now() < deadline {
        crate::storage::writer::settle();
        context.iteration(false);
    }
}

fn fake_install(directory: &std::path::Path, font: &CatalogFont) {
    std::fs::create_dir_all(directory).expect("catalog folder");
    for file in &font.files {
        let bytes = vec![0_u8; usize::try_from(file.size).expect("size")];
        std::fs::write(directory.join(&file.file), bytes).expect("pinned size");
    }
}

#[test]
fn removing_the_chosen_downloaded_font_resets_the_interface_font() {
    gtk_test(
        "ui::settings::theme::font_downloads::tests::removing_the_chosen_downloaded_font_resets_the_interface_font",
        || {
            let root = tempfile::tempdir().expect("fonts");
            let directory = root.path().join("catalog");
            let fonts = font_catalog::catalog();
            let chosen = fonts.iter().find(|font| font.id == "vt323").expect("VT323");
            let other = fonts
                .iter()
                .find(|font| font.id == "silkscreen")
                .expect("Silkscreen");
            fake_install(&directory, chosen);
            fake_install(&directory, other);
            let preferences = PreferenceManager::shared();
            preferences.set_interface_font(Some(chosen.family.clone()));
            let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let rows = font_downloads(&group, &preferences, directory.clone(), fonts);
            let row = |font: &CatalogFont| {
                rows.iter()
                    .find(|row| row.font.id == font.id)
                    .expect("row")
                    .clone()
            };
            let (chosen_row, other_row) = (row(chosen), row(other));
            assert_eq!(chosen_row.actions.shown(), "Installed");

            other_row.actions.remove.emit_clicked();
            settle_until(|| other_row.actions.shown() == "Download");
            assert!(!font_catalog::is_installed(other, &directory));
            assert_eq!(
                preferences.interface_font().as_deref(),
                Some(chosen.family.as_str())
            );

            chosen_row.actions.remove.emit_clicked();
            settle_until(|| chosen_row.actions.shown() == "Download");
            assert!(!font_catalog::is_installed(chosen, &directory));
            assert_eq!(preferences.interface_font(), None);
            assert_eq!(
                chosen_row.detail.text(),
                "Removed. The interface font is back to the default."
            );
        },
    );
}
