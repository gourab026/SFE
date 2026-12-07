// SPDX-License-Identifier: MIT

use std::time::Duration;

use super::video::{pump, wait_until};
use super::*;

fn menu_rows(preview: &PreviewDrawer) -> usize {
    let rows = preview
        .state
        .open_with
        .popover()
        .and_then(|popover| popover.child())
        .and_downcast::<gtk::ScrolledWindow>()
        .and_then(|scroll| scroll.child())
        .and_downcast::<gtk::Viewport>()
        .and_then(|viewport| viewport.child())
        .expect("open with rows");
    std::iter::successors(rows.first_child(), gtk::Widget::next_sibling).count()
}

#[test]
fn open_with_lists_the_previewed_file_once_per_opening() {
    crate::test_support::gtk_test(
        "ui::preview::tests::open_with::open_with_lists_the_previewed_file_once_per_opening",
        || {
            let folder = tempfile::tempdir().expect("open with folder");
            let path = folder.path().join("notes.txt");
            std::fs::write(&path, b"notes").expect("previewed file");
            let preview = PreviewDrawer::new(Rc::new(Provider::default()), true);
            let browser = Browser::new(Rc::new(EmptySource));
            preview.observe_browser(&browser);
            let view = crate::ui::browser::BrowserView::new(
                Rc::new(EmptySource),
                crate::ui::browser::PeekBehavior::default(),
            );
            let window = gtk::Window::builder()
                .default_width(900)
                .default_height(500)
                .build();
            let split = gtk::Paned::new(gtk::Orientation::Horizontal);
            let content = gtk::Paned::new(gtk::Orientation::Horizontal);
            content.set_end_child(Some(&view.widget()));
            split.set_start_child(Some(&content));
            split.set_end_child(Some(&preview.widget()));
            window.set_child(Some(&split));
            preview.attach_split(&split, &content, &view, None);
            window.present();
            let mut notes = entry("notes.txt");
            notes.location = Location::local(&path);
            preview.show(notes, None);
            preview.state.open.set_sensitive(true);
            let menu = preview.state.open_with.clone();
            wait_until("the open with button", || menu.is_mapped());

            // The first opening is closed before its applications are listed.
            menu.popup();
            menu.popdown();
            menu.popup();
            wait_until("the applications", || menu_rows(&preview) > 0);
            pump(Duration::from_millis(300));
            let listed = menu_rows(&preview);

            menu.popdown();
            menu.popup();
            wait_until("the applications again", || menu_rows(&preview) == listed);
            pump(Duration::from_millis(300));
            assert_eq!(menu_rows(&preview), listed, "reopening lists each row once");
            window.destroy();
        },
    );
}
