// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::{progress, sync};

/// Two copies of one repository and the server between them.
struct Pair {
    server: PathBuf,
    mine: Repository,
    theirs: Repository,
}

impl Pair {
    fn new() -> Self {
        let mine = change::repository();
        let server = mine.directory.path().join("server.git");
        let address = server.to_str().expect("path");
        mine.git(&["init", "-q", "--bare", "-b", "main", address]);
        mine.git(&["remote", "add", "origin", address]);
        let theirs = Repository::empty();
        theirs.git(&["remote", "add", "origin", address]);
        let pair = Self {
            server,
            mine,
            theirs,
        };
        commit(&pair.mine, "a.txt", "one\n");
        pair.push().expect("first push");
        pair.theirs.git(&["pull", "-q", "origin", "main"]);
        pair
    }

    fn changer(&self) -> Changer {
        let mut changer = Changer::open(&self.mine.top, None).expect("open");
        changer.protocols = "file";
        changer
    }

    fn seen(&self) -> String {
        self.mine.git(&["rev-parse", "HEAD"])
    }

    fn push(&self) -> Result<(), Denied> {
        self.changer().push(&self.seen(), None, online())
    }

    fn pull(&self) -> Result<Pulled, Denied> {
        self.changer().pull(&self.seen(), online())
    }

    fn they_push(&self, name: &str, text: &str) {
        commit(&self.theirs, name, text);
        self.theirs.git(&["push", "-q", "origin", "main"]);
    }

    fn on_server(&self) -> String {
        let server = self.server.to_str().expect("path");
        self.mine
            .git(&["--git-dir", server, "log", "--format=%s", "main"])
    }
}

fn online() -> Online<'static> {
    static NEVER: AtomicBool = AtomicBool::new(false);
    Online {
        cancel: &NEVER,
        progress: &|_| {},
    }
}

fn commit(repository: &Repository, name: &str, text: &str) {
    repository.write(name, text);
    repository.git(&["add", name]);
    repository.git(&["commit", "-q", "-m", text.trim()]);
}

#[test]
fn a_push_publishes_the_branch_and_is_never_forced() {
    let pair = Pair::new();
    assert_eq!(
        pair.mine
            .git(&["rev-parse", "--abbrev-ref", "main@{upstream}"]),
        "origin/main"
    );
    pair.they_push("b.txt", "theirs\n");
    commit(&pair.mine, "a.txt", "mine\n");
    assert_eq!(pair.push(), Err(Denied::ServerAhead));
    assert_eq!(pair.on_server(), "theirs\none");

    assert_eq!(pair.pull(), Err(Denied::BothChanged(1)));
    let merged = pair.changer().merge_upstream(&pair.seen());
    assert_eq!(merged, Ok(Merged::Complete));
    assert_eq!(
        pair.mine.git(&["log", "-1", "--format=%s"]),
        "Merge origin/main into main"
    );
    pair.push().expect("push");
    assert!(pair.on_server().contains("mine"));
}

#[test]
fn a_pull_only_moves_forward_and_keeps_unfinished_work() {
    let pair = Pair::new();
    assert_eq!(pair.pull(), Ok(Pulled::Nothing));
    pair.they_push("a.txt", "theirs\n");
    pair.they_push("b.txt", "theirs too\n");
    pair.mine.write("a.txt", "unfinished\n");
    assert_eq!(
        pair.pull(),
        Err(Denied::WouldOverwrite(vec!["a.txt".into()]))
    );
    let text = || fs::read_to_string(pair.mine.top.join("a.txt")).expect("file");
    assert_eq!(text(), "unfinished\n");
    pair.mine.git(&["checkout", "-q", "--", "a.txt"]);
    assert_eq!(pair.pull(), Ok(Pulled::Commits(2)));
    assert_eq!(text(), "theirs\n");
}

#[test]
fn the_servers_reason_for_a_refusal_is_kept() {
    let pair = Pair::new();
    let hook = pair.server.join("hooks/pre-receive");
    fs::create_dir_all(pair.server.join("hooks")).expect("hooks");
    fs::write(&hook, "#!/bin/sh\necho 'main is protected' >&2\nexit 1\n").expect("hook");
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("executable");
    commit(&pair.mine, "a.txt", "mine\n");
    let refused = Trouble::Refused("main is protected".to_owned());
    assert_eq!(pair.push(), Err(Denied::Server(refused)));
}

#[test]
fn a_push_needs_one_clear_and_allowed_server() {
    let repository = Repository::with_a_commit();
    let changer = Changer::open(&repository.top, None).expect("open");
    let seen = repository.git(&["rev-parse", "HEAD"]);
    let push = |remote| changer.push(&seen, remote, online());
    assert_eq!(push(None), Err(Denied::NoRemote));
    assert_eq!(changer.pull(&seen, online()), Err(Denied::NoUpstream));

    repository.git(&["remote", "add", "one", "/nowhere"]);
    let address = Denied::Server(Trouble::Address);
    assert_eq!(push(None), Err(address.clone()));
    repository.git(&["remote", "add", "two", "/nowhere"]);
    let both = vec!["one".to_owned(), "two".to_owned()];
    assert_eq!(push(None), Err(Denied::WhichRemote(both)));
    assert_eq!(push(Some("two")), Err(address));

    repository.git(&["remote", "set-url", "one", "https://127.0.0.1:1/x.git"]);
    assert_eq!(push(Some("one")), Err(Denied::Server(Trouble::Offline)));
}

#[test]
fn gits_sentences_are_told_apart() {
    for (message, trouble) in [
        (
            "fatal: Authentication failed for 'https://x/'",
            Trouble::SignIn,
        ),
        (
            "fatal: could not read Username for 'https://x': terminal prompts disabled",
            Trouble::SignIn,
        ),
        (
            "git@x: Permission denied (publickey).\nfatal: Could not read from remote repository.",
            Trouble::SignIn,
        ),
        ("Host key verification failed.", Trouble::UnknownServer),
        (
            "ssh: Could not resolve hostname x: Name or service not known",
            Trouble::Offline,
        ),
        ("remote: Repository not found.", Trouble::NoSuchRepository),
    ] {
        let failure = Failure::Refused(Refusal {
            message: message.to_owned(),
            ..Refusal::default()
        });
        assert_eq!(sync::from_server(failure), Denied::Server(trouble));
    }
}

#[test]
fn progress_is_the_newest_complete_step() {
    let progress = |percent, bytes| Some(Progress { percent, bytes });
    for (printed, expected) in [
        ("", None),
        ("remote: Counting objects:  20% (1/5)\r", None),
        (
            "Writing objects:  45% (9/20)\rWriting obj",
            progress(45, None),
        ),
        (
            "Receiving objects:   1% (1/90)\rReceiving objects:  50% (45/90), 1.50 MiB | 2.00 MiB/s\r",
            progress(50, Some(1_572_864)),
        ),
        (
            "Writing objects: 100% (3/3), 200 bytes | 200.00 KiB/s, done.\nTotal 3 (delta 0)\n",
            progress(100, Some(200)),
        ),
    ] {
        assert_eq!(progress::latest(printed.as_bytes()), expected, "{printed}");
    }
}
