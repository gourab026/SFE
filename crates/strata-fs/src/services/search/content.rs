// SPDX-License-Identifier: MIT

//! Files a tree search finds by what is in them rather than by their name:
//! pictures by their text, and files by their meaning.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use super::{SearchItem, SharedIndex, WalkProgress};
use crate::services::{meaning, picture_text};

/// Pictures in this index's scope whose text matches and whose name did not.
pub(super) fn picture_text_matches(
    index: &SharedIndex,
    progress: &WalkProgress,
) -> Vec<SearchItem> {
    let store = picture_text::store();
    if !store.is_enabled() {
        return Vec::new();
    }
    let scope = index.scope();
    let named: HashSet<&Path> = progress
        .matches
        .iter()
        .map(|(_, item)| item.path.as_path())
        .collect();
    let filters = progress.filters.resolve();
    let admits =
        |path: &Path| !named.contains(path) && scope.admits_path(path) && filters.admits_file(path);
    store
        .search(
            &progress.normalized_query,
            admits,
            picture_text::MAX_TEXT_MATCHES,
        )
        .into_iter()
        .filter_map(|(path, line)| {
            let root = scope.roots.iter().find(|root| path.starts_with(root))?;
            Some(SearchItem::for_text_match(path, root, line))
        })
        .collect()
}

/// Up to `meaning::MAX_RELATED` files in this index's scope whose name or
/// content is about the query, best first, leaving out files already shown.
pub(super) fn related_matches(index: &SharedIndex, progress: &WalkProgress) -> Vec<SearchItem> {
    let store = meaning::store();
    let query = progress.normalized_query.trim();
    if !store.is_enabled() || query.chars().count() < meaning::MIN_QUERY_CHARS {
        return Vec::new();
    }
    let Some(vector) = meaning::embed_query(query) else {
        return Vec::new();
    };
    rank_related(store.score(&vector), index, progress)
}

/// The best-scored files in scope that are not already shown.
pub(super) fn rank_related(
    scores: meaning::Scores,
    index: &SharedIndex,
    progress: &WalkProgress,
) -> Vec<SearchItem> {
    if scores.is_empty() {
        return Vec::new();
    }
    let shown: HashSet<&Path> = progress
        .matches
        .iter()
        .map(|(_, item)| item.path.as_path())
        .chain(progress.text_matches.iter().map(|item| item.path.as_path()))
        .collect();
    let mut found: HashMap<PathBuf, (f32, SearchItem)> = HashMap::new();
    if !scores.names.is_empty() {
        let state = index
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for item in &state.items {
            if let Some(&score) = scores.names.get(&meaning::name_text(&item.name))
                && !shown.contains(item.path.as_path())
            {
                keep_best(&mut found, score, item);
            }
        }
    }
    let scope = index.scope();
    for (path, score) in scores.documents {
        if shown.contains(path.as_path()) || !scope.admits_path(&path) {
            continue;
        }
        if let Some(root) = scope.roots.iter().find(|root| path.starts_with(root)) {
            let item = SearchItem::for_related_document(path.clone(), root);
            keep_best(&mut found, score, &item);
        }
    }
    let mut ranked: Vec<_> = found.into_values().collect();
    ranked.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| left.1.path.cmp(&right.1.path))
    });
    let filters = progress.filters.resolve();
    ranked
        .into_iter()
        .filter(|(_, item)| filters.admits_file(&item.path))
        .take(meaning::MAX_RELATED)
        .map(|(_, item)| item.into_related())
        .collect()
}

fn keep_best(found: &mut HashMap<PathBuf, (f32, SearchItem)>, score: f32, item: &SearchItem) {
    let better = found.get(&item.path).is_none_or(|(kept, _)| score > *kept);
    if better {
        found.insert(item.path.clone(), (score, item.clone()));
    }
}
