// SPDX-License-Identifier: MIT

use std::fs;

use super::*;
use crate::model::Location;

fn save_to(path: &Path, tabs: &[Location], active: usize) -> io::Result<()> {
    fs::write(path, session_contents(tabs, active, None)?)
}

fn session_file() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("session fixture");
    let path = directory.path().join("tabs.toml");
    (directory, path)
}

fn existing_dir(parent: &Path, name: &str) -> PathBuf {
    let path = parent.join(name);
    fs::create_dir_all(&path).expect("session directory fixture");
    path
}

#[test]
fn round_trip_preserves_order_and_active_tab() {
    let (directory, path) = session_file();
    let first = existing_dir(directory.path(), "first");
    let second = existing_dir(directory.path(), "second");
    let tabs = vec![Location::local(&first), Location::local(&second)];

    save_to(&path, &tabs, 1).expect("save session");

    let restored = load_from(&path).expect("restored session");
    assert_eq!(restored.tabs, tabs);
    assert_eq!(restored.active, 1);
}

#[test]
fn save_excludes_credentials_and_transient_locations() {
    let (_directory, path) = session_file();
    let tabs = [
        Location::uri("smb://user:secret@server/share"),
        Location::uri("trash:///deleted"),
        Location::uri("smb://server/share"),
    ];
    save_to(&path, &tabs, 2).expect("save session");
    let contents = fs::read_to_string(&path).expect("saved session");
    assert!(!contents.contains("secret"));
    assert!(!contents.contains("deleted"));
    let restored = load_from(&path).expect("restored session");
    assert_eq!(restored.tabs, vec![tabs[2].clone()]);
    assert_eq!(restored.active, 0);
}

#[test]
fn relative_directories_are_dropped_and_missing_ones_are_left_to_the_window() {
    let (directory, path) = session_file();
    let kept = existing_dir(directory.path(), "kept");
    let gone = directory.path().join("gone");
    save_to(
        &path,
        &[
            Location::local(&gone),
            Location::local(&kept),
            Location::local("relative/path"),
        ],
        0,
    )
    .expect("save session");

    let restored = load_from(&path).expect("restored session");
    assert_eq!(
        restored.tabs,
        vec![Location::local(&gone), Location::local(&kept)]
    );
    assert_eq!(restored.active, 0);
}

#[test]
fn uri_entries_keep_roots_and_reject_secrets_and_transients() {
    let (_directory, path) = session_file();
    let stored = StoredSession {
        split: None,
        version: SESSION_VERSION,
        active: 3,
        tabs: vec![
            StoredTab::from(KIND_URI, "trash:///"),
            StoredTab::from(KIND_URI, "recent:///"),
            StoredTab::from(KIND_URI, "smb://fileserver/share"),
            StoredTab::from(KIND_URI, "smb://user@fileserver/share"),
            StoredTab::from(KIND_URI, "smb://user:secret@fileserver/share"),
            StoredTab::from(KIND_URI, "trash:///some-deleted-file"),
            StoredTab::from(KIND_URI, "recent:///some-recent-file"),
            StoredTab::from(KIND_URI, "gphoto2://camera"),
            StoredTab::from(KIND_URI, "admin:///run/media/user/drive/backups"),
            StoredTab::from(KIND_URI, "https://example.com/share"),
            StoredTab::from("bookmark", "whatever"),
        ],
    };
    fs::write(&path, toml::to_string(&stored).expect("session fixture"))
        .expect("write session fixture");

    let restored = load_from(&path).expect("restored session");
    assert_eq!(
        restored.tabs,
        vec![
            Location::uri("trash:///"),
            Location::uri("recent:///"),
            Location::uri("smb://fileserver/share"),
            Location::uri("smb://user@fileserver/share"),
        ]
    );
    assert_eq!(restored.active, 3);
}

#[test]
fn colour_listings_restore_only_for_known_colours() {
    let (_directory, path) = session_file();
    let stored = StoredSession {
        split: None,
        version: SESSION_VERSION,
        active: 0,
        tabs: vec![
            StoredTab::from(KIND_URI, "tags:///red"),
            StoredTab::from(KIND_URI, "tags:///teal"),
            StoredTab::from(KIND_URI, "tags:///red/extra"),
            StoredTab::from(KIND_URI, "tags://host/red"),
        ],
    };
    fs::write(&path, toml::to_string(&stored).expect("session fixture"))
        .expect("write session fixture");
    let restored = load_from(&path).expect("restored session");
    assert_eq!(restored.tabs, [Location::tag_view("red").expect("red")]);
}

