// SPDX-License-Identifier: MIT

use super::*;

/// `main` after a merge of `side` that stopped at `text`, `gone` and `picture`.
fn merging() -> (Repository, Changer, String) {
    let repository = change::repository();
    let commit = |text: &str, picture: &str| {
        repository.write("text", text);
        repository.write("picture", picture);
        repository.commit();
    };
    repository.write("gone", "one\n");
    commit("1\n2\n3\n4\n5\n6\n7\n8\n", "\0one");
    repository.git(&["switch", "-q", "-c", "side"]);
    repository.write("gone", "theirs\n");
    commit("1\nT2\n3\n4\n5\n6\nT7\n8\n", "\0theirs");
    repository.git(&["switch", "-q", "main"]);
    fs::remove_file(repository.top.join("gone")).expect("remove");
    commit("1\nM2\n3\n4\n5\n6\nM7\n8\n", "\0mine");
    let seen = repository.git(&["rev-parse", "HEAD"]);
    repository.git(&["branch", "-q", "--set-upstream-to=side"]);
    let changer = Changer::open(&repository.top, None).expect("open");
    assert_eq!(changer.merge_upstream(&seen), Ok(Merged::Conflicts));
    (repository, changer, seen)
}

fn read(repository: &Repository, name: &str) -> String {
    fs::read_to_string(repository.top.join(name)).expect("file")
}

fn unsolved(changer: &Changer) -> Vec<String> {
    let files = changer.conflict_files().expect("files").into_iter();
    let unsolved = files.filter(|file| !file.solved);
    unsolved
        .map(|file| file.path.display().to_string())
        .collect()
}

