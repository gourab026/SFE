// SPDX-License-Identifier: MIT

use super::*;

/// A repository with one commit for each text.
fn with(texts: &[&str]) -> (Repository, Changer) {
    let repository = change::repository();
    for text in texts {
        repository.write("a.txt", text);
        repository.git(&["add", "a.txt"]);
        repository.git(&["commit", "-q", "-m", text]);
    }
    let changer = Changer::open(&repository.top, None).expect("open");
    (repository, changer)
}

fn newest(repository: &Repository) -> String {
    repository.git(&["rev-parse", "HEAD"])
}

#[test]
fn undoing_keeps_the_changes_ticked_down_to_the_first_commit() {
    let (repository, changer) = with(&["one", "two"]);
    let undone = changer.undo_commit(&newest(&repository));
    assert_eq!(undone.as_deref(), Ok("two"));
    assert_eq!(repository.git(&["log", "--format=%s"]), "one");
    assert_eq!(
        repository.git(&["diff", "--cached", "--name-only"]),
        "a.txt"
    );

    let undone = changer.undo_commit(&newest(&repository));
    assert_eq!(undone.as_deref(), Ok("one"));
    assert_eq!(changer.head(), Ok(None));
    assert_eq!(repository.git(&["ls-files", "--cached"]), "a.txt");
    assert_eq!(
        fs::read_to_string(repository.top.join("a.txt")).expect("file"),
        "two"
    );
}

#[test]
fn the_first_commit_stays_when_no_branch_is_checked_out() {
    let (repository, changer) = with(&["one"]);
    repository.git(&["checkout", "-q", "--detach"]);
    let first = newest(&repository);
    assert_eq!(changer.undo_commit(&first), Err(Denied::NoBranch));
    assert_eq!(newest(&repository), first);
}

#[test]
fn amending_adds_the_ticked_changes_and_a_new_message() {
    let (repository, changer) = with(&["one", "two"]);
    repository.write("b.txt", "new");
    repository.git(&["add", "b.txt"]);
    let seen = newest(&repository);
    let amended = changer.amend("better", &seen).expect("amend");
    assert_eq!(amended, Some(newest(&repository)));
    assert_eq!(repository.git(&["log", "--format=%s"]), "better\none");
    assert_eq!(
        repository.git(&["show", "--format=", "--name-only", "HEAD"]),
        "a.txt\nb.txt"
    );
    assert_eq!(changer.amend("again", &seen), Err(Denied::Moved));
}

#[test]
fn a_commit_on_a_server_or_during_a_merge_is_left_alone() {
    let (repository, changer) = with(&["one", "two"]);
    let seen = newest(&repository);
    repository.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert_eq!(changer.undo_commit(&seen), Err(Denied::Sent));
    assert_eq!(changer.amend("x", &seen), Err(Denied::Sent));

    repository.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    fs::write(repository.top.join(".git/MERGE_HEAD"), &seen).expect("merge");
    let unfinished = Denied::Unfinished(Unfinished::Merge);
    assert_eq!(changer.undo_commit(&seen), Err(unfinished));
    assert_eq!(newest(&repository), seen);
}
