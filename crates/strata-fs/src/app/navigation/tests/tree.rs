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

fn relist(state: &mut NavigationState, entries: Vec<FileEntry>) {
    let request = RequestId(9);
    state.reload_column(0, request);
    state.apply_batch(request, entries);
    state.finish(request, false, None, None);
}

fn cursor(state: &NavigationState) -> Option<String> {
    let column = &state.columns[0];
    column.cursor_location().map(|location| {
        let position = column.position_of(&location).expect("a listed cursor");
        column.entries[position].display_name.clone()
    })
}

fn names(entries: Vec<FileEntry>) -> Vec<String> {
    entries
        .into_iter()
        .map(|entry| entry.display_name)
        .collect()
}

#[test]
fn a_selected_folder_stands_for_its_own_items() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![folder("/home/docs/work")]);
    open(
        &mut state,
        "/home/docs/work",
        vec![file("/home/docs/work/a")],
    );
    state.select_all(0);
    let targets = ["docs", "music", "note"];
    assert_eq!(names(state.selected_entries()), targets);
    assert_eq!(names(state.filled_entries(0)), targets);
    assert_eq!(names(state.command_entries(0)), targets);

    state.install_pane_fill(0, &[0, 2], 2);
    assert_eq!(names(state.selected_entries()), ["docs"]);
    state.install_pane_fill(0, &[1, 3], 1);
    assert_eq!(names(state.selected_entries()), ["work", "music"]);
}

#[test]
fn late_changes_inside_a_closed_folder_add_no_rows() {
    let mut state = home();
    change(&mut state, DirectoryChange::Upsert(file("/home/docs/x")));
    let batch = vec![file("/home/docs/y"), file("/home/zeta")];
    state
        .apply_new_entries_batch(0, &location("/home"), batch)
        .expect("a valid batch");
    change(
        &mut state,
        DirectoryChange::Move {
            from: location("/home/note"),
            entry: file("/home/docs/note"),
        },
    );
    assert_eq!(
        rows(&state),
        listed(&[(0, "docs"), (0, "music"), (0, "zeta")])
    );
}

#[test]
fn collections_take_changes_from_any_folder() {
    let mut recent = NavigationState::default();
    let root = Location::uri("recent:///");
    recent.navigate(root.clone(), RequestId(1));
    recent.apply_batch(RequestId(1), vec![file("/home/note")]);
    recent.apply_directory_change(0, &root, DirectoryChange::Upsert(file("/home/docs/x")));
    assert_eq!(recent.columns[0].entries.len(), 2);
}

#[test]
fn a_reload_opens_a_folder_before_the_ones_inside_it() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![folder("/home/docs/work")]);
    open(&mut state, "/home/docs/work", Vec::new());
    relist(&mut state, vec![folder("/home/docs"), file("/home/note")]);
    assert_eq!(state.take_folders_to_reopen(0), [location("/home/docs")]);
    assert!(state.take_folders_to_reopen(0).is_empty());

    open(&mut state, "/home/docs", vec![folder("/home/docs/work")]);
    assert_eq!(
        state.take_folders_to_reopen(0),
        [location("/home/docs/work")]
    );
}

#[test]
fn a_reload_brings_back_the_cursor_inside_a_folder() {
    let inside = || vec![file("/home/docs/a"), file("/home/docs/b")];
    for (left, expected) in [(inside(), "b"), (vec![file("/home/docs/a")], "docs")] {
        let mut state = home();
        open(&mut state, "/home/docs", inside());
        state.select(0, 2);
        relist(
            &mut state,
            vec![
                folder("/home/docs"),
                folder("/home/music"),
                file("/home/note"),
            ],
        );
        assert_eq!(cursor(&state).as_deref(), Some("docs"));
        assert!(state.selected_entries().is_empty(), "nothing else fills in");

        state.take_folders_to_reopen(0);
        open(&mut state, "/home/docs", left);
        assert_eq!(cursor(&state).as_deref(), Some(expected));
        let selected = names(state.selected_entries());
        assert_eq!(selected.is_empty(), expected == "docs");
        assert!(selected.iter().all(|name| name == expected));
    }
}

#[test]
fn a_reload_waits_for_the_folder_that_holds_the_cursor() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![file("/home/docs/a")]);
    open(&mut state, "/home/music", vec![file("/home/music/b")]);
    state.install_pane_fill(0, &[1, 3], 3);
    relist(
        &mut state,
        vec![folder("/home/docs"), folder("/home/music")],
    );
    assert_eq!(cursor(&state).as_deref(), Some("music"));
    assert_eq!(state.take_folders_to_reopen(0).len(), 2);
    open(&mut state, "/home/docs", vec![file("/home/docs/a")]);
    assert_eq!(cursor(&state).as_deref(), Some("music"));
    open(&mut state, "/home/music", vec![file("/home/music/b")]);
    assert_eq!(cursor(&state).as_deref(), Some("b"));
    assert_eq!(names(state.selected_entries()), ["a", "b"]);
}

#[test]
fn a_new_selection_during_a_reload_stays() {
    let mut state = home();
    open(&mut state, "/home/docs", vec![file("/home/docs/a")]);
    state.select(0, 1);
    relist(&mut state, vec![folder("/home/docs"), file("/home/note")]);
    state.select(0, 1);
    state.take_folders_to_reopen(0);
    open(&mut state, "/home/docs", vec![file("/home/docs/a")]);
    assert_eq!(cursor(&state).as_deref(), Some("note"));
    assert_eq!(names(state.selected_entries()), ["note"]);
}

#[test]
fn a_cursor_whose_item_is_gone_moves_next_to_it_despite_open_folders() {
    let mut state = loaded(
        "/home",
        vec![
            folder("/home/docs"),
            file("/home/alpha"),
            file("/home/beta"),
            file("/home/gamma"),
        ],
    );
    open(&mut state, "/home/docs", vec![file("/home/docs/a")]);
    state.select(0, 2);
    assert_eq!(cursor(&state).as_deref(), Some("alpha"));
    relist(
        &mut state,
        vec![
            folder("/home/docs"),
            file("/home/beta"),
            file("/home/gamma"),
        ],
    );
    assert_eq!(cursor(&state).as_deref(), Some("beta"));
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
