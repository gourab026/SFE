// SPDX-License-Identifier: MIT

use super::*;

fn with(texts: &[&str]) -> (Repository, Changer) {
    let repository = change::repository();
    for text in texts {
        repository.write("f", text);
        repository.commit();
    }
    let changer = Changer::open(&repository.top, None).expect("open");
    (repository, changer)
}

fn id(repository: &Repository, name: &str) -> String {
    repository.git(&["rev-parse", name])
}

#[test]
fn a_commit_lists_its_files_also_the_first_one() {
    let (repository, changer) = with(&["1\n2\n3\n4\n"]);
    let files = |name: &str| {
        let commit = id(&repository, name);
        let files = changer.committed_files(&commit).expect("files");
        let diffs = files
            .iter()
            .map(|file| changer.committed_diff(&commit, file).expect("diff"));
        let choices: Vec<usize> = diffs.map(|diff| diff.choices()).collect();
        (files, choices)
    };
    let (first, lines) = files("HEAD");
    assert_eq!((first[0].change, lines), (Change::New, vec![4]));

    repository.git(&["mv", "f", "new\nname"]);
    repository.write("new\nname", "1\n2\n3\n4\n5\n");
    repository.commit();
    let (second, lines) = files("HEAD");
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].from, Some(PathBuf::from("f")));
    assert_eq!((second[0].change, lines), (Change::Renamed, vec![1]));
    let count = Count {
        added: 1,
        removed: 0,
    };
    assert_eq!(second[0].count, Some(count));
}

#[test]
fn commits_no_server_has_are_named() {
    let (repository, changer) = with(&["1\n", "2\n"]);
    assert_eq!(changer.not_pushed(), Ok(None));
    repository.git(&["remote", "add", "origin", "/nowhere"]);
    repository.git(&["update-ref", "refs/remotes/origin/main", "HEAD~1"]);
    let newest = id(&repository, "HEAD");
    assert_eq!(changer.not_pushed(), Ok(Some([newest].into())));
    assert_eq!(changer.history_length(), Ok(2));
}

#[test]
fn an_older_version_comes_back_and_the_present_one_is_kept() {
    let (repository, changer) = with(&["1\n", "2\n"]);
    repository.write("f", "unfinished\n");
    let trashed = repository.directory.path().join("trashed");
    let restore = |commit: &str, path: &str| {
        changer.restore_version(commit, Path::new(path), |place| fs::rename(place, &trashed))
    };
    let first = id(&repository, "HEAD~1");
    assert_eq!(restore(&first, "missing"), Err(Denied::Moved));
    restore(&first, "f").expect("restore");
    let read = |path: &Path| fs::read_to_string(path).expect("file");
    assert_eq!(read(&repository.top.join("f")), "1\n");
    assert_eq!(read(&trashed), "unfinished\n");
}

#[test]
fn an_older_version_is_not_written_through_a_link() {
    let (repository, changer) = with(&["1\n"]);
    let (folder, outside) = (
        repository.top.join("folder"),
        repository.directory.path().join("outside"),
    );
    fs::create_dir(&folder).expect("folder");
    repository.write("folder/a", "1\n");
    repository.commit();
    fs::rename(&folder, &outside).expect("move");
    std::os::unix::fs::symlink(&outside, &folder).expect("link");
    let result = changer.restore_version("HEAD", Path::new("folder/a"), |_| {
        panic!("nothing goes to the Trash")
    });
    assert_eq!(result, Err(Denied::WouldOverwrite(vec!["folder".into()])));
    assert!(folder.is_symlink());
}

#[test]
fn a_commit_is_reversed_or_nothing_is_left_behind() {
    let (repository, changer) = with(&["1\n", "2\n"]);
    let seen = id(&repository, "HEAD");
    changer.revert(&seen, &seen).expect("revert");
    let text = fs::read_to_string(repository.top.join("f")).expect("file");
    assert_eq!(text, "1\n");

    let now = id(&repository, "HEAD");
    let first = id(&repository, "HEAD~2");
    repository.write("f", "3\n");
    repository.commit();
    assert_eq!(changer.revert(&first, &now), Err(Denied::Moved));
    let now = id(&repository, "HEAD");
    assert_eq!(changer.revert(&seen, &now), Err(Denied::Conflict));
    assert_eq!(repository.git(&["status", "--porcelain"]), "");
    assert_eq!(id(&repository, "HEAD"), now);
}
