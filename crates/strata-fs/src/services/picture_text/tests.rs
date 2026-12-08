// SPDX-License-Identifier: MIT

use std::os::unix::fs::PermissionsExt;

use super::*;

fn picture(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    fs::write(&path, b"not really a picture").expect("picture");
    path
}

fn enabled_store(home: &Path) -> PictureTextStore {
    let store = PictureTextStore::new(home.join("cache/picture-text/index.json"));
    store.enable();
    store
}

/// Reads every picture as its own file name, and lists what was read.
fn pass(store: &PictureTextStore, folders: &[PathBuf]) -> (PassEnd, Vec<PathBuf>) {
    let mut read = Vec::new();
    let end = store.run_pass(
        folders,
        &AtomicBool::new(false),
        |path| {
            read.push(path.to_path_buf());
            Reading::Text(format!(
                "Name: {}",
                path.file_name().expect("name").to_string_lossy()
            ))
        },
        |_| {},
    );
    read.sort();
    (end, read)
}

fn everything(store: &PictureTextStore, query: &str) -> Vec<(PathBuf, String)> {
    store.search(&fold_for_search(query), |_| true, MAX_TEXT_MATCHES)
}

#[test]
fn only_pictures_in_the_chosen_folders_are_read_and_unchanged_ones_only_once() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    let card = picture(&pictures, "card.PNG");
    let scan = picture(&pictures, "scans/scan.jpg");
    picture(&pictures, "notes.txt");
    picture(&pictures, ".hidden/secret.png");
    picture(home.path(), "Downloads/outside.png");
    std::os::unix::fs::symlink(home.path().join("Downloads"), pictures.join("linked"))
        .expect("link");
    let store = enabled_store(home.path());

    assert_eq!(
        pass(&store, std::slice::from_ref(&pictures)),
        (PassEnd::Finished, vec![card, scan.clone()])
    );
    assert_eq!(
        pass(&store, std::slice::from_ref(&pictures)).1,
        Vec::<PathBuf>::new()
    );

    fs::write(&scan, b"a changed picture").expect("change");
    assert_eq!(
        pass(&store, std::slice::from_ref(&pictures)).1,
        vec![scan.clone()]
    );

    fs::remove_file(&scan).expect("remove");
    pass(&store, &[pictures]);
    assert_eq!(store.picture_count(), 1);
}

#[test]
fn the_stored_text_is_private_survives_a_restart_and_is_deleted_when_turned_off() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    picture(&pictures, "card.png");
    let store = enabled_store(home.path());
    pass(&store, &[pictures]);

    let file = home.path().join("cache/picture-text/index.json");
    let mode = |path: &Path| fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(file.parent().expect("folder")), 0o700);

    let restarted = enabled_store(home.path());
    assert_eq!(everything(&restarted, "card").len(), 1);

    restarted.disable_and_clear().expect("clear");
    assert!(!file.exists());
    assert!(!restarted.is_enabled());
    assert!(everything(&restarted, "card").is_empty());
}

#[test]
fn search_ignores_case_and_shows_the_line_that_matched() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    let card = picture(&pictures, "card.png");
    let store = enabled_store(home.path());
    store.run_pass(
        &[pictures],
        &AtomicBool::new(false),
        |_| Reading::Text("REPUBLIC OF INDIA\nName: JOSÉ SHRIKANAN\nBorn 1990".to_owned()),
        |_| {},
    );

    assert_eq!(
        everything(&store, "josé shri"),
        vec![(card.clone(), "Name: JOSÉ SHRIKANAN".to_owned())]
    );
    assert!(everything(&store, "jo").is_empty(), "too short to search");
    assert!(everything(&store, "passport").is_empty());
    let none_admitted = store.search(&fold_for_search("india"), |_| false, MAX_TEXT_MATCHES);
    assert!(none_admitted.is_empty());
}

