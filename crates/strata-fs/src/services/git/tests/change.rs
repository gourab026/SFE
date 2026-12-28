// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::{Changer, Denied};

/// A repository that names its own author, so commits work without the user's settings.
pub(super) fn repository() -> Repository {
    let repository = Repository::empty();
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
    ] {
        repository.git(&["config", key, value]);
    }
    repository
}

fn stage(repository: &Repository, text: &str) {
    repository.write("a.txt", text);
    repository.git(&["add", "a.txt"]);
}

#[test]
fn the_first_and_the_next_commit_follow_what_the_user_saw() {
    let repository = repository();
    let changer = Changer::open(&repository.top, None).expect("open");
    stage(&repository, "one\n");
    let first = changer.commit("one", None).expect("first");
    assert_eq!(first, Some(repository.git(&["rev-parse", "HEAD"])));
    stage(&repository, "two\n");
    changer.commit("two", first.as_deref()).expect("second");
    assert_eq!(repository.git(&["log", "--format=%s"]), "two\none");
}

#[test]
fn a_commit_made_elsewhere_in_between_stops_the_change() {
    let repository = repository();
    let changer = Changer::open(&repository.top, None).expect("open");
    stage(&repository, "one\n");
    repository.git(&["commit", "-q", "-m", "terminal"]);
    stage(&repository, "two\n");
    assert_eq!(changer.commit("two", None), Err(Denied::Moved));
    assert_eq!(repository.git(&["log", "--format=%s"]), "terminal");
}

#[test]
fn commands_a_repository_brings_need_approval_in_their_present_form() {
    let repository = repository();
    let trap = repository.trap();
    repository.git(&["config", "filter.x.clean", &trap]);
    let ask = |approved: Option<&str>| match Changer::open(&repository.top, approved) {
        Err(Denied::Ask(programs)) => Some(programs.fingerprint),
        Err(denied) => panic!("{denied:?}"),
        Ok(_) => None,
    };
    let approved = ask(None).expect("asks");
    assert_eq!(ask(Some(&approved)), None);
    repository.git(&["config", "filter.x.clean", "other"]);
    assert!(ask(Some(&approved)).is_some());
    assert!(!repository.marker().exists());
}