#[test]
fn invalid_tab_before_active_preserves_the_selected_location() {
    let (directory, path) = session_file();
    let first = existing_dir(directory.path(), "first");
    let selected = existing_dir(directory.path(), "selected");
    save_to(
        &path,
        &[Location::local(&first), Location::local(&selected)],
        1,
    )
    .expect("save session");
    let mut stored: StoredSession =
        toml::from_str(&fs::read_to_string(&path).expect("saved fixture"))
            .expect("parse saved fixture");
    stored
        .tabs
        .insert(0, StoredTab::from(KIND_PATH, "definitely/not/here"));
    stored.active = 2;
    fs::write(&path, toml::to_string(&stored).expect("serialize fixture")).expect("write fixture");
    let restored = load_from(&path).expect("restored session");
    assert_eq!(restored.tabs[restored.active], Location::local(selected));
}

#[test]
fn corrupt_missing_and_versioned_out_sessions_restore_nothing() {
    let (_directory, path) = session_file();
    assert!(load_from(&path.join("absent.toml")).is_none());

    fs::write(&path, "active = [not a number]").expect("corrupt fixture");
    assert!(load_from(&path).is_none());

    let stored = StoredSession {
        split: None,
        version: SESSION_VERSION + 1,
        active: 0,
        tabs: vec![StoredTab::from(KIND_URI, "trash:///")],
    };
    fs::write(&path, toml::to_string(&stored).expect("session fixture"))
        .expect("write session fixture");
    assert!(load_from(&path).is_none());
}

#[test]
fn empty_and_fully_invalid_sessions_restore_nothing() {
    let (_directory, path) = session_file();
    let stored = StoredSession {
        split: None,
        version: SESSION_VERSION,
        active: 0,
        tabs: vec![StoredTab::from(KIND_PATH, "definitely/not/here")],
    };
    fs::write(&path, toml::to_string(&stored).expect("session fixture"))
        .expect("write session fixture");
    assert!(load_from(&path).is_none());

    let stored = StoredSession {
        split: None,
        version: SESSION_VERSION,
        active: 0,
        tabs: Vec::new(),
    };
    fs::write(&path, toml::to_string(&stored).expect("session fixture"))
        .expect("write session fixture");
    assert!(load_from(&path).is_none());
}

#[test]
fn active_tab_clamps_to_the_last_restorable_tab() {
    let (directory, path) = session_file();
    let first = existing_dir(directory.path(), "first");
    let second = existing_dir(directory.path(), "second");
    save_to(
        &path,
        &[Location::local(&first), Location::local(&second)],
        99,
    )
    .expect("save session");

    let restored = load_from(&path).expect("restored session");
    assert_eq!(restored.active, 1);
}

#[test]
fn split_halves_follow_their_tabs_and_end_with_a_dropped_half() {
    let (directory, path) = session_file();
    let first = Location::local(existing_dir(directory.path(), "first"));
    let second = Location::local(existing_dir(directory.path(), "second"));
    let unsaved = Location::uri("https://example.test/");
    let split = |start, end| {
        Some(SessionSplit {
            start,
            end,
            stacked: true,
            ..Default::default()
        })
    };
    for (tabs, saved, restored) in [
        (
            vec![first.clone(), second.clone()],
            split(0, 1),
            split(0, 1),
        ),
        (
            vec![first.clone(), second.clone()],
            split(1, 0),
            split(1, 0),
        ),
        (
            vec![unsaved.clone(), first.clone(), second.clone()],
            split(1, 2),
            split(0, 1),
        ),
        (vec![first.clone(), unsaved.clone()], split(0, 1), None),
        (vec![first.clone(), second.clone()], split(0, 0), None),
        (vec![first.clone(), second.clone()], split(0, 5), None),
        (vec![first.clone(), second.clone()], None, None),
    ] {
        fs::write(&path, session_contents(&tabs, 0, saved).expect("session")).expect("save");
        let session = load_from(&path).expect("restored session");
        assert_eq!(session.split, restored, "{tabs:?} split as {saved:?}");
    }
}

