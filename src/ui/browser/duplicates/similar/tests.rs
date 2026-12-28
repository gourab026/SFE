// SPDX-License-Identifier: MIT

use super::*;
use crate::{
    services::duplicates,
    test_support::{
        gtk_test,
        widgets::{descendants_of, settle_until},
    },
};

#[test]
fn only_chosen_photos_that_did_not_change_go_to_the_trash() {
    gtk_test(
        "ui::browser::duplicates::similar::tests::only_chosen_photos_that_did_not_change_go_to_the_trash",
        || {
            let folder = tempfile::tempdir().expect("folder");
            let root = folder.path().to_path_buf();
            for name in ["a.jpg", "b.jpg", "c.jpg"] {
                std::fs::write(root.join(name), "photo").expect("photo");
            }
            let found = duplicates::scan(&root, &AtomicBool::new(false), &mut |_| {});
            let copies = found.expect("scan").groups.remove(0).copies;
            let view = SimilarView::new(root.clone(), gtk::Button::new());
            view.show(Report {
                groups: vec![copies],
                ..Report::default()
            });
            assert_eq!(view.status.text(), "1 group of similar photos.");
            let checks = descendants_of::<gtk::CheckButton>(view.widget.upcast_ref());
            assert_eq!(checks.len(), 3);
            assert!(checks.iter().all(|check| !check.is_active()));
            assert!(!view.trash.is_sensitive());

            checks[0].set_active(true);
            checks[1].set_active(true);
            assert!(view.trash.is_sensitive());
            std::fs::write(root.join("b.jpg"), "edited since").expect("edit");
            let trashed = Rc::new(RefCell::new(None));
            let received = trashed.clone();
            view.confirm(move |paths| {
                received.replace(Some(paths));
            });
            settle_until(|| trashed.borrow().is_some());
            assert_eq!(trashed.take(), Some(vec![root.join("a.jpg")]));
        },
    );
}
