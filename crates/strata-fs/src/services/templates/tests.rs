// SPDX-License-Identifier: MIT

use std::{fs, os::unix::fs::symlink};

use super::*;

#[test]
fn only_visible_files_are_templates_in_name_order() {
    let fixture = tempfile::tempdir().expect("templates folder");
    let folder = fixture.path();
    for name in ["letter.odt", "Budget.ods", ".hidden", "letter.odt~"] {
        fs::write(folder.join(name), b"").expect("template");
    }
    fs::create_dir(folder.join("more")).expect("folder");
    symlink("Budget.ods", folder.join("linked.ods")).expect("link");
    symlink("missing", folder.join("broken")).expect("broken link");

    let found = read(folder);

    let names: Vec<_> = found
        .files
        .iter()
        .map(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .expect("name")
        })
        .collect();
    assert_eq!(names, ["Budget.ods", "letter.odt", "linked.ods"]);
    assert_eq!(found.folder.as_deref(), Some(folder));
}

#[test]
fn a_missing_folder_offers_nothing() {
    let fixture = tempfile::tempdir().expect("fixture");
    assert_eq!(read(&fixture.path().join("gone")), Templates::default());
}
