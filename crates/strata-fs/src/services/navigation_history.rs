// SPDX-License-Identifier: MIT

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use gio::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    path_match::{self, Frecency, PathMatcher, PathQuery},
    search::{SearchItem, fold_for_search},
};

const HISTORY_VERSION: u32 = 1;
const MAX_ENTRIES: usize = 1_000;
const MAX_RESULTS: usize = 100;
const MAX_TOTAL_RANK: f64 = 10_000.0;
// Exact names must outrank frecency within the same name-term tier.
const EXACT_NAME_BONUS: i64 = 1 << 24;
const HOUR_SECONDS: u64 = 60 * 60;
const DAY_SECONDS: u64 = 24 * HOUR_SECONDS;
const WEEK_SECONDS: u64 = 7 * DAY_SECONDS;

thread_local! {
    static SHARED_HISTORY: RefCell<std::rc::Weak<NavigationHistory>> = const { RefCell::new(std::rc::Weak::new()) };
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    path: PathBuf,
    rank: f64,
    last_accessed: u64,
}

#[derive(Deserialize, Serialize)]
struct StoredHistory {
    version: u32,
    entries: Vec<StoredEntry>,
}

#[derive(Deserialize, Serialize)]
struct StoredEntry {
    uri: String,
    rank: f64,
    last_accessed: u64,
}

pub struct NavigationHistory {
    path: PathBuf,
    entries: RefCell<Vec<HistoryEntry>>,
    /// Folders another program ranks, such as zoxide, with its own frecency scores.
    external: RefCell<Vec<(PathBuf, f64)>>,
}

impl NavigationHistory {
    pub fn shared() -> Rc<Self> {
        SHARED_HISTORY.with(|shared| {
            if let Some(history) = shared.borrow().upgrade() {
                return history;
            }
            let history = Rc::new(Self::open(default_history_path()));
            shared.replace(Rc::downgrade(&history));
            history
        })
    }

    pub fn open(path: PathBuf) -> Self {
        let entries = match std::fs::read(&path) {
            Ok(contents) => load_entries(&contents),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "folder history could not be read");
                Vec::new()
            }
        };
        Self {
            path,
            entries: RefCell::new(entries),
            external: RefCell::default(),
        }
    }

    /// Replaces the folders another program ranks; jump to folder lists them with SFE's
    /// own, adding the two scores for a folder both know.
    pub fn set_external_folders(&self, folders: Vec<(PathBuf, f64)>) {
        self.external.replace(folders);
    }

    /// Every folder jump to folder can list: path, frecency and SFE's last visit.
    fn candidates(&self, now: u64, excluded: Option<&Path>) -> Vec<(PathBuf, f64, u64)> {
        let mut candidates: Vec<(PathBuf, f64, u64)> = self
            .entries
            .borrow()
            .iter()
            .map(|entry| {
                (
                    entry.path.clone(),
                    frecency_score(entry, now),
                    entry.last_accessed,
                )
            })
            .collect();
        let known: std::collections::HashMap<PathBuf, usize> = candidates
            .iter()
            .enumerate()
            .map(|(index, (path, _, _))| (path.clone(), index))
            .collect();
        for (path, score) in self.external.borrow().iter() {
            match known.get(path) {
                Some(&index) => candidates[index].1 += score,
                None => candidates.push((path.clone(), *score, 0)),
            }
        }
        candidates.retain(|(path, _, _)| Some(path.as_path()) != excluded);
        candidates
    }

    pub fn record(&self, path: &Path) {
        self.record_at(path, unix_time());
    }

    pub fn record_at(&self, path: &Path, now: u64) {
        if !path.is_absolute() {
            return;
        }
        let mut entries = self.entries.borrow_mut();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.path == path) {
            entry.rank += 1.0;
            entry.last_accessed = now;
        } else {
            entries.push(HistoryEntry {
                path: path.to_path_buf(),
                rank: 1.0,
                last_accessed: now,
            });
        }
        age_entries(&mut entries);
        prune_entries(&mut entries, now);
        let entries = entries.clone();
        crate::storage::writer::save_produced(
            self.path.clone(),
            crate::storage::writer::Policy::State,
            "folder history could not be saved",
            move || stored_entries(&entries),
        );
    }

    pub fn frecency_within(&self, root: &Path) -> Frecency {
        self.frecency_within_at(root, unix_time())
    }

    fn frecency_within_at(&self, root: &Path, now: u64) -> Frecency {
        Frecency::within(
            root,
            self.entries
                .borrow()
                .iter()
                .map(|entry| (entry.path.clone(), frecency_score(entry, now))),
        )
    }

    pub fn search(&self, query: &str) -> Vec<SearchItem> {
        self.search_at(query, unix_time())
    }

    pub fn search_excluding(&self, query: &str, excluded: Option<&Path>) -> Vec<SearchItem> {
        self.search_at_excluding(query, unix_time(), excluded)
    }

    fn search_at(&self, query: &str, now: u64) -> Vec<SearchItem> {
        self.search_at_excluding(query, now, None)
    }

    fn search_at_excluding(
        &self,
        query: &str,
        now: u64,
        excluded: Option<&Path>,
    ) -> Vec<SearchItem> {
        let query = query.trim();
        let exact_name = fold_for_search(query);
        let mut matcher = HistoryMatcher::new(query);
        let mut matches = self
            .candidates(now, excluded)
            .into_iter()
            .filter_map(|(path, frecency, last_accessed)| {
                let item = SearchItem::for_history(path);
                let (tier, text) = matcher.score(&item)?;
                let score = match text {
                    None => (frecency * 1_000.0) as i64,
                    Some(text) => {
                        let frecency_bonus =
                            (frecency.max(0.0).ln_1p() * 256.0).min(2_000.0) as i64;
                        let exact = if item.name_is(&exact_name) {
                            EXACT_NAME_BONUS
                        } else {
                            0
                        };
                        path_match::rank(text, frecency_bonus + exact)
                    }
                };
                Some(((tier, score), last_accessed, item))
            })
            .collect::<Vec<_>>();
        matches.sort_unstable_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| right.1.cmp(&left.1))
                .then_with(|| left.2.path.cmp(&right.2.path))
        });
        matches
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(_, _, item)| item)
            .collect()
    }

    pub fn recent_excluding(&self, query: &str, excluded: Option<&Path>) -> Vec<SearchItem> {
        let mut matcher = HistoryMatcher::new(query);
        let mut matches = self
            .entries
            .borrow()
            .iter()
            .filter(|entry| Some(entry.path.as_path()) != excluded)
            .filter_map(|entry| {
                let item = SearchItem::for_history(entry.path.clone());
                matcher.score(&item)?;
                Some((entry.last_accessed, item))
            })
            .collect::<Vec<_>>();
        matches.sort_unstable_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.path.cmp(&right.1.path))
        });
        matches
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(_, item)| item)
            .collect()
    }
}

