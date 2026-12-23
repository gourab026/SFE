// SPDX-License-Identifier: MIT

//! Folders opened in place: their items follow them as rows of the same column.
//! A column without any keeps its plain order and pays nothing for this.

use std::collections::{HashMap, HashSet};

use crate::model::{FileEntry, Location};

use super::{ColumnState, EntrySplice, EntrySpliceApplication, NavigationState, sort_entries};

/// How a row stands in a listing whose folders open in place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TreeRow {
    /// Zero for the column's own items.
    pub level: usize,
    /// `None` for anything but a folder.
    pub open: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Tree {
    open: HashSet<Location>,
    /// Folders to open again once a reload has listed the column.
    reopen: Vec<Location>,
}

/// The one splice that turns `before` into `after`.
fn difference(before: &[FileEntry], after: &[FileEntry]) -> Vec<EntrySplice> {
    let same = |(left, right): &(&FileEntry, &FileEntry)| left == right;
    let start = before.iter().zip(after).take_while(same).count();
    let end = before[start..]
        .iter()
        .rev()
        .zip(after[start..].iter().rev())
        .take_while(same)
        .count();
    let removed = before.len() - start - end;
    let entries = after[start..after.len() - end].to_vec();
    if removed == 0 && entries.is_empty() {
        return Vec::new();
    }
    vec![EntrySplice {
        position: start,
        removed,
        entries,
    }]
}

impl ColumnState {
    pub(super) fn is_tree(&self) -> bool {
        !self.tree.open.is_empty()
    }

    fn opens_in_place(&self) -> bool {
        let special = self.location.is_collection()
            || self.location.is_camera_photo_root()
            || self
                .location
                .uri_value()
                .is_some_and(|uri| uri.starts_with("trash:"));
        !special && !self.shows_type_groups()
    }

    fn level(&self, entry: &FileEntry) -> usize {
        std::iter::successors(entry.location.parent(), Location::parent)
            .take_while(|folder| self.tree.open.contains(folder))
            .count()
    }

    /// Sorts the items of each folder on their own and puts them below it. Items
    /// whose folder is no longer open are dropped, and folders that are gone close.
    pub(super) fn arrange(&mut self, entries: Vec<FileEntry>) -> Vec<FileEntry> {
        let mut folders: HashMap<Location, Vec<FileEntry>> = HashMap::new();
        for entry in entries {
            if let Some(folder) = entry.location.parent() {
                folders.entry(folder).or_default().push(entry);
            }
        }
        let mut sorted = |folder: &Location| {
            let entries = folders.remove(folder).unwrap_or_default();
            sort_entries(entries, self.preferences).into_iter()
        };
        let mut arranged = Vec::new();
        let mut still_open = HashSet::new();
        let mut levels = vec![sorted(&self.location)];
        while let Some(level) = levels.last_mut() {
            let Some(entry) = level.next() else {
                levels.pop();
                continue;
            };
            if entry.is_directory() && self.tree.open.contains(&entry.location) {
                still_open.insert(entry.location.clone());
                levels.push(sorted(&entry.location));
            }
            arranged.push(entry);
        }
        self.tree.open = still_open;
        arranged
    }

    /// Restores the tree order after a change that treated the column as a flat list.
    fn rearrange(&mut self, before: &[FileEntry]) -> EntrySpliceApplication {
        let cursor = self.cursor_location();
        let entries = std::mem::take(&mut self.entries);
        self.entries = self.arrange(entries);
        self.invalidate_spliced_entry_indexes();
        self.retain_selected_locations(false);
        self.selected = cursor.and_then(|location| self.nearest_listed(location));
        self.settle_listed_state();
        // Without splices the folder was empty, and only its own row changes.
        Some((difference(before, &self.entries), self.selected))
    }

    /// A cursor inside a folder that closed goes to that folder.
    fn nearest_listed(&self, location: Location) -> Option<usize> {
        std::iter::successors(Some(location), Location::parent)
            .take_while(|location| *location != self.location)
            .find_map(|location| self.position_of(&location))
    }

    /// The entries before a change, kept only when the tree order must be restored.
    pub(super) fn tree_before(&self) -> Option<Vec<FileEntry>> {
        self.is_tree().then(|| self.entries.clone())
    }

