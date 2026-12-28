// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_build_folder_is_recognised_and_ignored_from_then_on() {
    let repository = change::repository();
    let project = repository.top.join("a [web]");
    fs::create_dir_all(project.join("node_modules")).expect("folder");
    fs::create_dir_all(repository.top.join("own")).expect("folder");
    for name in [
        "a [web]/package-lock.json",
        "a [web]/node_modules/f",
        "own/f",
        ".gitignore",
    ] {
        repository.write(name, "x");
    }
    repository.git(&["add", "a [web]/package-lock.json", ".gitignore"]);
    repository.git(&["commit", "-q", "-m", "start"]);
    let changer = Changer::open(&repository.top, None).expect("open");
    let folders = changer.build_folders(&changer.changes().expect("changes"));
    assert_eq!(folders, [PathBuf::from("a [web]/node_modules")]);

    changer.ignore(&folders[0]).expect("ignore");
    let list = fs::read_to_string(repository.top.join(".gitignore")).expect("list");
    assert_eq!(list, "x\n/a\\ \\[web]/node_modules/\n");
    let left = changer.changes().expect("changes").into_iter();
    let left: Vec<PathBuf> = left.map(|file| file.path).collect();
    assert_eq!(left, [PathBuf::from(".gitignore"), PathBuf::from("own/")]);
}