#[test]
fn results_are_limited_and_long_lines_are_cut_around_the_match() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    for index in 0..(MAX_TEXT_MATCHES + 5) {
        picture(&pictures, &format!("receipt-{index:02}.png"));
    }
    let store = enabled_store(home.path());
    let line = format!("{} TOTAL 42.00 {}", "x".repeat(100), "y".repeat(100));
    store.run_pass(
        &[pictures],
        &AtomicBool::new(false),
        |_| Reading::Text(line.clone()),
        |_| {},
    );

    let found = everything(&store, "total 42");
    assert_eq!(found.len(), MAX_TEXT_MATCHES);
    let cut = &found[0].1;
    assert!(cut.contains("TOTAL 42.00"));
    assert!(cut.starts_with('…') && cut.ends_with('…'));
    assert_eq!(cut.chars().count(), SNIPPET_CHARS + 2);
}

#[test]
fn reading_stops_between_pictures_and_keeps_what_it_read() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    for name in ["a.png", "b.png", "c.png"] {
        picture(&pictures, name);
    }
    let store = enabled_store(home.path());
    let stop = AtomicBool::new(false);
    let mut reads = 0;
    let end = store.run_pass(
        &[pictures],
        &stop,
        |_| {
            reads += 1;
            stop.store(true, Ordering::Relaxed);
            Reading::Text("text".to_owned())
        },
        |_| {},
    );
    assert_eq!(
        (end, reads, store.picture_count()),
        (PassEnd::Stopped, 1, 1)
    );
}

#[test]
fn nothing_is_kept_when_turned_off_while_a_picture_is_read() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    picture(&pictures, "card.png");
    let store = enabled_store(home.path());
    let end = store.run_pass(
        &[pictures],
        &AtomicBool::new(false),
        |_| {
            store.disable_and_clear().expect("clear");
            Reading::Text("ID 1234".to_owned())
        },
        |_| {},
    );
    assert_eq!(end, PassEnd::Stopped);
    assert_eq!(store.picture_count(), 0);
    assert!(!home.path().join("cache/picture-text/index.json").exists());
}

#[test]
fn removing_a_folder_forgets_its_text_at_once() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    let scans = home.path().join("Scans");
    picture(&pictures, "photo.png");
    picture(&scans, "card.png");
    let store = enabled_store(home.path());
    pass(&store, &[pictures.clone(), scans]);

    store.retain_folders(&[pictures]).expect("retain");
    assert!(everything(&store, "card").is_empty());
    let restarted = enabled_store(home.path());
    assert!(everything(&restarted, "card").is_empty());
    assert_eq!(everything(&restarted, "photo").len(), 1);
}

#[test]
fn an_unreadable_picture_is_not_tried_again_until_it_changes() {
    let home = tempfile::tempdir().expect("home");
    let pictures = home.path().join("Pictures");
    picture(&pictures, "broken.png");
    let store = enabled_store(home.path());
    let mut reads = 0;
    for _ in 0..2 {
        store.run_pass(
            std::slice::from_ref(&pictures),
            &AtomicBool::new(false),
            |_| {
                reads += 1;
                Reading::Unreadable
            },
            |_| {},
        );
    }
    assert_eq!(reads, 1);
}

#[test]
fn a_damaged_index_file_starts_over() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("cache/picture-text/index.json");
    fs::create_dir_all(file.parent().expect("folder")).expect("folder");
    fs::write(&file, b"{ not json").expect("damage");
    let store = enabled_store(home.path());
    assert_eq!(store.picture_count(), 0);
}

#[test]
fn only_one_process_reads_at_a_time() {
    let home = tempfile::tempdir().expect("home");
    let store = enabled_store(home.path());
    let other = enabled_store(home.path());
    let held = store.try_lock_reading().expect("lock").expect("free");
    assert!(other.try_lock_reading().expect("lock").is_none());
    drop(held);
    assert!(other.try_lock_reading().expect("lock").is_some());
}
