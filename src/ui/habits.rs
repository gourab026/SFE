// SPDX-License-Identifier: MIT

//! Learns where the user moves files, to suggest folders and folder rules. It is
//! kept in one file on this computer; turning the setting off removes it.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use crate::{
    model::Location,
    services::habits::{Habit, Habits},
    storage::writer::{self, Policy},
    ui::preferences::PreferenceManager,
};

const FILE_NAME: &str = "habits.toml";
const MAX_SUGGESTIONS: usize = 3;

thread_local! {
    static HABITS: RefCell<Option<Habits>> = const { RefCell::new(None) };
}

fn path() -> PathBuf {
    crate::storage::config_directory().join(FILE_NAME)
}

fn read() -> Habits {
    let Ok(contents) = std::fs::read_to_string(path()) else {
        return Habits::default();
    };
    toml::from_str(&contents).unwrap_or_else(|error| {
        tracing::warn!(%error, "move habits could not be read");
        Habits::default()
    })
}

fn enabled() -> bool {
    PreferenceManager::shared().learn_from_moves()
}

fn look<R>(look: impl FnOnce(&Habits) -> R) -> R {
    HABITS.with_borrow_mut(|habits| look(habits.get_or_insert_with(read)))
}

fn change<R>(change: impl FnOnce(&mut Habits) -> R) -> R {
    let (result, contents) = HABITS.with_borrow_mut(|habits| {
        let habits = habits.get_or_insert_with(read);
        let result = change(habits);
        (result, toml::to_string(habits))
    });
    match contents {
        Ok(contents) => drop(writer::save(
            path(),
            Some(contents.into_bytes()),
            Policy::State,
            Some("unable to save move habits"),
        )),
        Err(error) => tracing::warn!(%error, "move habits could not be saved"),
    }
    result
}

fn local_paths(files: &[Location]) -> Vec<PathBuf> {
    files
        .iter()
        .filter_map(Location::native_path)
        .map(Path::to_path_buf)
        .collect()
}

/// Counts a move the user made. Returns a habit that just became regular enough
/// for a folder rule, once.
pub(crate) fn record(files: &[Location], to: &Location) -> Option<Habit> {
    let to = to.native_path().filter(|_| enabled())?;
    let files = local_paths(files);
    if files.is_empty() {
        return None;
    }
    change(|habits| {
        habits.record(&files, to);
        habits.take_offer()
    })
    .filter(|habit| !super::projects::has_rule_for(habit))
}

/// Where files like these usually go.
pub(crate) fn likely_destinations(files: &[Location]) -> Vec<PathBuf> {
    if !enabled() {
        return Vec::new();
    }
    look(|habits| habits.likely_destinations(&local_paths(files), MAX_SUGGESTIONS))
}

pub(crate) fn possible_rules() -> Vec<Habit> {
    if !enabled() {
        return Vec::new();
    }
    look(|habits| habits.possible_rules().cloned().collect::<Vec<_>>())
        .into_iter()
        .filter(|habit| !super::projects::has_rule_for(habit))
        .collect()
}

pub(crate) fn decline(habit: &Habit) {
    change(|habits| habits.decline(habit));
}

pub(crate) fn forget() {
    HABITS.with_borrow_mut(|habits| *habits = Some(Habits::default()));
    drop(writer::save(
        path(),
        None,
        Policy::State,
        Some("unable to remove move habits"),
    ));
}

#[cfg(test)]
mod tests;
