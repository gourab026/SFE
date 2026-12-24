// SPDX-License-Identifier: MIT

use super::*;

const TOKEN: &str = "ghp_SECRETSECRETSECRET";

/// A clone of `server`, whose `origin` then gets a GitHub address holding a token.
struct Clone {
    server: Repository,
    local: Repository,
}

impl Clone {
    fn new() -> Self {
        let server = Repository::with_a_commit();
        let directory = tempfile::tempdir().expect("directory");
        let top = directory.path().join("clone");
        server.git(&["clone", "-q", ".", top.to_str().expect("path")]);
        let local = Repository { directory, top };
        let address = format!("https://someone:{TOKEN}@github.com/example/shop-api.git");
        local.git(&["config", "remote.origin.url", &address]);
        Self { server, local }
    }

    fn fetch(&self) {
        let server = self.server.top.to_str().expect("path");
        self.local.git(&[
            "fetch",
            "-q",
            "--prune",
            server,
            "+refs/heads/*:refs/remotes/origin/*",
        ]);
    }

    fn published(&self) -> Published {
        self.local.published().expect("published")
    }

    fn pushed(&self) -> Option<String> {
        self.published().upstream.expect("upstream").pushed
    }
}

impl Repository {
    fn published(&self) -> Option<Published> {
        published(&self.top, &AtomicBool::new(false))
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    fn commit_at(&self, date: &str, subject: &str) {
        self.write("a.txt", subject);
        let output = Command::new("git")
            .args(["-c", "user.name=Test", "-c", "commit.gpgsign=false"])
            .args(["-c", "user.email=test@example.invalid", "-C"])
            .arg(&self.top)
            .args(["commit", "-q", "-a", "-m", subject])
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .expect("git");
        assert!(output.status.success(), "{output:?}");
    }

    /// Replaces HEAD by a copy that claims to be signed: showing it starts a checker.
    fn sign_head(&self) {
        let signature = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n -----END PGP SIGNATURE-----";
        let commit = self.git(&["cat-file", "commit", "HEAD"]);
        let signed = commit.replacen("\n\n", &format!("\n{signature}\n\n"), 1);
        let file = self.directory.path().join("signed");
        fs::write(&file, signed + "\n").expect("commit");
        let file = file.to_str().expect("path");
        let id = self.git(&["hash-object", "-t", "commit", "-w", file]);
        self.git(&["update-ref", "HEAD", &id]);
    }
}

fn address_of(remote: &str) -> Option<String> {
    GitHubRepository::from_remote(remote).map(|repository| repository.address())
}

#[test]
fn github_remotes_become_one_clean_address() {
    for remote in [
        "https://github.com/example/shop-api",
        "https://github.com/example/shop-api.git",
        "https://github.com/example/shop-api.git/",
        "http://www.github.com/example/shop-api",
        "HTTPS://GitHub.com:443/example/shop-api.git",
        "https://ghp_SECRET@github.com/example/shop-api.git",
        "https://someone:ghp_SECRET@github.com/example/shop-api.git",
        "https://x-access-token:a:b@c@github.com/example/shop-api",
        "ssh://git@github.com/example/shop-api.git",
        "ssh://git@ssh.github.com:443/example/shop-api.git",
        "git@github.com:example/shop-api.git",
        "git@github.com:/example/shop-api",
        "org-42@github.com:example/shop-api.git",
        "github.com:example/shop-api\n",
    ] {
        assert_eq!(
            address_of(remote).as_deref(),
            Some("https://github.com/example/shop-api"),
            "{remote}"
        );
    }
}

#[test]
fn other_remotes_have_no_github_address() {
    for remote in [
        "",
        "/srv/git/example/shop-api.git",
        "../github.com/example/shop-api",
        "file:///github.com/example/shop-api",
        "https://gitlab.com/example/shop-api.git",
        "git@gitlab.com:github.com/example.git",
        "git@github.com-work:example/shop-api.git",
        "https://github.com@evil.example/example/shop-api",
        "https://github.com.evil.example/example/shop-api",
        "https://evil.example/github.com/example/shop-api",
        "https://github.com/example",
        "https://github.com/example/",
        "https://github.com/example/shop-api/tree/main",
        "https://github.com/example/shop-api?token=ghp_SECRET",
        "https://github.com/example/shop-api#ghp_SECRET",
        "https://github.com/example/..",
        "https://github.com/ex%61mple/shop-api",
        "https://github.com/ghp:SECRET@example/shop-api",
    ] {
        assert_eq!(address_of(remote), None, "{remote}");
    }
}

#[test]
fn the_last_pushed_commit_is_the_newest_one_both_sides_have() {
    let clone = Clone::new();
    let first = clone.local.head();
    assert_eq!(clone.pushed(), Some(first.clone()), "up to date");

    clone.local.write("a.txt", "mine\n");
    clone.local.commit();
    assert_eq!(clone.pushed(), Some(first.clone()), "ahead");

    clone.server.write("b.txt", "theirs\n");
    clone.server.commit();
    clone.fetch();
    assert_eq!(clone.pushed(), Some(first.clone()), "diverged");

    clone.local.git(&["reset", "-q", "--hard", "HEAD~1"]);
    assert_eq!(clone.pushed(), Some(first), "behind");
}

#[test]
fn a_branch_is_known_by_its_name_on_the_remote() {
    let clone = Clone::new();
    clone
        .local
        .git(&["checkout", "-q", "-b", "mine", "--track", "origin/main"]);

    let published = clone.published();

    let repository = published.repository.expect("repository");
    assert_eq!(repository.to_string(), "example/shop-api");
    let upstream = published.upstream.expect("upstream");
    assert_eq!(
        (upstream.remote.as_str(), upstream.branch.as_str()),
        ("origin", "main")
    );
}

#[test]
fn a_branch_that_is_not_on_the_remote_still_has_a_repository() {
    let clone = Clone::new();
    let without_upstream = |state: &str| {
        let published = clone.published();
        assert!(published.repository.is_some(), "{state}");
        assert_eq!(published.upstream, None, "{state}");
    };
    clone
        .local
        .git(&["checkout", "-q", "-b", "local", "--no-track"]);
    without_upstream("never pushed");
    clone.local.git(&["branch", "-q", "--set-upstream-to=main"]);
    without_upstream("follows a local branch");
    clone.local.git(&["checkout", "-q", "--detach"]);
    without_upstream("a commit is checked out");
    clone.local.git(&["checkout", "-q", "--orphan", "new"]);
    without_upstream("no commit yet");
}

#[test]
fn a_branch_deleted_on_the_remote_has_nothing_pushed() {
    let clone = Clone::new();
    clone.server.git(&["branch", "gone"]);
    clone.fetch();
    clone
        .local
        .git(&["checkout", "-q", "-b", "gone", "--track", "origin/gone"]);
    assert!(clone.pushed().is_some());

    clone.server.git(&["branch", "-D", "gone"]);
    clone.fetch();

    assert_eq!(clone.pushed(), None);
}

#[test]
fn without_an_upstream_only_a_clear_remote_is_used() {
    let repository = Repository::with_a_commit();
    let address = || {
        let published = repository.published().expect("published");
        published.repository.map(|repository| repository.address())
    };
    assert_eq!(address(), None);
    repository.git(&["remote", "add", "work", "git@github.com:example/work.git"]);
    assert_eq!(
        address().as_deref(),
        Some("https://github.com/example/work")
    );
    repository.git(&["remote", "add", "fork", "git@github.com:example/fork.git"]);
    assert_eq!(address(), None);
    repository.git(&["remote", "add", "origin", "git@github.com:example/main.git"]);
    assert_eq!(
        address().as_deref(),
        Some("https://github.com/example/main")
    );
}

#[test]
fn a_token_in_the_settings_never_comes_out() {
    let clone = Clone::new();
    let shown = |state: &str| {
        let published = clone.published();
        let shown = format!("{published:?}");
        assert!(!shown.contains("SECRET"), "{state}: {shown}");
        published
    };
    assert!(shown("in the remote's address").repository.is_some());

    let secret_base = format!("url.https://{TOKEN}@github.com/.insteadOf");
    clone.local.git(&["config", &secret_base, "gh:"]);
    clone
        .local
        .git(&["config", "remote.origin.url", "gh:example/shop-api"]);
    assert!(shown("in a rewritten address").repository.is_some());

    let address = format!("https://{TOKEN}@github.com/example/shop-api");
    clone.local.git(&["config", "branch.main.remote", &address]);
    shown("as the branch's remote");
    clone
        .local
        .git(&["config", &format!("remote.{address}.url"), &address]);
    clone.local.git(&[
        "config",
        &format!("remote.{address}.fetch"),
        "+refs/heads/*:refs/remotes/origin/*",
    ]);
    shown("as a remote's name");
}

#[test]
fn branches_and_commits_of_the_remote_are_listed_newest_first() {
    let clone = Clone::new();
    let cancel = AtomicBool::new(false);
    clone.server.git(&["checkout", "-q", "-b", "feature/new"]);
    clone
        .server
        .commit_at("2100-01-01T00:00:00Z", "Second change");
    clone
        .server
        .commit_at("2100-01-02T00:00:00Z", &"x".repeat(5000));
    clone.fetch();
    clone.local.write("b.txt", "not pushed\n");
    clone.local.commit();

    let branches = |limit| remote_branches(&clone.local.top, "origin", limit, &cancel);
    assert_eq!(
        branches(10),
        Some(vec!["feature/new".to_owned(), "main".to_owned()])
    );
    assert_eq!(branches(1), Some(vec!["feature/new".to_owned()]));

    let commits = |branch, limit| {
        remote_commits(&clone.local.top, ("origin", branch), limit, &cancel).expect("commits")
    };
    let feature = commits("feature/new", 10);
    assert_eq!(feature.len(), 3);
    assert_eq!(feature[0].id, clone.server.head());
    assert_eq!(feature[0].subject.len(), 200);
    assert_eq!(feature[1].subject, "Second change");
    assert_eq!(feature[1].time, 4_102_444_800);
    assert_eq!(commits("feature/new", 1), feature[..1]);
    assert_eq!(commits("main", 10).len(), 1);
    assert_eq!(
        remote_commits(&clone.local.top, ("origin", "missing"), 10, &cancel),
        None
    );
}

#[test]
fn reading_what_is_published_runs_no_command_of_the_repository() {
    let clone = Clone::new();
    clone.server.write("b.txt", "signed\n");
    clone.server.commit();
    clone.server.sign_head();
    clone.fetch();
    let local = &clone.local;
    local.git(&["reset", "-q", "--hard", "origin/main"]);
    let trap = local.trap();
    for key in [
        "core.fsmonitor",
        "core.pager",
        "core.sshCommand",
        "core.alternateRefsCommand",
        "credential.helper",
        "gpg.program",
        "remote.origin.uploadpack",
        "remote.origin.vcs",
    ] {
        local.git(&["config", key, &trap]);
    }
    local.git(&["config", "log.showSignature", "true"]);
    let cancel = AtomicBool::new(false);

    assert!(clone.pushed().is_some());
    let listed = remote_commits(&local.top, ("origin", "main"), 5, &cancel);
    assert_eq!(listed.expect("commits").len(), 2);
    assert!(remote_branches(&local.top, "origin", 5, &cancel).is_some());

    assert!(!local.marker().exists());
    let _ = local.try_git(&["log", "-1"]);
    assert!(local.marker().exists(), "the trap must be able to run");
}

#[test]
fn a_repository_that_moves_its_work_tree_is_refused() {
    let clone = Clone::new();
    clone.local.git(&["config", "core.worktree", "/"]);
    let (top, cancel) = (&clone.local.top, AtomicBool::new(false));
    assert_eq!(published(top, &cancel), None);
    assert_eq!(remote_branches(top, "origin", 5, &cancel), None);
    assert_eq!(remote_commits(top, ("origin", "main"), 5, &cancel), None);
}