#[test]
fn four_panes_follow_their_tabs_and_fall_back_to_the_upper_two() {
    let folder = |name: &str| Location::local(format!("/panes/{name}"));
    let unsaved = Location::uri("https://example.test/");
    let four = SessionSplit {
        start: 1,
        end: 2,
        below: Some([3, 4]),
        dividers: Some([400, 550]),
        ..Default::default()
    };
    let restored = |tabs: &[Location]| {
        parse(&session_contents(tabs, 0, Some(four)).expect("session"))
            .expect("restored session")
            .split
    };
    let kept = [
        unsaved.clone(),
        folder("a"),
        folder("b"),
        folder("c"),
        folder("d"),
    ];
    assert_eq!(
        restored(&kept),
        Some(SessionSplit {
            start: 0,
            end: 1,
            below: Some([2, 3]),
            ..four
        })
    );
    let lower_gone = [
        folder("x"),
        folder("a"),
        folder("b"),
        unsaved.clone(),
        folder("d"),
    ];
    assert_eq!(
        restored(&lower_gone),
        Some(SessionSplit {
            start: 1,
            end: 2,
            ..Default::default()
        })
    );
    let upper_gone = [folder("x"), unsaved, folder("b"), folder("c"), folder("d")];
    assert_eq!(restored(&upper_gone), None);
}

#[test]
fn sessions_saved_before_split_view_restore_without_one() {
    let (directory, path) = session_file();
    let folder = existing_dir(directory.path(), "folder");
    fs::write(
        &path,
        format!(
            "version = 1\nactive = 0\n\n[[tabs]]\nkind = \"path\"\nvalue = {:?}\n",
            folder.to_str().expect("utf-8 fixture path")
        ),
    )
    .expect("old session");
    let session = load_from(&path).expect("restored session");
    assert_eq!(session.tabs, vec![Location::local(&folder)]);
    assert_eq!(session.split, None);
}

#[test]
fn the_overview_restores_and_its_lookalikes_do_not() {
    let (_directory, path) = session_file();
    let stored = StoredSession {
        split: None,
        version: SESSION_VERSION,
        active: 0,
        tabs: vec![
            StoredTab::from(KIND_URI, "overview:///"),
            StoredTab::from(KIND_URI, "overview:///drives"),
            StoredTab::from(KIND_URI, "overview://host/"),
        ],
    };
    fs::write(&path, toml::to_string(&stored).expect("session fixture"))
        .expect("write session fixture");
    let restored = load_from(&path).expect("restored session");
    assert_eq!(restored.tabs, [Location::overview()]);
}

#[test]
fn project_pages_restore_and_tabs_follow_a_relocated_folder() {
    let page = Location::project("a1b2").expect("project page");
    let tabs = [
        page.clone(),
        Location::local("/old/site/src"),
        Location::local("/elsewhere"),
    ];
    let split = SessionSplit {
        start: 1,
        end: 2,
        stacked: true,
        ..Default::default()
    };
    let saved = session_contents(&tabs, 2, Some(split)).expect("session");
    let moved = relocate(
        &saved,
        &Location::local("/old/site"),
        &Location::local("/new/site"),
    )
    .expect("relocated session");
    let restored = parse(&moved).expect("restored session");
    assert_eq!(
        restored.tabs,
        [
            page,
            Location::local("/new/site/src"),
            Location::local("/elsewhere")
        ]
    );
    assert_eq!((restored.active, restored.split), (2, Some(split)));
    assert!(restorable_location(KIND_URI, "project:///../etc").is_none());
}

#[test]
fn a_scan_page_restores_as_the_page_it_was_opened_from() {
    let project = Location::project("a1b2").expect("project page");
    for (uri, restored) in [
        ("project:///a1b2/scan", Some(project.clone())),
        ("project:///a1b2/connect", Some(project)),
        ("overview:///connect", Some(Location::overview())),
        ("overview:///other", None),
        ("projects:///", Some(Location::projects())),
        ("projects:///other", None),
    ] {
        assert_eq!(restorable_location(KIND_URI, uri), restored, "{uri}");
    }
}
