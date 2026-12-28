// SPDX-License-Identifier: MIT

use std::{fs, io::Write, os::unix::fs::PermissionsExt};

use super::*;

mod action;
mod approvals;
mod branches;
mod change;
mod changes;
mod commits;
mod conflicts;
mod details;
mod discard;
mod graph;
mod history;
mod ignore;
mod look;
mod picks;
mod published;
mod risks;
mod run;
mod sync;
mod trust;

struct Repository {
    directory: tempfile::TempDir,
    top: PathBuf,
}

impl Repository {
    fn empty() -> Self {
        let directory = tempfile::tempdir().expect("directory");
        let top = directory.path().join("site");
        fs::create_dir(&top).expect("folder");
        let repository = Self { directory, top };
        repository.git(&["init", "-q", "-b", "main"]);
        repository
    }

    fn with_a_commit() -> Self {
        let repository = Self::empty();
        repository.write("a.txt", "one\n");
        repository.write("b.txt", "one\n");
        repository.commit();
        repository
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.top.join(name), text).expect("file");
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "change"]);
    }

    fn try_git(&self, arguments: &[&str]) -> std::process::Output {
        Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(["-c", "commit.gpgsign=false", "-C"])
            .arg(&self.top)
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git")
    }

    fn git(&self, arguments: &[&str]) -> String {
        let output = self.try_git(arguments);
        assert!(output.status.success(), "git {arguments:?}: {output:?}");
        String::from_utf8(output.stdout)
            .expect("text")
            .trim()
            .to_owned()
    }

    /// A command that leaves a trace when it runs.
    fn trap(&self) -> String {
        let trap = self.directory.path().join("trap.sh");
        let marker = self.marker();
        fs::write(
            &trap,
            format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
        )
        .expect("trap");
        fs::set_permissions(&trap, fs::Permissions::from_mode(0o755)).expect("executable");
        trap.display().to_string()
    }

    fn marker(&self) -> PathBuf {
        self.directory.path().join("ran")
    }

    fn status(&self) -> Option<Status> {
        status(&self.top, &AtomicBool::new(false))
    }

    fn run_with(&self, program: &Path, deadline: Duration, max_output: u64) -> Option<Status> {
        Git {
            program,
            top: &self.top,
            settings: Settings::base(),
            deadline: Instant::now() + deadline,
            max_output,
            cancel: &AtomicBool::new(false),
        }
        .status()
    }
}

fn on(branch: &str) -> Status {
    Status {
        branch: Some(branch.to_owned()),
        ..Status::default()
    }
}

#[test]
fn changes_and_conflicts_are_counted_on_the_branch() {
    let repository = Repository::with_a_commit();
    assert_eq!(repository.status(), Some(on("main")));

    repository.git(&["mv", "a.txt", "moved.txt"]);
    repository.write("b.txt", "two\n");
    repository.write("new.txt", "new\n");
    let changed = repository.status().expect("status");
    assert_eq!((changed.changes, changed.conflicts), (4, 0));

    repository.commit();
    repository.git(&["checkout", "-q", "-b", "other", "HEAD~1"]);
    repository.write("b.txt", "three\n");
    repository.commit();
    assert!(!repository.try_git(&["merge", "main"]).status.success());
    let merging = repository.status().expect("status");
    assert_eq!(merging.branch.as_deref(), Some("other"));
    assert_eq!(merging.conflicts, 1);
}

#[test]
fn commits_are_compared_with_the_followed_branch_only() {
    let repository = Repository::with_a_commit();
    let clone = repository.directory.path().join("clone");
    repository.git(&["clone", "-q", ".", clone.to_str().expect("path")]);
    let clone = Repository {
        directory: tempfile::tempdir().expect("directory"),
        top: clone,
    };
    clone.write("a.txt", "mine\n");
    clone.commit();
    repository.write("b.txt", "theirs\n");
    repository.commit();
    clone.git(&["fetch", "-q"]);

    let tracking = clone.status().expect("status").tracking;

    assert_eq!(
        tracking,
        Some(Tracking {
            ahead: 1,
            behind: 1
        })
    );
    assert_eq!(repository.status().expect("status").tracking, None);
}

#[test]
fn a_new_repository_and_a_checked_out_commit_have_a_status() {
    assert_eq!(Repository::empty().status(), Some(on("main")));
    let repository = Repository::with_a_commit();
    repository.git(&["checkout", "-q", "--detach"]);
    assert_eq!(repository.status(), Some(Status::default()));
}

#[test]
fn commits_are_listed_newest_first() {
    let repository = Repository::empty();
    let commits = |limit| -> Option<Vec<_>> {
        let found = latest_commits(&repository.top, limit, &AtomicBool::new(false))?;
        let named = found
            .into_iter()
            .map(|commit| (commit.time, commit.subject));
        Some(named.collect())
    };
    assert_eq!(commits(5), Some(Vec::new()), "nothing is committed yet");
    for (text, date) in [("one", "1700000000 +0100"), ("two", "1700086400 +0100")] {
        repository.write("a.txt", text);
        repository.git(&["add", "-A"]);
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(["-c", "commit.gpgsign=false", "-C"])
            .arg(&repository.top)
            .args(["commit", "-q", "-m", text])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .expect("git");
        assert!(output.status.success(), "{output:?}");
    }
    let two = (1_700_086_400, "two".to_owned());
    assert_eq!(commits(1), Some(vec![two.clone()]));
    assert_eq!(
        commits(5),
        Some(vec![two, (1_700_000_000, "one".to_owned())])
    );
}

#[test]
fn the_nearest_repository_above_a_folder_is_found() {
    let repository = Repository::empty();
    let inside = repository.top.join("src/deep");
    fs::create_dir_all(&inside).expect("folder");
    assert_eq!(repository_of(&inside), Some(repository.top.clone()));
    assert_eq!(repository_of(repository.directory.path()), None);
}