/// Which kind of match a folder made; exact matches always list before forgiven ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MatchTier {
    Forgiven,
    Exact,
}

#[derive(Default)]
struct HistoryMatcher {
    exact: Option<PathMatcher>,
    forgiving: Option<PathMatcher>,
}

impl HistoryMatcher {
    fn new(query: &str) -> Self {
        let query = query.trim();
        if query.is_empty() {
            return Self::default();
        }
        let parsed = PathQuery::parse(query);
        Self {
            exact: Some(PathMatcher::new(&parsed)),
            forgiving: parsed.forgiving().map(|query| PathMatcher::new(&query)),
        }
    }

    fn score(&mut self, item: &SearchItem) -> Option<(MatchTier, Option<path_match::TextScore>)> {
        let Some(exact) = &mut self.exact else {
            return Some((MatchTier::Exact, None));
        };
        if let Some(score) = item.path_score(exact) {
            return Some((MatchTier::Exact, Some(score)));
        }
        let score = item.path_score(self.forgiving.as_mut()?)?;
        Some((MatchTier::Forgiven, Some(score)))
    }
}

fn default_history_path() -> PathBuf {
    glib::user_state_dir()
        .join(strata_core::product::DIR_NAME)
        .join("navigation-history.json")
}

fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn frecency_score(entry: &HistoryEntry, now: u64) -> f64 {
    let age = now.saturating_sub(entry.last_accessed);
    let multiplier = if age < HOUR_SECONDS {
        4.0
    } else if age < DAY_SECONDS {
        2.0
    } else if age < WEEK_SECONDS {
        0.5
    } else {
        0.25
    };
    entry.rank * multiplier
}

fn age_entries(entries: &mut Vec<HistoryEntry>) {
    let total_rank = entries.iter().map(|entry| entry.rank).sum::<f64>();
    if total_rank <= MAX_TOTAL_RANK {
        return;
    }
    let factor = 0.9 * MAX_TOTAL_RANK / total_rank;
    for entry in entries.iter_mut() {
        entry.rank *= factor;
    }
    entries.retain(|entry| entry.rank >= 1.0);
}

fn prune_entries(entries: &mut Vec<HistoryEntry>, now: u64) {
    if entries.len() <= MAX_ENTRIES {
        return;
    }
    entries.sort_unstable_by(|left, right| {
        frecency_score(right, now)
            .total_cmp(&frecency_score(left, now))
            .then_with(|| right.last_accessed.cmp(&left.last_accessed))
    });
    entries.truncate(MAX_ENTRIES);
}

fn load_entries(contents: &[u8]) -> Vec<HistoryEntry> {
    let Ok(stored) = serde_json::from_slice::<StoredHistory>(contents) else {
        return Vec::new();
    };
    if stored.version != HISTORY_VERSION {
        return Vec::new();
    }
    let mut entries = Vec::<HistoryEntry>::new();
    for stored in stored.entries {
        if !stored.rank.is_finite() || stored.rank <= 0.0 {
            continue;
        }
        let Some(path) = gio::File::for_uri(&stored.uri).path() else {
            continue;
        };
        if !path.is_absolute() {
            continue;
        }
        if let Some(existing) = entries.iter_mut().find(|entry| entry.path == path) {
            existing.rank += stored.rank;
            existing.last_accessed = existing.last_accessed.max(stored.last_accessed);
        } else {
            entries.push(HistoryEntry {
                path,
                rank: stored.rank,
                last_accessed: stored.last_accessed,
            });
        }
    }
    prune_entries(&mut entries, unix_time());
    entries
}

fn stored_entries(entries: &[HistoryEntry]) -> std::io::Result<Vec<u8>> {
    let stored = StoredHistory {
        version: HISTORY_VERSION,
        entries: entries
            .iter()
            .map(|entry| StoredEntry {
                uri: gio::File::for_path(&entry.path).uri().to_string(),
                rank: entry.rank,
                last_accessed: entry.last_accessed,
            })
            .collect(),
    };
    serde_json::to_vec(&stored).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests;
