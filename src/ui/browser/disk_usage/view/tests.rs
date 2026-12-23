// SPDX-License-Identifier: MIT

use std::cell::RefCell;

use super::*;

fn click(view: &UsageView, position: usize) {
    let row = view
        .list
        .observe_children()
        .item(position as u32)
        .and_downcast::<gtk::Button>()
        .expect("a listed row");
    row.emit_clicked();
}

#[test]
fn folders_open_in_place_and_a_file_is_shown_in_its_folder() {
    crate::test_support::gtk_test(
        "ui::browser::disk_usage::view::tests::folders_open_in_place_and_a_file_is_shown_in_its_folder",
        || {
            let folder = tempfile::tempdir().expect("folder");
            let inner = folder.path().join("inner");
            std::fs::create_dir(&inner).expect("subfolder");
            let noise: Vec<u8> = (0..3_000_000).map(|index| (index % 251) as u8).collect();
            std::fs::write(inner.join("big.bin"), noise).expect("large file");
            let left = Rc::new(RefCell::new(Vec::new()));
            let seen = left.clone();
            let title = gtk::Label::new(None);
            let view = UsageView::new(folder.path().to_owned(), title, move |location, is_file| {
                seen.borrow_mut().push((location, is_file));
            });
            view.start();
            let context = glib::MainContext::default();
            while view.report.borrow().is_none() {
                context.iteration(true);
            }

            click(&view, 0);
            view.open_folder();
            click(&view, 0);
            view.up.emit_clicked();
            view.open_folder();

            assert_eq!(
                *left.borrow(),
                [
                    (Location::local(&inner), false),
                    (Location::local(inner.join("big.bin")), true),
                    (Location::local(folder.path()), false),
                ]
            );
        },
    );
}
