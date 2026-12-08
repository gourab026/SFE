// SPDX-License-Identifier: MIT

use std::fs;

use strata_fs::services::meaning::{MIN_SIMILARITY, name_text};

use super::*;
use crate::services::pinned_download;

#[test]
fn the_model_is_pinned_to_one_revision_and_counted_only_when_complete() {
    for model in &MODELS {
        assert!(
            model.url.starts_with("https://huggingface.co/"),
            "{}",
            model.url
        );
        assert!(model.url.contains(REVISION), "{}", model.url);
        assert!(pinned_download::is_sha256(model.sha256), "{}", model.file);
    }
    let directory = tempfile::tempdir().expect("models");
    assert!(!is_installed(directory.path()));
    fs::write(directory.path().join(TOKENIZER_FILE.file), b"partial").expect("partial");
    assert!(!is_installed(directory.path()));
    let embedder = SentenceEmbedder::new(directory.path().to_owned());
    assert!(embedder.embed(&["tax bill"]).is_err(), "not installed");
    remove(directory.path()).expect("removed");
    remove(directory.path()).expect("already gone");
}

#[test]
fn text_is_normalized_the_way_the_model_expects() {
    assert_eq!(
        model_text("Éclair ΣΊΣΥΦΟΣ İstanbul"),
        "eclair σισυφοσ istanbul"
    );
    assert_eq!(model_text("e\u{301}"), "e");
    assert!(!model_text("শ্রীকান্ত").contains('\u{9cd}'));
    assert_eq!(
        guarded::<()>(|| panic!("tokenizer bug")),
        Err("The tokenizer could not read this text.".to_owned())
    );
}

fn similarity(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

/// Needs the real model: `SFE_MEANING_MODEL_DIR=/path/to/minilm cargo test …`.
#[test]
fn the_real_model_ranks_related_text_above_the_cutoff_and_unrelated_text_below() {
    let Some(directory) = std::env::var_os("SFE_MEANING_MODEL_DIR") else {
        return;
    };
    let embedder = SentenceEmbedder::new(PathBuf::from(directory));
    let texts = [
        "tax bill",
        "invoice for 2024 taxes",
        &name_text("invoice_2024.pdf"),
        "holiday photos from the beach",
        &name_text("rust_compiler_notes.md"),
    ];
    let vectors = embedder.embed(&texts).expect("embedded");
    let query = &vectors[0];
    assert!(similarity(query, &vectors[1]) > 0.5);
    assert!(similarity(query, &vectors[2]) >= MIN_SIMILARITY);
    assert!(similarity(query, &vectors[3]) < MIN_SIMILARITY);
    assert!(similarity(query, &vectors[4]) < MIN_SIMILARITY);

    let pieces = [
        "e\u{301}clair",
        "श्रीकांत",
        "শ্রীকান্ত",
        "ΣΊΣΥΦΟΣ",
        "quarterly_reconciliation",
    ];
    assert_eq!(embedder.embed(&pieces).expect("split words").len(), 5);
    let accented = embedder.embed(&["Éclair", "eclair"]).expect("accents");
    assert!(
        similarity(&accented[0], &accented[1]) > 0.99,
        "same text once normalized"
    );
    let bengali = "শ্রীকান্ত ".repeat(300);
    assert!(
        !embedder
            .embed_chunks(&bengali, 3)
            .expect("chunks")
            .is_empty()
    );
    let letter = "Dear customer, please find attached the invoice for your 2024 tax return preparation. Payment is due within 30 days.";
    let chunks = embedder.embed_chunks(letter, 3).expect("letter");
    assert_eq!(chunks.len(), 1);
    assert!(similarity(query, &chunks[0]) >= MIN_SIMILARITY);
    let long = "The quarterly report lists the services provided this year. ".repeat(80);
    assert_eq!(embedder.embed_chunks(&long, 3).expect("long").len(), 3);
}
