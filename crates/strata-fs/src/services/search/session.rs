// SPDX-License-Identifier: MIT
//! The query worker behind each `SearchHandle`.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::Duration,
};

use super::{
    IndexState, MAX_INDEX_ENTRIES, QueryRequest, RESULT_LIMIT, SearchCommand, SearchCoverage,
    SearchEvent, SearchHandle, SearchItem, SharedIndex, WalkProgress, content,
    filtered::FilterPass,
    fold_for_search,
    scoring::{SearchScorer, insert_match_with_limit, score_index_with_limit},
};

pub(super) fn start_search_session(
    index: Arc<SharedIndex>,
    scorer: SearchScorer,
) -> (SearchHandle, Receiver<SearchEvent>) {
    start_session(index, scorer, false)
}

/// Also lists files found by their text or meaning, when those are turned on.
pub(super) fn start_tree_search_session(
    index: Arc<SharedIndex>,
    scorer: SearchScorer,
) -> (SearchHandle, Receiver<SearchEvent>) {
    start_session(index, scorer, true)
}

fn start_session(
    index: Arc<SharedIndex>,
    scorer: SearchScorer,
    finds_by_content: bool,
) -> (SearchHandle, Receiver<SearchEvent>) {
    let (command_sender, command_receiver) = mpsc::channel();
    let (event_sender, event_receiver) = mpsc::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let subscriber_id = index.subscribe(command_sender.clone());
    let worker_cancelled = cancelled.clone();
    let newest = Arc::new(AtomicUsize::new(0));
    let worker_newest = newest.clone();
    let worker_index = index.clone();
    let worker = std::thread::Builder::new()
        .name("strata-search-query".into())
        .spawn(move || {
            let mut worker = QueryWorker::new(&worker_index, &event_sender, &scorer);
            worker.finds_by_content = finds_by_content;
            let superseded = |number| {
                worker_cancelled.load(Ordering::Acquire)
                    || worker_newest.load(Ordering::Acquire) != number
            };
            worker.superseded = Some(&superseded);
            run_search_session(worker, &worker_cancelled, &command_receiver);
        });
    if let Err(error) = worker {
        tracing::error!(%error, "search query worker failed to start");
    }
    let _initial = command_sender.send(SearchCommand::IndexChanged);
    (
        SearchHandle {
            cancelled,
            commands: command_sender,
            index,
            subscriber_id,
            newest,
        },
        event_receiver,
    )
}

/// The newest query among queued commands, and whether the index changed meanwhile.
fn drain_commands(
    first: SearchCommand,
    commands: &Receiver<SearchCommand>,
) -> (Option<QueryRequest>, bool) {
    let mut next_query = None;
    let mut index_changed = false;
    for command in std::iter::once(first).chain(commands.try_iter()) {
        match command {
            SearchCommand::Query(request) => next_query = Some(request),
            SearchCommand::IndexChanged => index_changed = true,
        }
    }
    (next_query, index_changed)
}

/// Scores one session's query against the shared index as either changes.
struct QueryWorker<'a> {
    index: &'a SharedIndex,
    events: &'a Sender<SearchEvent>,
    scorer: &'a SearchScorer,
    progress: WalkProgress,
    indexed_items: usize,
    revision: usize,
    /// Set for the search window's tree search, which also lists files found
    /// by their text or meaning.
    finds_by_content: bool,
    /// Whether a newer search than the numbered one waits.
    superseded: Option<&'a (dyn Fn(usize) -> bool + Sync)>,
}

/// Index items whose names fit the filters, before their metadata is read.
struct FilterCandidates {
    items: Vec<(i64, SearchItem)>,
    replace: bool,
}

impl<'a> QueryWorker<'a> {
    fn new(
        index: &'a SharedIndex,
        events: &'a Sender<SearchEvent>,
        scorer: &'a SearchScorer,
    ) -> Self {
        Self {
            index,
            events,
            scorer,
            progress: WalkProgress::default(),
            indexed_items: 0,
            revision: 0,
            finds_by_content: false,
            superseded: None,
        }
    }

    fn rescore(&mut self, items: &[SearchItem], lists: bool) {
        self.progress.matches = if !lists {
            Vec::new()
        } else {
            score_index_with_limit(
                items,
                &self.progress.normalized_query,
                self.scorer,
                self.progress.limit,
            )
        };
    }

    fn score_new_items(&mut self, items: &[SearchItem]) {
        let mut scorer = self.scorer.prepare(&self.progress.normalized_query);
        for item in &items[self.indexed_items..] {
            if let Some(score) = scorer.score(item) {
                insert_match_with_limit(
                    &mut self.progress.matches,
                    score,
                    item,
                    self.progress.limit,
                );
            }
        }
    }

    fn lists(&self) -> bool {
        !self.progress.normalized_query.is_empty()
            || !self.progress.filters.is_empty()
            || self.scorer.lists_without_query()
    }

