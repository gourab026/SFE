// SPDX-License-Identifier: MIT

use std::{collections::HashMap, sync::Arc};

use super::*;
use crate::services::{
    meaning::Scores,
    search::{
        RefreshTarget, SearchCoverage, SharedIndex, WalkProgress, append_index_items,
        content::rank_related,
    },
};

fn index_with(root: &Path, names: &[&str]) -> Arc<SharedIndex> {
    let index = Arc::new(SharedIndex::new());
    index.refresh.lock().expect("refresh").target =
        RefreshTarget::new(vec![root.to_owned()], false, true, &[]);
    let mut items: Vec<_> = names
        .iter()
        .map(|name| SearchItem::for_test(root.join(name), false))
        .collect();
    append_index_items(&index, &mut items, false, SearchCoverage::default());
    index
}

fn paths(items: &[SearchItem]) -> Vec<String> {
    items
        .iter()
        .map(|item| item.path.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn related_files_are_ranked_marked_and_never_repeat_what_is_shown() {
    let root = Path::new("/home/me");
    let index = index_with(
        root,
        &[
            "invoice_2024.pdf",
            "tax-bill.txt",
            "beach.jpg",
            "Invoice 2024.PDF",
        ],
    );
    let progress = WalkProgress {
        text_matches: vec![SearchItem::for_test(root.join("tax-bill.txt"), false)],
        ..WalkProgress::default()
    };
    let scores = Scores {
        names: HashMap::from([
            ("invoice 2024 pdf".to_owned(), 0.6),
            ("tax bill txt".to_owned(), 0.9),
        ]),
        documents: vec![
            (root.join("Documents/lease.txt"), 0.5),
            (PathBuf::from("/srv/outside.txt"), 0.95),
            (root.join("invoice_2024.pdf"), 0.7),
        ],
    };

    let related = rank_related(scores, &index, &progress);

    assert_eq!(
        paths(&related),
        [
            "/home/me/invoice_2024.pdf",
            "/home/me/Invoice 2024.PDF",
            "/home/me/Documents/lease.txt",
        ],
        "best first; shown and out-of-scope files left out; one row per file"
    );
    assert!(related.iter().all(SearchItem::is_related));
}

#[test]
fn at_most_ten_related_files_are_listed() {
    let root = Path::new("/home/me");
    let names: Vec<String> = (0..15)
        .map(|number| format!("report {number:02}.txt"))
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let index = index_with(root, &refs);
    let scores = Scores {
        names: names
            .iter()
            .map(|name| (crate::services::meaning::name_text(name), 0.5))
            .collect(),
        documents: Vec::new(),
    };
    let related = rank_related(scores, &index, &WalkProgress::default());
    assert_eq!(related.len(), crate::services::meaning::MAX_RELATED);
    assert!(rank_related(Scores::default(), &index, &WalkProgress::default()).is_empty());
}
