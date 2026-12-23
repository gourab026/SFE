// SPDX-License-Identifier: MIT

//! Where the user usually moves what. Only counts are kept, never file names.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_HABITS: usize = 200;
const OFTEN: u32 = 2;
const RULE_AFTER: u32 = 3;

/// Moves of one kind of file from one folder to another.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Habit {
    /// Lowercase, without the dot. Empty for folders and files without one.
    pub extension: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub moves: u32,
    /// The user was asked about a rule once.
    pub offered: bool,
    /// The user does not want a rule.
    pub declined: bool,
}

/// Latest first.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Habits {
    habits: Vec<Habit>,
}

impl Habit {
    fn is_for(&self, other: &Self) -> bool {
        (&self.extension, &self.from, &self.to) == (&other.extension, &other.from, &other.to)
    }

    pub fn could_be_a_rule(&self) -> bool {
        !self.declined && !self.extension.is_empty() && self.moves >= RULE_AFTER
    }
}

fn kind_of(path: &Path) -> Option<(String, PathBuf)> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_lowercase();
    Some((extension, path.parent()?.to_path_buf()))
}

/// Every extension and folder in `files` once, so moving ten files counts as one move.
fn kinds_of(files: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut kinds = Vec::new();
    for kind in files.iter().filter_map(|path| kind_of(path)) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

impl Habits {
    /// Counts one move of `files` to the folder `to`.
    pub fn record(&mut self, files: &[PathBuf], to: &Path) {
        for (extension, from) in kinds_of(files) {
            if from == to {
                continue;
            }
            let mut habit = Habit {
                extension,
                from,
                to: to.to_path_buf(),
                ..Habit::default()
            };
            if let Some(known) = self.habits.iter().position(|known| known.is_for(&habit)) {
                habit = self.habits.remove(known);
            }
            habit.moves = habit.moves.saturating_add(1);
            self.habits.insert(0, habit);
        }
        self.habits.truncate(MAX_HABITS);
    }

    /// The folders files like these usually go to, best first.
    pub fn likely_destinations(&self, files: &[PathBuf], limit: usize) -> Vec<PathBuf> {
        let kinds = kinds_of(files);
        let mut scores: Vec<(PathBuf, u32)> = Vec::new();
        for habit in &self.habits {
            let score = kinds
                .iter()
                .map(|(extension, from)| score(habit, extension, from))
                .max()
                .unwrap_or_default();
            if score == 0 || kinds.iter().any(|(_, from)| *from == habit.to) {
                continue;
            }
            match scores.iter_mut().find(|(folder, _)| *folder == habit.to) {
                Some((_, total)) => *total = total.saturating_add(score),
                None => scores.push((habit.to.clone(), score)),
            }
        }
        // Stable, so among equals the latest comes first.
        scores.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
        scores
            .into_iter()
            .map(|(folder, _)| folder)
            .take(limit)
            .collect()
    }

    pub fn possible_rules(&self) -> impl Iterator<Item = &Habit> {
        self.habits.iter().filter(|habit| habit.could_be_a_rule())
    }

    /// The first habit that became regular and was not offered yet; it is offered once.
    pub fn take_offer(&mut self) -> Option<Habit> {
        let habit = self
            .habits
            .iter_mut()
            .find(|habit| habit.could_be_a_rule() && !habit.offered)?;
        habit.offered = true;
        Some(habit.clone())
    }

    pub fn decline(&mut self, habit: &Habit) {
        for known in self.habits.iter_mut().filter(|known| known.is_for(habit)) {
            known.declined = true;
        }
    }
}

/// The same kind of file counts most, then the same folder. One stray move suggests nothing.
fn score(habit: &Habit, extension: &str, from: &Path) -> u32 {
    let same_kind = !extension.is_empty() && habit.extension == extension;
    let weight = match (same_kind, habit.from == from) {
        (true, true) => 4,
        (true, false) => 2,
        (false, true) => 1,
        (false, false) => 0,
    };
    if habit.moves < OFTEN {
        return 0;
    }
    habit.moves.saturating_mul(weight)
}

#[cfg(test)]
mod tests;
