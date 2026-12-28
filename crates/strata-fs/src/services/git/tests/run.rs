// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::run::{Failure, Reach, Run};

fn run(
    repository: &Repository,
    reach: Reach,
    cancel: &AtomicBool,
    arguments: &[&str],
    input: &str,
) -> Result<Vec<u8>, Failure> {
    let settings = [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
    ]
    .map(|(key, value)| (OsString::from(key), OsString::from(value)));
    Run {
        program: program().expect("git"),
        top: &repository.top,
        settings: &settings,
        reach,
        protocols: "",
        cancel,
        progress: &|_| {},
    }
    .run(arguments, input.as_bytes().to_vec())
}

fn locally(repository: &Repository, arguments: &[&str], input: &str) -> Result<Vec<u8>, Failure> {
    run(
        repository,
        Reach::Local,
        &AtomicBool::new(false),
        arguments,
        input,
    )
}

fn hook(repository: &Repository, name: &str, script: &str) {
    let path = repository.top.join(".git/hooks").join(name);
    fs::create_dir_all(path.parent().expect("folder")).expect("hooks");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).expect("hook");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
}

#[test]
fn a_change_reads_its_message_from_the_caller() {
    let repository = Repository::with_a_commit();
    repository.write("a.txt", "two\n");
    let message = "Größe: ändern\n\nMit \"Text\" und $HOME";
    locally(&repository, &["commit", "-q", "-a", "-F", "-"], message).expect("commit");
    assert_eq!(repository.git(&["log", "-1", "--format=%B"]), message);
}

#[test]
fn a_refusal_carries_what_git_said() {
    let repository = Repository::with_a_commit();
    let refused = locally(&repository, &["switch", "missing"], "");
    let Err(Failure::Refused(refusal)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(refusal.code, Some(128));
    assert!(refusal.message.contains("missing"), "{}", refusal.message);
}

#[test]
fn a_lock_of_another_program_is_reported_and_left_alone() {
    let repository = Repository::with_a_commit();
    let lock = repository.top.join(".git/index.lock");
    fs::write(&lock, "").expect("lock");
    repository.write("a.txt", "two\n");
    assert_eq!(
        locally(&repository, &["add", "a.txt"], ""),
        Err(Failure::Locked)
    );
    assert!(lock.exists());
}

#[test]
fn a_program_a_hook_leaves_behind_does_not_hold_up_the_answer() {
    let repository = Repository::with_a_commit();
    hook(&repository, "post-commit", "sleep 20 &");
    repository.write("a.txt", "two\n");
    let started = Instant::now();
    locally(&repository, &["commit", "-q", "-a", "-m", "two"], "").expect("commit");
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn only_a_run_that_contacts_a_server_can_be_cancelled() {
    for (reach, finished) in [(Reach::Local, true), (Reach::Server, false)] {
        let repository = Repository::with_a_commit();
        hook(&repository, "pre-commit", "sleep 1");
        repository.write("a.txt", "two\n");
        let cancelled = AtomicBool::new(true);
        let arguments = ["commit", "-q", "-a", "-m", "two"];
        let result = run(&repository, reach, &cancelled, &arguments, "");
        assert_eq!(result.is_ok(), finished, "{reach:?}: {result:?}");
        assert_eq!(
            repository.git(&["log", "-1", "--format=%s"]) == "two",
            finished
        );
        assert!(!repository.top.join(".git/index.lock").exists());
    }
}

#[test]
fn file_names_are_never_patterns() {
    let repository = Repository::with_a_commit();
    repository.write("*.txt", "star\n");
    repository.write("a.txt", "two\n");
    locally(&repository, &["add", "--", "*.txt"], "").expect("add");
    assert_eq!(
        repository.git(&["diff", "--cached", "--name-only"]),
        "*.txt"
    );
}
