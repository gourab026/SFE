// SPDX-License-Identifier: MIT

//! Folders opened in place: their items follow them as rows of the same column.
//! A column without any keeps its plain order and pays nothing for this.

use std::collections::{HashMap, HashSet};

use crate::{
    model::{FileEntry, Location},
    services::DirectoryChange,
};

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
    /// Folders to open again once a reload has listed the row of each.
    reopen: Vec<Location>,
    resume: Option<Resume>,
}

/// The cursor and the selection a reload left inside folders that have yet to reopen.
#[derive(Clone, Debug)]
struct Resume {
    cursor: Option<Location>,
    /// Where the cursor waits. Moving it from there gives up `cursor`.
    waits_on: Option<Location>,
    selected: HashSet<Location>,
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

    /// Lists items that live in other folders.
    fn gathers_items(&self) -> bool {
        self.gathered.is_some()
            || self.location.is_collection()
            || self.location.is_camera_photo_root()
            || self
                .location
                .uri_value()
                .is_some_and(|uri| uri.starts_with("trash:"))
    }

    fn opens_in_place(&self) -> bool {
        !self.gathers_items() && !self.shows_type_groups()
    }

    /// The column or the open folder that lists `location`, or `None` when it is
    /// inside a folder that is not open.
    fn folder_listing(&self, location: &Location) -> Option<Location> {
        let Some(folder) = location.parent() else {
            return Some(self.location.clone());
        };
        if folder == self.location || self.tree.open.contains(&folder) {
            return Some(folder);
        }
        // The same remote folder can be spelled in more than one way.
        let inside = folder.is_within(&self.location) && !self.location.is_within(&folder);
        (!inside).then(|| self.location.clone())
    }

    pub(super) fn lists(&self, location: &Location) -> bool {
        self.gathers_items() || self.folder_listing(location).is_some()
    }

    /// A change that arrives after its folder closed must not add a row to the column.
    pub(super) fn listed_change(&self, change: DirectoryChange) -> Option<DirectoryChange> {
        match change {
            DirectoryChange::Upsert(entry) if !self.lists(&entry.location) => None,
            DirectoryChange::Move { from, entry } if !self.lists(&entry.location) => {
                Some(DirectoryChange::Remove(from))
            }
            change => Some(change),
        }
    }

    /// The selected entries, without those a selected folder already brings along.
    pub(super) fn selected_targets(&self) -> impl Iterator<Item = &FileEntry> {
        self.selected_positions()
            .iter()
            .map(|position| &self.entries[*position])
            .filter(|entry| !self.is_tree() || !self.folder_is_selected(entry))
    }

    fn folder_is_selected(&self, entry: &FileEntry) -> bool {
        std::iter::successors(entry.location.parent(), Location::parent)
            .take_while(|folder| self.tree.open.contains(folder))
            .any(|folder| self.selected_locations.contains(&folder))
    }

