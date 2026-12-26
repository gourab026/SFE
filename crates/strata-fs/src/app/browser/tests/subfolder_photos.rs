// SPDX-License-Identifier: MIT

use std::{fs, path::Path};

use super::*;
use crate::{adapters::LocalFileSource, services::RenameRequest};

fn folder_of_photos() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("folder");
    for name in ["2025", "2026"] {
        fs::create_dir(folder.path().join(name)).expect("subfolder");
        fs::write(folder.path().join(name).join("photo.jpg"), name).expect("photo");
    }
    fs::write(folder.path().join("notes.txt"), "own").expect("own item");
    folder
}

/// The names below the folder, sorted, once its listing is complete.
fn listed(browser: &Browser, root: &Path) -> Vec<String> {
    let state = browser.state.borrow();
    let mut names: Vec<_> = state.columns[0]
        .entries
        .iter()
        .filter_map(|entry| entry.location.native_path()?.strip_prefix(root).ok())
        .map(|path| path.display().to_string())
        .collect();
    names.sort();
    names
}

fn open(root: &Path, wanted: &Rc<Cell<bool>>) -> Rc<Browser> {
    open_from(Rc::new(LocalFileSource), root, wanted)
}

fn open_from(source: Rc<dyn FileSource>, root: &Path, wanted: &Rc<Cell<bool>>) -> Rc<Browser> {
    let browser = Browser::new(source);
    let wanted = wanted.clone();
    browser.set_photo_listing(move |_| PhotoListing {
        dates: true,
        subfolders: wanted.get(),
    });
    browser.navigate(Location::local(root));
    pump_until(|| browser.settled(0));
    browser
}

#[test]
fn photos_of_subfolders_join_the_listing_and_leave_it_with_the_choice() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let folder = folder_of_photos();
    let wanted = Rc::new(Cell::new(true));
    let browser = open(folder.path(), &wanted);
    let everything = [
        "2025",
        "2025/photo.jpg",
        "2026",
        "2026/photo.jpg",
        "notes.txt",
    ];
    assert_eq!(listed(&browser, folder.path()), everything);

    wanted.set(false);
    browser.update_subfolder_photos();
    pump_until(|| browser.settled(0));
    assert_eq!(
        listed(&browser, folder.path()),
        ["2025", "2026", "notes.txt"]
    );
    assert!(!browser.gathers_subfolders(0));
    drain_main_context();
}

#[test]
fn a_change_in_a_subfolder_updates_only_its_photos() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let folder = folder_of_photos();
    let browser = open(folder.path(), &Rc::new(Cell::new(true)));
    let below = folder.path().join("2026");
    // A folder is watched from a moment after it is listed.
    let watched = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while std::time::Instant::now() < watched {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    fs::write(below.join("new.jpg"), "photo").expect("photo");
    fs::write(below.join("new.txt"), "text").expect("text");
    fs::remove_file(folder.path().join("2025/photo.jpg")).expect("removal");
    let expected = [
        "2025",
        "2026",
        "2026/new.jpg",
        "2026/photo.jpg",
        "notes.txt",
    ];
    pump_until(|| listed(&browser, folder.path()) == expected);
    assert_eq!(listed(&browser, folder.path()), expected);

    // A new subfolder is looked into as well.
    fs::create_dir(below.join("trip")).expect("subfolder");
    fs::write(below.join("trip/sea.jpg"), "photo").expect("photo");
    pump_until(|| {
        listed(&browser, folder.path())
            .iter()
            .any(|name| name == "2026/trip/sea.jpg")
    });
    assert_eq!(
        listed(&browser, folder.path()),
        [
            "2025",
            "2026",
            "2026/new.jpg",
            "2026/photo.jpg",
            "2026/trip/sea.jpg",
            "notes.txt"
        ]
    );
    drain_main_context();
}

#[test]
fn a_photo_added_just_after_the_listing_of_its_subfolder_is_not_missed() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let folder = folder_of_photos();
    // The later change needs another timestamp than this one.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let source = Rc::new(LateWatchSource::default());
    let browser = open_from(source.clone(), folder.path(), &Rc::new(Cell::new(true)));

    fs::write(folder.path().join("2026/new.jpg"), "photo").expect("photo");
    source.watches_go_live();

    let shown = || {
        listed(&browser, folder.path())
            .iter()
            .any(|name| name == "2026/new.jpg")
    };
    pump_until(shown);
    assert!(shown());
    drain_main_context();
}

#[test]
fn a_photo_is_renamed_in_its_own_folder() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let folder = folder_of_photos();
    // The name is taken in the open folder, not in the photo's own.
    fs::write(folder.path().join("sea.jpg"), "own").expect("own photo");
    let browser = open(folder.path(), &Rc::new(Cell::new(true)));
    let entry = browser.state.borrow().columns[0]
        .entries
        .iter()
        .find(|entry| entry.location == Location::local(folder.path().join("2026/photo.jpg")))
        .cloned()
        .expect("a photo of a subfolder");
    let done = Rc::new(Cell::new(false));
    let finished = done.clone();
    let _load = crate::adapters::LocalOperationProvider.rename(
        RenameRequest {
            id: crate::services::OperationRequestId(1),
            entry,
            new_name: "sea.jpg".into(),
        },
        Rc::new(move |event| {
            finished.set(finished.get() || matches!(event, OperationEvent::Renamed { .. }));
        }),
    );
    pump_until(|| done.get());
    assert!(folder.path().join("2026/sea.jpg").exists());
    assert_eq!(
        fs::read(folder.path().join("sea.jpg")).expect("own photo"),
        b"own"
    );
    drain_main_context();
}
