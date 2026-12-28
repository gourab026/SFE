// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_repository_is_shown_before_and_after_its_first_commit() {
    let repository = change::repository();
    repository.git(&["symbolic-ref", "HEAD", "refs/heads/feat/new"]);
    repository.write("f", "1\n");
    let changer = Changer::open(&repository.top, None).expect("open");
    let empty = changer.look().expect("look");
    assert_eq!(empty.branch.as_deref(), Some("feat/new"));
    assert_eq!((empty.head, empty.last), (None, None));
    assert_eq!(empty.files.len(), 1);

    repository.commit();
    let look = changer.look().expect("look");
    assert_eq!(look.head, Some(repository.git(&["rev-parse", "HEAD"])));
    assert_eq!(look.last.as_ref().map(|last| last.id.clone()), look.head);
    assert!(look.files.is_empty() && !look.last_sent);
    assert_eq!(look.to_push(), 0, "there is nowhere to push to");
}

#[test]
fn commits_to_push_and_pull_are_counted() {
    let repository = change::repository();
    for text in ["1\n", "2\n", "3\n"] {
        repository.write("f", text);
        repository.commit();
    }
    let changer = Changer::open(&repository.top, None).expect("open");
    changer
        .add_remote("https://example.invalid/x.git")
        .expect("remote");
    assert_eq!(changer.look().expect("look").to_push(), 3);

    let main = repository.git(&["symbolic-ref", "--short", "HEAD"]);
    repository.git(&["update-ref", "refs/remotes/origin/x", "HEAD"]);
    repository.git(&["branch", "--set-upstream-to=origin/x"]);
    repository.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let look = changer.look().expect("look");
    assert_eq!(look.current().map(|branch| branch.name.clone()), Some(main));
    assert_eq!((look.to_push(), look.to_pull()), (0, 1));
    assert!(look.last_sent);
}

#[test]
fn only_addresses_of_servers_are_taken() {
    let repository = change::repository();
    let changer = Changer::open(&repository.top, None).expect("open");
    for address in [
        "--upload-pack=x",
        "ext::sh -c x",
        "/tmp/x",
        "https://",
        "a b@c:d",
    ] {
        let refused = Err(Denied::Server(Trouble::Address));
        assert_eq!(changer.add_remote(address), refused, "{address}");
    }
    changer
        .add_remote("git@example.invalid:me/x.git")
        .expect("remote");
    assert_eq!(changer.remotes(), Ok(vec!["origin".to_owned()]));
}