#[test]
fn conflicts_are_solved_one_by_one_and_the_merge_is_completed() {
    let (repository, changer, seen) = merging();
    assert_eq!(unsolved(&changer), ["gone", "picture", "text"]);
    assert_eq!(changer.complete_merge(&seen), Err(Denied::Conflict));

    let text = Path::new("text");
    let conflicted = changer.conflicts_in(text).expect("conflicts");
    assert_eq!(conflicted.count(), 2);
    changer
        .solve(text, &conflicted, &[Choice::Both, Choice::Open])
        .expect("first");
    assert!(read(&repository, "text").starts_with("1\nM2\nT2\n3\n"));
    let stale = changer.solve(text, &conflicted, &[Choice::Mine, Choice::Mine]);
    assert_eq!(stale, Err(Denied::Moved));
    assert_eq!(changer.mark_solved(text), Err(Denied::Conflict));
    let conflicted = changer.conflicts_in(text).expect("conflicts");
    changer
        .solve(text, &conflicted, &[Choice::Theirs])
        .expect("second");
    assert_eq!(read(&repository, "text"), "1\nM2\nT2\n3\n4\n5\n6\nT7\n8\n");

    let trash = |path: &Path| fs::remove_file(path);
    let picture = Path::new("picture");
    let whole = changer.conflicts_in(picture);
    assert_eq!(whole, Err(Denied::WholeFileOnly));
    changer
        .take(picture, Version::Theirs, trash)
        .expect("theirs");
    assert_eq!(read(&repository, "picture"), "\0theirs");
    changer
        .take(Path::new("gone"), Version::Mine, trash)
        .expect("mine");
    assert!(!repository.top.join("gone").exists());

    assert!(unsolved(&changer).is_empty());
    let done = changer.complete_merge(&seen).expect("complete");
    assert_eq!(done, Some(repository.git(&["rev-parse", "HEAD"])));
    assert_eq!(
        repository.git(&["log", "-1", "--format=%B"]),
        "Merge side into main"
    );
    assert_eq!(repository.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_cancelled_merge_leaves_everything_as_before() {
    let (repository, changer, seen) = merging();
    let trash = |path: &Path| fs::remove_file(path);
    changer
        .take(Path::new("picture"), Version::Theirs, trash)
        .expect("theirs");
    changer.cancel_merge().expect("cancel");
    assert_eq!(repository.git(&["rev-parse", "HEAD"]), seen);
    assert_eq!(repository.git(&["status", "--porcelain"]), "");
    assert_eq!(read(&repository, "picture"), "\0mine");
    assert_eq!(changer.cancel_merge(), Err(Denied::Moved));
}

#[test]
fn a_file_stays_when_it_cannot_go_to_the_trash() {
    let (repository, changer, _) = merging();
    let picture = Path::new("picture");
    let refused = changer.take(picture, Version::Theirs, |_| {
        Err(std::io::ErrorKind::PermissionDenied.into())
    });
    assert_eq!(refused, Err(Denied::NotInTrash(picture.to_owned())));
    assert_eq!(read(&repository, "picture"), "\0mine");
}

#[test]
fn a_rebase_begun_elsewhere_is_left_to_the_terminal() {
    let (repository, changer, seen) = merging();
    repository.git(&["merge", "--abort"]);
    assert!(!repository.try_git(&["rebase", "side"]).status.success());
    let rebase = Denied::Unfinished(Unfinished::Rebase);
    assert_eq!(changer.unfinished(), Ok(Some(Unfinished::Rebase)));
    assert_eq!(changer.cancel_merge(), Err(rebase.clone()));
    assert_eq!(changer.conflicts_in(Path::new("text")), Err(rebase));
    assert_eq!(repository.git(&["rev-parse", "main"]), seen);
}

#[test]
fn marks_that_do_not_fit_together_are_not_taken_apart() {
    let repository = merging();
    for (text, count) in [
        ("<<<<<<< a\nm\n=======\nt\n>>>>>>> b\n", Some(1)),
        (
            "Title\n=======\n<<<<<<< a\r\n=======\r\nt\r\n>>>>>>> b\r\n",
            Some(1),
        ),
        ("<<<<<<< a\nm\n||||||| c\n=======\n>>>>>>> b", Some(1)),
        ("<<<<<<< a\nm\n=======\nt\n=======\nt\n>>>>>>> b\n", None),
        ("<<<<<<< a\nm\n>>>>>>> b\n", None),
        ("<<<<<<< a\nm\n=======\nt\n", None),
        ("edited\n", Some(0)),
    ] {
        repository.0.write("text", text);
        let found = repository.1.conflicts_in(Path::new("text"));
        let expected = count.ok_or(Denied::WholeFileOnly);
        assert_eq!(found.map(|found| found.count()), expected, "{text}");
    }
}

#[test]
fn a_merge_says_what_comes_in_and_how_much_is_left() {
    let (repository, changer, _) = merging();
    let left = |changer: &Changer| -> Vec<(String, Option<usize>)> {
        let files = changer.merging().expect("merging").files.into_iter();
        files
            .map(|(file, left)| (file.path.display().to_string(), left))
            .collect()
    };
    let named =
        |names: [(&str, Option<usize>); 3]| names.map(|(name, left)| (name.to_owned(), left));
    let before = named([("gone", None), ("picture", None), ("text", Some(2))]);
    assert_eq!(left(&changer), before);
    let theirs = changer.merging().expect("merging").theirs;
    assert_eq!(theirs.id, repository.git(&["rev-parse", "side"]));

    let text = Path::new("text");
    let conflicted = changer.conflicts_in(text).expect("conflicts");
    let own = Choice::Own(b"own\n".to_vec());
    changer
        .solve(text, &conflicted, &[own, Choice::Mine])
        .expect("solve");
    assert_eq!(read(&repository, "text"), "1\nown\n3\n4\n5\n6\nM7\n8\n");
    assert_eq!(left(&changer)[2].1, Some(0));
}

#[test]
fn a_solved_file_gets_its_conflicts_back() {
    let (repository, changer, _) = merging();
    let trash = |path: &Path| fs::remove_file(path);
    let [text, picture, gone] = ["text", "picture", "gone"].map(Path::new);
    assert_eq!(changer.reopen(text, trash), Err(Denied::Moved));
    let conflicted = changer.conflicts_in(text).expect("conflicts");
    changer
        .solve(text, &conflicted, &[Choice::Mine, Choice::Theirs])
        .expect("solve");
    for path in [picture, gone] {
        changer.take(path, Version::Mine, trash).expect("mine");
    }
    assert!(unsolved(&changer).is_empty());
    for path in [text, picture, gone] {
        changer.reopen(path, trash).expect("reopen");
    }
    assert_eq!(unsolved(&changer), ["gone", "picture", "text"]);
    assert_eq!(changer.conflicts_in(text).map(|found| found.count()), Ok(2));
    assert_eq!(read(&repository, "gone"), "theirs\n");
}
