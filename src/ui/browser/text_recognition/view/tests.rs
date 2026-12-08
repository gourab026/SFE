// SPDX-License-Identifier: MIT

use std::{cell::Cell, rc::Rc};

use super::*;
use crate::test_support::{gtk_test, widgets::settle_until};

#[test]
fn failures_explain_themselves_and_leave_nothing_to_copy() {
    gtk_test(
        "ui::browser::text_recognition::view::tests::failures_explain_themselves_and_leave_nothing_to_copy",
        || {
            let root = tempfile::tempdir().expect("files");
            let models = root.path().join("models");
            let picture = root.path().join("scan.png");
            std::fs::write(&picture, b"not a picture").expect("picture");
            for (install, expected) in [
                (false, "The text recognition models are not downloaded."),
                (true, "Could not read the picture: "),
            ] {
                if install {
                    std::fs::create_dir_all(&models).expect("folder");
                    for model in &text_recognition::MODELS {
                        let bytes = vec![0_u8; usize::try_from(model.size).expect("size")];
                        std::fs::write(models.join(model.file), bytes).expect("model");
                    }
                }
                let view = RecognitionView::new();
                let reported = Rc::new(Cell::new(None));
                let seen = reported.clone();
                view.start(models.clone(), picture.clone(), move |found| {
                    seen.set(Some(found))
                });
                settle_until(|| reported.get().is_some());
                assert_eq!(reported.get(), Some(false));
                assert!(
                    view.summary.text().starts_with(expected),
                    "{}",
                    view.summary.text()
                );
                assert!(!view.scroll.is_visible());
            }
        },
    );
}
