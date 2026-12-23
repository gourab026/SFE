// SPDX-License-Identifier: MIT

use super::*;

fn folder(path: &str) -> FileEntry {
    let name = path.rsplit('/').next().expect("a name");
    FileEntry {
        kind: EntryKind::Directory,
        ..named_entry(path, name)
    }
}

fn file(path: &str) -> FileEntry {
    FileEntry {
        kind: EntryKind::File,
        ..named_entry(path, path.rsplit('/').next().expect("a name"))
    }
}

/// `/home` with the folders `docs` and `music` and the file `note`.
fn home() -> NavigationState {
    loaded(
        "/home",
        vec![
            folder("/home/docs"),
            folder("/home/music"),
            file("/home/note"),
        ],
    )
}

fn open(state: &mut NavigationState, path: &str, entries: Vec<FileEntry>) {
    state
        .open_in_place(0, &location("/home"), &location(path), entries)
        .expect("the folder opens");
}

fn rows(state: &NavigationState) -> Vec<(usize, String)> {
    let entries = &state.columns[0].entries;
    (0..entries.len())
        .map(|position| {
            let row = state.tree_row(0, position).expect("a tree row");
            (row.level, entries[position].display_name.clone())
        })
        .collect()
}

fn listed(rows: &[(usize, &str)]) -> Vec<(usize, String)> {
    rows.iter()
        .map(|(level, name)| (*level, (*name).to_owned()))
        .collect()
}

fn change(state: &mut NavigationState, change: DirectoryChange) {
    state.apply_directory_change(0, &location("/home"), change);
}

#[test]
fn items_of_open_folders_follow_them_and_sort_on_their_own() {
    let mut state = home();
    open(
        &mut state,
        "/home/docs",
        vec![file("/home/docs/z"), folder("/home/docs/work")],
    );
    open(
        &mut state,
        "/home/docs/work",
        vec![file("/home/docs/work/a")],
    );
    let tree = [
        (0, "docs"),
        (1, "work"),
        (2, "a"),
        (1, "z"),
        (0, "music"),
        (0, "note"),
    ];
    assert_eq!(rows(&state), listed(&tree));

    let descending = ViewPreferences {
        sort_direction: SortDirection::Descending,
        ..state.columns[0].preferences
    };
    state.apply_sort_preferences(0, descending);
    assert_eq!(
        rows(&state),
        listed(&[
            (0, "music"),
            (0, "docs"),
            (1, "work"),
            (2, "a"),
            (1, "z"),
            (0, "note"),
        ])
    );
}

#[test]
fn live_changes_land_in_their_folder() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![file("/home/docs/b")]);
    change(&mut state, DirectoryChange::Upsert(file("/home/docs/a")));
    change(&mut state, DirectoryChange::Upsert(file("/home/alpha")));
    change(
        &mut state,
        DirectoryChange::Move {
            from: location("/home/docs/b"),
            entry: file("/home/docs/c"),
        },
    );
    let expected = [
        (0, "docs"),
        (1, "a"),
        (1, "c"),
        (0, "music"),
        (0, "alpha"),
        (0, "note"),
    ];
    assert_eq!(rows(&state), listed(&expected));

    change(&mut state, DirectoryChange::Remove(location("/home/docs")));
    assert_eq!(
        rows(&state),
        listed(&[(0, "music"), (0, "alpha"), (0, "note")]),
        "a folder takes its items along"
    );
    assert!(!state.has_open_folder(0, &location("/home/docs")));
}

#[test]
fn batches_keep_the_tree_and_its_splices_match_the_entries() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![file("/home/docs/b")]);
    let mut shown: Vec<_> = state.columns[0].entries.clone();
    let mut follow = |splices: Vec<EntrySplice>| {
        for splice in splices {
            let end = splice.position + splice.removed;
            shown.splice(splice.position..end, splice.entries);
        }
        shown.clone()
    };
    let added = vec![file("/home/docs/a"), file("/home/zeta")];
    let (splices, _) = state
        .apply_new_entries_batch(0, &location("/home"), added)
        .expect("a valid batch")
        .expect("a change");
    assert_eq!(follow(splices), state.columns[0].entries);
    let (splices, _) = state
        .apply_removals_batch(
            0,
            &location("/home"),
            [location("/home/docs"), location("/home/note")],
        )
        .expect("a change");
    assert_eq!(follow(splices), state.columns[0].entries);
    assert_eq!(rows(&state), listed(&[(0, "music"), (0, "zeta")]));
}

#[test]
fn closing_a_folder_moves_the_cursor_out_of_it() {
    let mut state = home();
    open(
        &mut state,
        "/home/docs",
        vec![file("/home/docs/a"), file("/home/docs/b")],
    );
    state.select(0, 2);
    assert_eq!(state.tree_parent(0, 2), Some(0));
    state.close_in_place(0, &location("/home/docs"));
    assert_eq!(state.columns[0].selected, Some(0));
    assert_eq!(state.columns[0].entries.len(), 3);
}

#[test]
fn a_reload_names_the_folders_to_open_again() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![folder("/home/docs/work")]);
    open(&mut state, "/home/docs/work", Vec::new());
    state.reload_column(0, RequestId(9));
    assert_eq!(
        state.take_folders_to_reopen(0),
        [location("/home/docs"), location("/home/docs/work")]
    );
}

#[test]
fn listings_without_their_own_folders_have_no_tree() {
    let mut state = home();
    state.set_type_grouping(true);
    assert_eq!(state.tree_row(0, 0), None);
    let mut trash = NavigationState::default();
    trash.navigate(Location::uri("trash:///"), RequestId(1));
    trash.apply_batch(RequestId(1), vec![folder("/home/docs")]);
    assert_eq!(trash.tree_row(0, 0), None);
}
