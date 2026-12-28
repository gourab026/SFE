// SPDX-License-Identifier: MIT

use super::*;

fn names(backups: &Backups) -> Vec<String> {
    let folders = backups.drive("drive").expect("a backup").folders();
    folders.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn a_folder_keeps_its_place_on_the_drive_when_others_come_and_go() {
    let mut backups = Backups::default();
    let sources = ["/a/Documents", "/b/documents", "/c/Older Versions"].map(PathBuf::from);
    backups.set("drive", "desk", &sources);
    assert_eq!(
        names(&backups),
        ["Documents", "documents 2", "Older Versions 2"]
    );

    backups.set(
        "drive",
        "renamed",
        &["/d/Documents", "/b/documents"].map(PathBuf::from),
    );
    assert_eq!(names(&backups), ["Documents 3", "documents 2"]);
    let root = backups
        .drive("drive")
        .map(|drive| drive.root("/m".as_ref()));
    assert_eq!(root, Some("/m/SFE Backup/desk".into()));

    let saved = toml::to_string(&backups).expect("saved");
    assert_eq!(
        toml::from_str::<Backups>(&saved).ok(),
        Some(backups.clone())
    );
    backups.set("drive", "desk", &[]);
    assert!(backups.is_empty());
}

#[test]
fn folder_names_fit_every_drive() {
    for (name, fitting) in [
        ("desk", "desk"),
        ("a:b/c", "a_b_c"),
        (" .hidden. ", "hidden"),
        ("..", "Computer"),
        ("", "Computer"),
    ] {
        assert_eq!(folder_name(name), fitting, "{name:?}");
    }
}