    pub(super) fn settle_tree(
        &mut self,
        before: Option<Vec<FileEntry>>,
        application: EntrySpliceApplication,
    ) -> EntrySpliceApplication {
        match before {
            Some(before) => self.rearrange(&before),
            None => application,
        }
    }

    /// The column is about to list its own items afresh.
    pub(super) fn close_tree_for_reload(&mut self) {
        let mut open: Vec<_> = self.tree.open.drain().collect();
        if !open.is_empty() {
            open.sort_by_key(|folder| {
                std::iter::successors(folder.parent(), Location::parent).count()
            });
            self.tree.reopen = open;
        }
    }

    pub(super) fn close_tree(&mut self) -> EntrySpliceApplication {
        self.tree.reopen.clear();
        let before = self.tree_before()?;
        self.tree.open.clear();
        self.rearrange(&before)
    }
}

impl NavigationState {
    fn tree_column(&mut self, depth: usize, root: &Location) -> Option<&mut ColumnState> {
        self.columns
            .get_mut(depth)
            .filter(|column| column.location == *root)
    }

    pub fn tree_row(&self, depth: usize, position: usize) -> Option<TreeRow> {
        let column = self.columns.get(depth)?;
        let entry = column.entries.get(position)?;
        column.opens_in_place().then(|| TreeRow {
            level: column.level(entry),
            open: (entry.is_directory() && !entry.is_locked_folder())
                .then(|| column.tree.open.contains(&entry.location)),
        })
    }

    /// The row of the folder that `position` is listed under.
    pub fn tree_parent(&self, depth: usize, position: usize) -> Option<usize> {
        let column = self.columns.get(depth)?;
        let folder = column.entries.get(position)?.location.parent()?;
        column
            .tree
            .open
            .contains(&folder)
            .then(|| column.position_of(&folder))?
    }

    pub fn has_open_folder(&self, depth: usize, folder: &Location) -> bool {
        self.columns
            .get(depth)
            .is_some_and(|column| column.tree.open.contains(folder))
    }

    pub fn has_tree(&self, depth: usize) -> bool {
        self.columns.get(depth).is_some_and(ColumnState::is_tree)
    }

    /// Lists `entries` below `folder`, replacing what was listed there.
    pub fn open_in_place(
        &mut self,
        depth: usize,
        root: &Location,
        folder: &Location,
        entries: Vec<FileEntry>,
    ) -> EntrySpliceApplication {
        let column = self.tree_column(depth, root)?;
        if !column.opens_in_place() || column.position_of(folder).is_none() {
            return None;
        }
        let before = column.entries.clone();
        column.tree.open.insert(folder.clone());
        let kept: HashSet<_> = entries.iter().map(|entry| entry.location.clone()).collect();
        column.entries.retain(|entry| {
            !kept.contains(&entry.location) && entry.location.parent().as_ref() != Some(folder)
        });
        let cursor = column.selected.and_then(|cursor| before.get(cursor));
        let cursor = cursor.map(|entry| entry.location.clone());
        for entry in &entries {
            if !before
                .iter()
                .any(|listed| listed.location == entry.location)
            {
                column
                    .selected_locations
                    .excludes_new(entry.location.clone());
            }
        }
        column.entries.extend(entries);
        column.selected = cursor.and_then(|cursor| column.nearest_listed(cursor));
        column.rearrange(&before)
    }

    pub fn close_in_place(&mut self, depth: usize, folder: &Location) -> EntrySpliceApplication {
        let column = self.columns.get_mut(depth)?;
        let before = column.tree_before()?;
        column
            .tree
            .open
            .remove(folder)
            .then(|| column.rearrange(&before))?
    }

    pub fn close_tree(&mut self, depth: usize) -> EntrySpliceApplication {
        self.columns.get_mut(depth)?.close_tree()
    }

    /// The folders that were open before the reload that just finished, outermost first.
    pub fn take_folders_to_reopen(&mut self, depth: usize) -> Vec<Location> {
        self.columns
            .get_mut(depth)
            .map_or_else(Vec::new, |column| std::mem::take(&mut column.tree.reopen))
    }
}
