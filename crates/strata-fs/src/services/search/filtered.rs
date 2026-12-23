// SPDX-License-Identifier: MIT

//! Matching an index against type, date and size. Names are checked while the index
//! is locked; metadata is read afterwards, so a slow disk never holds up the index.

use super::{
    SearchItem,
    filters::{ActiveFilters, modified_seconds},
    scoring::{Ranked, SearchScorer},
};

const SUPERSEDED_CHECK_INTERVAL: usize = 128;
const PARALLEL_CANDIDATES: usize = 2_000;

pub(super) struct FilterPass<'a> {
    pub(super) filters: ActiveFilters<'a>,
    pub(super) normalized_query: &'a str,
    pub(super) scorer: &'a SearchScorer,
    pub(super) limit: usize,
}

impl FilterPass<'_> {
    /// Items whose name and type fit, with their score for the text.
    pub(super) fn candidates(&self, items: &[SearchItem]) -> Vec<(i64, SearchItem)> {
        let admitted = items
            .iter()
            .filter(|item| self.filters.admits_name(&item.name, item.is_directory));
        if self.normalized_query.is_empty() {
            return admitted.map(|item| (0, item.clone())).collect();
        }
        let mut scorer = self.scorer.prepare(self.normalized_query);
        admitted
            .filter_map(|item| Some((scorer.score(item)?, item.clone())))
            .collect()
    }

    /// Adds the candidates that fit to `kept`, best first and newest first without text.
    /// `None` once `superseded` says a newer search is waiting.
    pub(super) fn merge(
        &self,
        kept: Vec<(i64, SearchItem)>,
        candidates: Vec<(i64, SearchItem)>,
        superseded: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<(i64, SearchItem)>> {
        let mut matches = kept;
        if self.filters.needs_metadata() || self.normalized_query.is_empty() {
            matches.extend(self.check_metadata(candidates, superseded)?);
        } else {
            matches.extend(candidates);
        }
        matches.sort_by(|(left_score, left), (right_score, right)| {
            Ranked::new(*right_score, right, 0).cmp(&Ranked::new(*left_score, left, 0))
        });
        matches.truncate(self.limit);
        Some(matches)
    }

    fn check_metadata(
        &self,
        mut candidates: Vec<(i64, SearchItem)>,
        superseded: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<(i64, SearchItem)>> {
        if candidates.len() < PARALLEL_CANDIDATES {
            return self.check_chunk(candidates, superseded);
        }
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4);
        let chunk = candidates.len().div_ceil(workers);
        let mut chunks = Vec::with_capacity(workers);
        while !candidates.is_empty() {
            chunks.push(candidates.split_off(candidates.len().saturating_sub(chunk)));
        }
        std::thread::scope(|scope| {
            let running: Vec<_> = chunks
                .into_iter()
                .map(|chunk| scope.spawn(move || self.check_chunk(chunk, superseded)))
                .collect();
            let mut fitting = Vec::new();
            for worker in running {
                match worker.join() {
                    Ok(found) => fitting.extend(found?),
                    Err(payload) => std::panic::resume_unwind(payload),
                }
            }
            Some(fitting)
        })
    }

    fn check_chunk(
        &self,
        candidates: Vec<(i64, SearchItem)>,
        superseded: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<(i64, SearchItem)>> {
        let mut fitting = Vec::new();
        for (position, (score, item)) in candidates.into_iter().enumerate() {
            if position % SUPERSEDED_CHECK_INTERVAL == 0 && superseded() {
                return None;
            }
            let Ok(metadata) = item.path.metadata() else {
                continue;
            };
            if self.filters.admits_metadata(&metadata) {
                let score = if self.normalized_query.is_empty() {
                    modified_seconds(&metadata)
                } else {
                    score
                };
                fitting.push((score, item));
            }
        }
        Some(fitting)
    }
}
