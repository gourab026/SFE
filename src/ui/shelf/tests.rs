// SPDX-License-Identifier: MIT

use super::*;
use crate::{
    adapters::{LocalFileSource, LocalOperationProvider, query_file_entry},
    test_support::{gtk_test, widgets::settle_until},
    ui::browser::PeekBehavior,
};

#[test]
fn items_from_several_folders_move_together_and_then_leave_the_shelf() {
    gtk_test(
        "ui::shelf::tests::items_from_several_folders_move_together_and_then_leave_the_shelf",
        || {
            crate::ui::prepare_portal_ui();
            let root = tempfile::tempdir().expect("folders");
            let to = root.path().join("to");
            std::fs::create_dir(&to).expect("folder");
            let files: Vec<_> = ["a", "b"]
                .iter()
                .map(|name| {
                    let folder = root.path().join(name);
                    std::fs::create_dir(&folder).expect("folder");
                    let file = folder.join(format!("{name}.txt"));
                    std::fs::write(&file, name).expect("file");
                    file
                })
                .collect();
            let entry = |path: &std::path::Path| {
                glib::MainContext::default()
                    .block_on(query_file_entry(Location::local(path)))
                    .expect("entry")
            };
            let view = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
            view.set_operation_provider(Rc::new(LocalOperationProvider));
            let window = gtk::Window::builder().child(&view.overlay()).build();
            window.present();
            let shown = view.clone();
            let bar = Bar::new(move || Some(shown.clone()));
            assert!(!bar.widget.get_visible(), "an empty shelf takes no room");

            add(vec![entry(&files[0])]);
            add(vec![entry(&files[0]), entry(&files[1])]);
            assert_eq!(bar.label.text(), "2 items on the shelf");
            view.navigate_location(Location::local(&to));
            settle_until(|| view.browser().active_location() == Some(Location::local(&to)));

            bar.copy.emit_clicked();
            settle_until(|| to.join("a.txt").exists() && to.join("b.txt").exists());
            settle_until(|| !view.browser().has_background_operations());
            assert_eq!(items().len(), 2, "copied items stay");
            for name in ["a.txt", "b.txt"] {
                std::fs::remove_file(to.join(name)).expect("copied file");
            }

            bar.move_here.emit_clicked();
            settle_until(|| items().is_empty());
            assert!(!bar.widget.get_visible());
            assert!(to.join("a.txt").exists() && to.join("b.txt").exists());
            assert!(files.iter().all(|file| !file.exists()));
            window.destroy();
        },
    );
}
