// SPDX-License-Identifier: MIT

use tempfile::TempDir;

use super::*;
use crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT;

fn write(root: &TempDir, name: &str, contents: &str) {
    fs::write(root.path().join(name), contents).expect("fixture file");
}

fn below(root: &TempDir, max_entries: usize) -> SubfolderListing {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async test lock");
    let answer = Rc::new(RefCell::new(None));
    let slot = answer.clone();
    let handle = enumerate(
        SubfolderRequest {
            location: Location::local(root.path()),
            include_metadata: true,
            max_entries,
            max_stamps: 2,
            time_budget: Duration::from_secs(30),
        },
        Rc::new(move |listing| {
            slot.replace(Some(listing));
        }),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while answer.borrow().is_none() && Instant::now() < deadline {
        glib::MainContext::default().iteration(true);
    }
    drop(handle);
    answer.take().expect("an answer")
}

fn relative<'a>(root: &TempDir, locations: impl Iterator<Item = &'a Location>) -> Vec<String> {
    let mut names: Vec<_> = locations
        .filter_map(Location::native_path)
        .filter_map(|path| path.strip_prefix(root.path()).ok())
        .map(|path| path.display().to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn only_photos_and_videos_of_visible_subfolders_are_found() {
    let root = tempfile::tempdir().expect("fixture folder");
    for folder in ["2025/may", "2026", ".thumbnails", "private"] {
        fs::create_dir_all(root.path().join(folder)).expect("fixture folder");
    }
    for file in [
        "own.jpg",
        "2025/a.jpg",
        "2025/notes.txt",
        "2025/index.ts",
        "2025/.hidden.jpg",
        "2025/may/film.mp4",
        "2026/raw.dng",
        ".thumbnails/b.png",
        "private/c.jpg",
    ] {
        write(&root, file, "content");
    }
    write(&root, ".hidden", "private\n");
    std::os::unix::fs::symlink(root.path(), root.path().join("2026/loop")).expect("link");
    std::os::unix::fs::symlink("raw.dng", root.path().join("2026/link.dng")).expect("link");

    let found = below(&root, 100);
    let photos = relative(&root, found.entries.iter().map(|entry| &entry.location));
    let folders = relative(&root, found.folders.iter().map(|folder| &folder.location));
    let stamped = found.folders.iter().map(|folder| folder.stamp.is_some());
    let sized = found
        .entries
        .iter()
        .all(|entry| entry.size == MetadataValue::Known(7));

    assert_eq!(photos, ["2025/a.jpg", "2025/may/film.mp4", "2026/raw.dng"]);
    assert_eq!(folders, ["2025", "2025/may", "2026"]);
    assert_eq!(stamped.collect::<Vec<_>>(), [true, true, false]);
    assert!(sized);
    assert!(!found.truncated);
}

#[test]
fn the_newest_folders_come_first_and_the_limit_is_told() {
    let root = tempfile::tempdir().expect("fixture folder");
    for folder in ["2024", "2025", "2026"] {
        fs::create_dir_all(root.path().join(folder)).expect("fixture folder");
        write(&root, &format!("{folder}/photo.jpg"), "content");
    }
    let found = below(&root, 2);
    let exact = below(&root, 3);
    let photos = relative(&root, found.entries.iter().map(|entry| &entry.location));

    assert_eq!(photos, ["2025/photo.jpg", "2026/photo.jpg"]);
    assert!(found.truncated);
    assert!(!exact.truncated);
}