    fn filter_pass(&self) -> FilterPass<'_> {
        FilterPass {
            filters: self.progress.filters.resolve(),
            normalized_query: &self.progress.normalized_query,
            scorer: self.scorer,
            limit: self.progress.limit,
        }
    }

    fn filter_candidates(&mut self, state: &IndexState, query_changed: bool) -> FilterCandidates {
        let replace = query_changed || self.revision != state.revision;
        let unseen = if replace { 0 } else { self.indexed_items };
        let items = self.filter_pass().candidates(&state.items[unseen..]);
        self.revision = state.revision;
        self.indexed_items = state.items.len();
        FilterCandidates { items, replace }
    }

    /// Reads the candidates' metadata; false when a newer search made that pointless.
    fn keep_fitting(&mut self, candidates: FilterCandidates) -> bool {
        let kept = if candidates.replace {
            Vec::new()
        } else {
            std::mem::take(&mut self.progress.matches)
        };
        let number = self.progress.number;
        let superseded = || self.superseded.is_some_and(|superseded| superseded(number));
        let Some(matches) = self
            .filter_pass()
            .merge(kept, candidates.items, &superseded)
        else {
            return false;
        };
        self.progress.matches = matches;
        true
    }

    /// Rescores when the query or snapshot changed, otherwise scores only appended items.
    fn update_matches(&mut self, state: &IndexState, query_changed: bool, index_changed: bool) {
        let lists = self.lists();
        let stale = query_changed || self.revision != state.revision;
        let extends_beyond_first_page = index_changed && self.progress.limit > RESULT_LIMIT;
        if stale || extends_beyond_first_page {
            self.rescore(&state.items, lists);
        } else if index_changed && lists {
            self.score_new_items(&state.items);
        }
        self.revision = state.revision;
        self.indexed_items = state.items.len();
    }

    fn handle(&mut self, next_query: Option<QueryRequest>, index_changed: bool) {
        let query_changed = next_query.is_some();
        let index = self.index;
        let state = index
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(request) = next_query {
            self.progress.normalized_query = fold_for_search(&request.text);
            self.progress.query = request.text;
            self.progress.filters = request.filters;
            self.progress.limit = request.limit;
            self.progress.number = request.number;
        }
        let candidates = (!self.progress.filters.is_empty())
            .then(|| self.filter_candidates(&state, query_changed));
        if candidates.is_none() {
            self.update_matches(&state, query_changed, index_changed);
        }
        // Completion must describe the same snapshot that was scored.
        let indexing = state.indexing;
        let coverage = state.coverage;
        drop(state);
        if candidates.is_some_and(|candidates| !self.keep_fitting(candidates)) {
            return;
        }
        if self.finds_by_content && (query_changed || index_changed) {
            self.progress.text_matches = content::picture_text_matches(index, &self.progress);
        }
        if query_changed {
            self.progress.related.clear();
        }
        let visible_change = self.lists() || !indexing;
        let announces_index = index_changed && visible_change;
        if query_changed || announces_index {
            publish(self.events, &self.progress, indexing, coverage);
        }
        // After the name results, so the model never delays them.
        if self.finds_by_content && (query_changed || (index_changed && !indexing)) {
            let related = content::related_matches(index, &self.progress);
            if related != self.progress.related {
                self.progress.related = related;
                publish(self.events, &self.progress, indexing, coverage);
            }
        }
    }
}

fn run_search_session(
    mut worker: QueryWorker<'_>,
    cancelled: &AtomicBool,
    commands: &Receiver<SearchCommand>,
) {
    while !cancelled.load(Ordering::Acquire) {
        let first = match commands.recv_timeout(Duration::from_millis(50)) {
            Ok(command) => command,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (next_query, index_changed) = drain_commands(first, commands);
        worker.handle(next_query, index_changed);
    }
}

fn publish(
    sender: &Sender<SearchEvent>,
    progress: &WalkProgress,
    indexing: bool,
    coverage: SearchCoverage,
) {
    let limit = progress.limit;
    let full_page = limit > 0 && progress.matches.len() == limit;
    let _sent = sender.send(SearchEvent::Results {
        query: progress.query.clone(),
        filters: progress.filters.clone(),
        items: progress
            .matches
            .iter()
            .map(|(_, item)| item)
            .chain(&progress.text_matches)
            .chain(&progress.related)
            .filter(|item| search_path_present(&item.path))
            .cloned()
            .collect(),
        indexing,
        coverage,
        has_more: full_page && limit < MAX_INDEX_ENTRIES,
        candidates: progress.matches.len(),
    });
}

fn search_path_present(path: &Path) -> bool {
    // Preserve dangling symlinks and uncertain paths; only confirmed absence removes a hit.
    path.symlink_metadata().map_or_else(
        |error| error.kind() != std::io::ErrorKind::NotFound,
        |_| true,
    )
}
