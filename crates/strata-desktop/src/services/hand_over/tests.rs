// SPDX-License-Identifier: MIT

use std::ffi::OsStr;

use super::*;

#[test]
fn names_that_look_like_options_are_handed_over_as_paths() {
    let files = [PathBuf::from("/home/me/-rf $(x).txt"), "/b c.pdf".into()];
    let command = quiet("/usr/bin/true".into(), files.iter().map(PathBuf::as_path));
    let arguments: Vec<&OsStr> = command.get_args().collect();
    assert_eq!(arguments, ["/home/me/-rf $(x).txt", "/b c.pdf"]);
}

#[test]
fn bluetooth_needs_an_adapter() {
    let class = tempfile::tempdir().expect("folder");
    assert!(!has_adapter(class.path()));
    assert!(!has_adapter(&class.path().join("missing")));
    fs::create_dir(class.path().join("hci0")).expect("adapter");
    assert!(has_adapter(class.path()));
}
