// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::{
    gtk_test,
    widgets::{descendants_of as descendants, settle_until},
};

#[test]
fn a_note_is_saved_when_the_dialog_closes() {
    gtk_test(
        "ui::browser::properties::note::tests::a_note_is_saved_when_the_dialog_closes",
        || {
            let folder = tempfile::tempdir().expect("folder");
            let path = folder.path().join("scan.pdf");
            std::fs::write(&path, "x").expect("file");
            if matches!(note::write(&path, "before"), Err(TagError::Unsupported)) {
                return;
            }
            let widget = section(path.clone());
            let window = gtk::Window::builder().child(&widget).build();
            window.present();
            let text = descendants::<gtk::TextView>(widget.upcast_ref())
                .into_iter()
                .next()
                .expect("note field");
            settle_until(|| text.is_sensitive());
            assert_eq!(text.buffer().char_count(), 6);

            text.buffer().set_text("after");
            window.set_child(gtk::Widget::NONE);
            settle_until(|| note::read(&path).is_ok_and(|note| note == "after"));
            assert_eq!(note::read(&path).expect("note"), "after");
            window.destroy();
        },
    );
}
