// SPDX-License-Identifier: MIT

use super::{change::repository, *};
use crate::services::git::{Changer, Denied, Tracking};

fn with_a_commit() -> (Repository, Changer) {
    let repository = repository();
    repository.write("a", "1\n");
    repository.commit();
    let changer = Changer::open(&repository.top, None).expect("open");
    (repository, changer)
}

fn names(changer: &Changer) -> Vec<(String, bool)> {
    let branches = changer.branches().expect("branches").into_iter();
    branches
        .map(|branch| (branch.name, branch.current))
        .collect()
}

#[test]
fn a_new_branch_takes_unfinished_work_along() {
    let (repository, changer) = with_a_commit();
    repository.write("a", "unfinished\n");
    changer.create_branch("fünf/x").expect("create");
    assert_eq!(
        names(&changer),
        [("fünf/x".to_owned(), true), ("main".to_owned(), false)]
    );
    let text = fs::read_to_string(repository.top.join("a")).expect("file");
    assert_eq!(text, "unfinished\n");
    changer.rename_branch("fünf/x", "six").expect("rename");
    changer.switch("main").expect("switch");
    assert_eq!(
        names(&changer),
        [("main".to_owned(), true), ("six".to_owned(), false)]
    );
}

#[test]
fn a_switch_that_would_overwrite_work_is_refused() {
    let (repository, changer) = with_a_commit();
    changer.create_branch("side").expect("create");
    repository.write("a", "side\n");
    repository.commit();
    changer.switch("main").expect("switch");
    repository.write("a", "mine\n");
    let refused = changer.switch("side");
    assert!(
        matches!(refused, Err(Denied::WouldOverwrite(_))),
        "{refused:?}"
    );
    let text = fs::read_to_string(repository.top.join("a")).expect("file");
    assert_eq!(text, "mine\n");
}

#[test]
fn a_deleted_branch_says_what_only_it_had_and_comes_back() {
    let (repository, changer) = with_a_commit();
    changer.create_branch("side").expect("create");
    repository.write("b", "1\n");
    repository.commit();
    let id = repository.git(&["rev-parse", "HEAD"]);
    changer.switch("main").expect("switch");
    assert_eq!(changer.commits_only_on("side"), Ok(1));
    assert_eq!(changer.commits_only_on("main"), Ok(0));
    let main = repository.git(&["rev-parse", "main"]);
    assert_eq!(changer.delete_branch("side", &main), Err(Denied::Moved));
    changer.delete_branch("side", &id).expect("delete");
    assert_eq!(names(&changer), [("main".to_owned(), true)]);
    changer.bring_back("side", &id).expect("back");
    assert_eq!(repository.git(&["rev-parse", "side"]), id);
}

#[test]
fn names_git_would_misread_are_refused() {
    let (_repository, changer) = with_a_commit();
    for name in ["", "a b", "-x", "a..b", "@", "HEAD", "x.lock", "@{-1}"] {
        assert_eq!(
            changer.create_branch(name),
            Err(Denied::BadName),
            "{name:?}"
        );
    }
}

#[test]
fn a_branch_knows_how_far_it_is_from_the_server() {
    let (repository, changer) = with_a_commit();
    repository.git(&["config", "remote.origin.url", "https://example.invalid/x"]);
    let fetch = "+refs/heads/*:refs/remotes/origin/*";
    repository.git(&["config", "remote.origin.fetch", fetch]);
    repository.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let head = [
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ];
    repository.git(&head);
    repository.git(&["branch", "-q", "--set-upstream-to=origin/main"]);
    repository.write("a", "2\n");
    repository.commit();
    let tracking = |changer: &Changer| {
        let branches = changer.branches().expect("branches");
        let main = branches.iter().find(|branch| branch.current).cloned();
        let upstream = main.and_then(|main| main.upstream).expect("upstream");
        (branches.len(), upstream.name, upstream.tracking)
    };
    let ahead = Tracking {
        ahead: 1,
        behind: 0,
    };
    assert_eq!(
        tracking(&changer),
        (2, "origin/main".to_owned(), Some(ahead))
    );
    repository.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    assert_eq!(tracking(&changer).2, None);
}

#[test]
fn a_branch_of_the_server_is_followed_under_its_own_name() {
    let (repository, changer) = with_a_commit();
    let address = "https://example.invalid/x.git";
    changer.add_remote(address).expect("remote");
    repository.git(&["update-ref", "refs/remotes/origin/feat/a", "HEAD"]);
    changer.follow("origin/feat/a").expect("follow");
    let branches = changer.branches().expect("branches");
    let current = branches.iter().find(|branch| branch.current);
    let current = current.expect("current");
    assert_eq!(current.name, "feat/a");
    let upstream = current.upstream.as_ref().map(|up| up.name.as_str());
    assert_eq!(upstream, Some("origin/feat/a"));
}

#[test]
fn only_branches_whose_work_is_in_main_are_done() {
    let (repository, changer) = with_a_commit();
    for name in ["done", "open"] {
        changer.create_branch(name).expect("create");
        repository.write(name, "1\n");
        repository.commit();
        changer.switch("main").expect("switch");
    }
    changer.create_branch("fresh").expect("create");
    changer.switch("main").expect("switch");
    repository.git(&["merge", "-q", "--no-ff", "-m", "merge", "done"]);
    repository.git(&["branch", "-q", "-f", "fresh", "main"]);
    let done = |changer: &Changer| -> Vec<String> {
        let branches = changer.merged_branches().expect("branches").into_iter();
        branches.map(|branch| branch.name).collect()
    };
    assert_eq!(done(&changer), ["done"]);
    changer.switch("open").expect("switch");
    assert_eq!(done(&changer), ["done"], "main itself is never offered");
}