    /// The row at `position` counted without the items of open folders.
    pub(super) fn row_among_own(&self, position: usize) -> usize {
        if !self.is_tree() {
            return position;
        }
        let own = self.entries.iter().take(position + 1);
        own.filter(|entry| self.level(entry) == 0)
            .count()
            .saturating_sub(1)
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
            if let Some(folder) = self.folder_listing(&entry.location) {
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

    /// The column is about to list its own items afresh. Until the folders are open
    /// again, a cursor inside one stands on the column's own folder that holds it.
    pub(super) fn close_tree_for_reload(&mut self) {
        if !self.is_tree() {
            return;
        }
        let cursor = self.selection_target.clone();
        let cursor = cursor.or_else(|| self.cursor_location());
        let selected = self.selected_locations.materialize(&self.entries);
        self.tree.reopen.extend(self.tree.open.drain());
        let (own, inside): (HashSet<_>, HashSet<_>) = selected
            .into_iter()
            .partition(|location| self.lists(location));
        let pending = std::mem::take(&mut self.pending_selection);
        self.pending_selection = pending
            .into_iter()
            .filter(|location| self.lists(location))
            .collect();
        self.selected_locations = own.into();
        self.selection_target = cursor.as_ref().and_then(|cursor| {
            std::iter::successors(Some(cursor.clone()), Location::parent)
                .find(|location| self.lists(location))
        });
        self.keep_for_reopening(cursor, inside);
    }

    fn keep_for_reopening(&mut self, cursor: Option<Location>, mut selected: HashSet<Location>) {
        let mut cursor = cursor;
        if let Some(earlier) = self.tree.resume.take() {
            if earlier.waits_on == cursor {
                cursor = earlier.cursor;
            }
            selected.extend(earlier.selected);
        }
        if cursor != self.selection_target || !selected.is_empty() {
            self.tree.resume = Some(Resume {
                cursor,
                waits_on: self.selection_target.clone(),
                selected,
            });
        }
    }

    /// Puts back what a reload took out of the folders that are listed again.
    fn resume_selection(&mut self) {
        let Some(mut resume) = self.tree.resume.take() else {
            return;
        };
        if self.cursor_location() != resume.waits_on {
            resume.cursor = None;
        } else if let Some(position) = resume.cursor.clone().and_then(|to| self.nearest_listed(to))
        {
            self.selected = Some(position);
            resume.waits_on = self.cursor_location();
        }
        let listed: Vec<_> = self
            .entries
            .iter()
            .map(|entry| &entry.location)
            .filter(|location| resume.selected.contains(location))
            .cloned()
            .collect();
        for location in listed {
            self.selected_locations.insert(location);
        }
        // What an open folder no longer lists is gone.
        resume.selected.retain(|location| !self.lists(location));
        resume.cursor = resume.cursor.filter(|location| !self.lists(location));
        if resume.cursor.is_some() || !resume.selected.is_empty() {
            self.tree.resume = Some(resume);
        }
    }

    pub(super) fn forget_resume(&mut self) {
        self.tree.resume = None;
    }

    /// The folders whose row a reload has listed, so they can open again.
    fn take_listed_to_reopen(&mut self) -> Vec<Location> {
        let (listed, waiting) =
            std::mem::take(&mut self.tree.reopen)
                .into_iter()
                .partition(|folder| {
                    self.position_of(folder)
                        .is_some_and(|position| self.shows(&self.entries[position]))
                });
        self.tree.reopen = waiting;
        listed
    }

    pub(super) fn close_tree(&mut self) -> EntrySpliceApplication {
        self.tree.reopen.clear();
        self.forget_resume();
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

    /// Says whether the column is about to list the photos of its subfolders too.
    pub fn set_gathers(&mut self, depth: usize, gathers: bool) {
        if let Some(column) = self.columns.get_mut(depth) {
            column.gathered = match gathers {
                true => Some(column.gathered.take().unwrap_or_default()),
                false => None,
            };
        }
    }

    pub fn set_gathered_folders(&mut self, depth: usize, folders: HashSet<Location>) {
        if let Some(gathered) = self
            .columns
            .get_mut(depth)
            .and_then(|column| column.gathered.as_mut())
        {
            *gathered = folders;
        }
    }

    pub fn gathers(&self, depth: usize) -> bool {
        self.columns
            .get(depth)
            .is_some_and(|column| column.gathered.is_some())
    }

    /// Whether the column lists the photos of `folder`, which is below its own.
    pub fn gathers_from(&self, depth: usize, folder: &Location) -> bool {
        self.columns
            .get(depth)
            .and_then(|column| column.gathered.as_ref())
            .is_some_and(|folders| folders.contains(folder))
    }

    pub fn has_tree(&self, depth: usize) -> bool {
        self.columns
            .get(depth)
            .is_some_and(|column| column.is_tree() || !column.tree.reopen.is_empty())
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
        let known: HashSet<_> = before.iter().map(|entry| &entry.location).collect();
        for entry in &entries {
            if !known.contains(&entry.location) {
                column
                    .selected_locations
                    .excludes_new(entry.location.clone());
            }
        }
        column.entries.extend(entries);
        column.selected = cursor.and_then(|cursor| column.nearest_listed(cursor));
        let (splices, _) = column.rearrange(&before)?;
        column.resume_selection();
        Some((splices, column.selected))
    }

    pub fn close_in_place(&mut self, depth: usize, folder: &Location) -> EntrySpliceApplication {
        let column = self.columns.get_mut(depth)?;
        let before = column.tree_before()?;
        column
            .tree
            .reopen
            .retain(|waiting| !waiting.is_within(folder));
        column
            .tree
            .open
            .remove(folder)
            .then(|| column.rearrange(&before))?
    }

    pub fn close_tree(&mut self, depth: usize) -> EntrySpliceApplication {
        self.columns.get_mut(depth)?.close_tree()
    }

    /// The folders to list now. The ones inside them follow once those are listed.
    pub fn take_folders_to_reopen(&mut self, depth: usize) -> Vec<Location> {
        self.columns
            .get_mut(depth)
            .map_or_else(Vec::new, ColumnState::take_listed_to_reopen)
    }

    pub fn open_hidden_folders(&self, depth: usize) -> Vec<Location> {
        self.columns.get(depth).map_or_else(Vec::new, |column| {
            let entries = column.entries.iter();
            entries
                .filter(|entry| entry.is_hidden && column.tree.open.contains(&entry.location))
                .map(|entry| entry.location.clone())
                .collect()
        })
    }
}
