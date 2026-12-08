// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::{gtk_test, widgets::settle_until};
use crate::{services::text_recognition, ui::settings::picture_text};

#[test]
fn the_row_offers_the_download_until_the_models_are_there_and_removes_them() {
    gtk_test(
        "ui::settings::model_row::tests::the_row_offers_the_download_until_the_models_are_there_and_removes_them",
        || {
            let root = tempfile::tempdir().expect("models");
            let directory = root.path().join("ocrs");
            let (_, row) = models_row(&picture_text::MODELS, directory.clone());
            assert_eq!(row.actions.shown(), "Download");

            std::fs::create_dir_all(&directory).expect("folder");
            for model in &text_recognition::MODELS {
                let bytes = vec![0_u8; usize::try_from(model.size).expect("size")];
                std::fs::write(directory.join(model.file), bytes).expect("pinned size");
            }
            let (_, row) = models_row(&picture_text::MODELS, directory.clone());
            assert_eq!(row.actions.shown(), "Installed");

            row.actions.remove.emit_clicked();
            settle_until(|| row.actions.shown() == "Download");
            assert!(!text_recognition::is_installed(&directory));
        },
    );
}
