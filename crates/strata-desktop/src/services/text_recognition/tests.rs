// SPDX-License-Identifier: MIT

use std::fs;

use super::*;
use crate::services::pinned_download;

#[test]
fn models_are_pinned_and_counted_only_when_complete() {
    for model in &MODELS {
        assert!(model.url.starts_with("https://"), "{}", model.url);
        assert!(pinned_download::is_sha256(model.sha256), "{}", model.file);
    }
    let directory = tempfile::tempdir().expect("models");
    assert!(!is_installed(directory.path()));
    fs::write(
        directory.path().join(DETECTION.file),
        vec![0; DETECTION.size as usize],
    )
    .expect("one");
    assert!(!is_installed(directory.path()));
    fs::write(directory.path().join(RECOGNITION.file), b"partial").expect("partial");
    assert!(!is_installed(directory.path()));
    fs::write(
        directory.path().join(RECOGNITION.file),
        vec![0; RECOGNITION.size as usize],
    )
    .expect("two");
    assert!(is_installed(directory.path()));
    remove(directory.path()).expect("removed");
    remove(directory.path()).expect("already gone");
    assert!(!is_installed(directory.path()));
}

#[test]
fn recognition_needs_the_models_and_a_readable_picture() {
    let directory = tempfile::tempdir().expect("models");
    let picture = directory.path().join("note.png");
    assert!(matches!(
        recognize(directory.path(), &picture),
        Err(RecognitionError::NotInstalled)
    ));
    for model in &MODELS {
        fs::write(
            directory.path().join(model.file),
            vec![0; model.size as usize],
        )
        .expect("model");
    }
    fs::write(&picture, b"not a picture").expect("picture");
    assert!(matches!(
        recognize(directory.path(), &picture),
        Err(RecognitionError::Unreadable(_))
    ));
    image::RgbImage::new(8, 8).save(&picture).expect("png");
    assert!(matches!(
        recognize(directory.path(), &picture),
        Err(RecognitionError::Failed(_))
    ));
}

/// Needs the real models: `STRATA_OCR_MODELS=<directory> cargo test -- --ignored`.
#[test]
#[ignore = "needs the downloaded Ocrs models"]
fn recognizes_rendered_text_with_the_real_models() {
    let models = PathBuf::from(std::env::var_os("STRATA_OCR_MODELS").expect("STRATA_OCR_MODELS"));
    let picture =
        PathBuf::from(std::env::var_os("STRATA_OCR_PICTURE").expect("STRATA_OCR_PICTURE"));
    let text = recognize(&models, &picture).expect("recognized");
    assert!(text.to_lowercase().contains("strata"), "{text}");
}