#[test]
fn git_s_own_folder_is_found_in_a_linked_checkout_too() {
    let repository = Repository::with_a_commit();
    let own = repository.top.join(".git");
    assert_eq!(git_folder(&repository.top), Some(own.clone()));
    let linked = repository.directory.path().join("linked");
    let place = linked.to_str().expect("text");
    repository.git(&["worktree", "add", "-q", "-b", "side", place]);
    let folder = git_folder(&linked).expect("folder");
    assert_eq!(
        fs::canonicalize(folder).expect("folder"),
        fs::canonicalize(own.join("worktrees/linked")).expect("folder")
    );
    assert_eq!(git_folder(repository.directory.path()), None);
}

#[test]
fn commands_a_repository_configures_never_run() {
    let repository = Repository::with_a_commit();
    let trap = repository.trap();
    let included = repository.directory.path().join("included");
    fs::write(
        &included,
        format!("[filter \"sneaky\"]\n\tclean = {trap}\n"),
    )
    .expect("config");
    for (key, value) in [
        ("core.fsmonitor", trap.as_str()),
        ("filter.evil.clean", &trap),
        ("filter.evil.process", &trap),
        ("filter.evil.required", "true"),
        ("filter.a=b.c.clean", &trap),
        ("include.path", included.to_str().expect("path")),
    ] {
        repository.git(&["config", key, value]);
    }
    repository.write(
        ".gitattributes",
        "a.txt filter=evil\nb.txt filter=a=b.c\n*.md filter=sneaky\n",
    );
    repository.write("a.txt", "two\n");
    repository.write("b.txt", "two\n");

    let found = repository.status().expect("status");

    assert_eq!(found.changes, 3);
    assert!(!repository.marker().exists());
}

#[test]
fn a_partial_clone_cannot_fetch_through_its_own_commands() {
    for (command, url) in [
        ("core.sshCommand", "ssh://host.invalid/site"),
        ("remote.origin.uploadpack", "."),
    ] {
        let repository = Repository::with_a_commit();
        let tree = repository.git(&["rev-parse", "HEAD^{tree}"]);
        let objects = repository.top.join(".git/objects");
        fs::remove_file(objects.join(&tree[..2]).join(&tree[2..])).expect("missing object");
        let trap = repository.trap();
        for (key, value) in [
            ("core.repositoryformatversion", "1"),
            ("extensions.partialClone", "origin"),
            ("remote.origin.promisor", "true"),
            ("remote.origin.url", url),
            (command, trap.as_str()),
        ] {
            repository.git(&["config", key, value]);
        }
        let _ = repository.status();
        assert!(!repository.marker().exists(), "{command}");
        let _ = repository.try_git(&["status"]);
        assert!(
            repository.marker().exists(),
            "{command}: the trap must be able to run"
        );
    }
}

#[test]
fn a_repository_whose_settings_cannot_be_checked_has_no_status() {
    let moved = Repository::with_a_commit();
    moved.git(&["config", "core.worktree", "/"]);
    assert_eq!(moved.status(), None);

    let crowded = Repository::with_a_commit();
    let mut config = fs::File::options()
        .append(true)
        .open(crowded.top.join(".git/config"))
        .expect("config");
    for index in 0..50 {
        writeln!(
            config,
            "[filter \"{}{index}\"]\n\tclean = cat",
            "x".repeat(200)
        )
        .expect("filter");
    }
    let program = program().expect("git");
    assert_eq!(crowded.run_with(program, TIME_LIMIT, 4096), None);
    assert!(crowded.run_with(program, TIME_LIMIT, MAX_OUTPUT).is_some());
}

#[test]
fn a_run_that_takes_too_long_is_ended_with_what_it_started() {
    let repository = Repository::empty();
    let slow = repository.directory.path().join("slow.sh");
    let child = repository.directory.path().join("child");
    fs::write(
        &slow,
        format!(
            "#!/bin/sh\nsleep 60 &\necho $! > '{}'\nwait\n",
            child.display()
        ),
    )
    .expect("script");
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).expect("executable");

    let started = Instant::now();
    let limit = Duration::from_secs(1);
    assert_eq!(repository.run_with(&slow, limit, MAX_OUTPUT), None);

    assert!(started.elapsed() < Duration::from_secs(20));
    let child: i32 = fs::read_to_string(child)
        .expect("child")
        .trim()
        .parse()
        .expect("id");
    let gone = || {
        fs::read_to_string(format!("/proc/{child}/stat")).map_or(true, |stat| stat.contains(") Z "))
    };
    while !gone() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the child still runs"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn a_folder_knows_whether_git_tracks_or_ignores_it() {
    let repository = Repository::with_a_commit();
    fs::write(repository.top.join(".gitignore"), "made/\n").expect("ignore");
    for name in ["made", "src", ":(top)odd [x]/made", "fresh"] {
        fs::create_dir_all(repository.top.join(name)).expect("folder");
        fs::write(repository.top.join(name).join("file"), "x").expect("file");
    }
    repository.git(&["add", "src"]);
    let state = |name: &str| {
        folder_state(
            &repository.top,
            &repository.top.join(name),
            &AtomicBool::new(false),
        )
    };
    let expected = |tracked, ignored| Some(FolderState { tracked, ignored });
    assert_eq!(state("src"), expected(true, false));
    assert_eq!(state("made"), expected(false, true));
    assert_eq!(state(":(top)odd [x]/made"), expected(false, true));
    assert_eq!(state("fresh"), expected(false, false));
    repository.git(&["add", "-f", "made"]);
    assert_eq!(state("made"), expected(true, false));
    assert_eq!(state("../elsewhere"), None);
}
