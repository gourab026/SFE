// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::{Brought, Programs, brought_programs};

fn brought(repository: &Repository) -> Programs {
    brought_programs(&repository.top, &AtomicBool::new(false)).expect("readable")
}

fn script(path: &Path, text: &str, mode: u32) {
    fs::create_dir_all(path.parent().expect("folder")).expect("folder");
    fs::write(path, text).expect("script");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("mode");
}

#[test]
fn a_repository_without_commands_has_nothing_to_approve() {
    let repository = Repository::with_a_commit();
    script(
        &repository.top.join(".git/hooks/pre-commit.sample"),
        "",
        0o755,
    );
    script(&repository.top.join(".git/hooks/pre-push"), "", 0o644);
    repository.git(&["config", "submodule.x.update", "rebase"]);
    assert_eq!(brought(&repository).items, []);
}

#[test]
fn settings_that_name_a_program_are_found() {
    for key in [
        "core.sshCommand",
        "credential.https://example.invalid.helper",
        "diff.external",
        "diff.a.b.textconv",
        "filter.X.smudge",
        "gpg.ssh.program",
        "hook.x.command",
        "http.https://example.invalid.sslVerify",
        "http.proxy",
        "merge.x.driver",
        "remote.origin.proxy",
        "remote.origin.uploadpack",
    ] {
        let repository = Repository::with_a_commit();
        repository.git(&["config", key, "run me"]);
        let items = brought(&repository).items;
        let [Brought::Setting { key: found, value }] = &items[..] else {
            panic!("{key}: {items:?}");
        };
        assert!(found.eq_ignore_ascii_case(key), "{found}");
        assert_eq!(value, "run me");
    }
}

#[test]
fn an_included_file_belongs_to_the_repository() {
    let repository = Repository::with_a_commit();
    repository.write("extra", "[filter \"x\"]\n\tclean = run me\n");
    repository.git(&["config", "include.path", "../extra"]);
    assert_eq!(brought(&repository).items.len(), 1);
}

#[test]
fn hooks_are_found_where_the_repository_keeps_them() {
    for folder in [".git/hooks", ".husky"] {
        let repository = Repository::with_a_commit();
        let hook = repository.top.join(folder).join("pre-commit");
        script(&hook, "#!/bin/sh\n", 0o755);
        let mut expected = Vec::new();
        if folder == ".husky" {
            repository.git(&["config", "core.hooksPath", folder]);
            expected.push(Brought::Setting {
                key: "core.hookspath".into(),
                value: folder.into(),
            });
        }
        expected.push(Brought::Hook(hook.canonicalize().expect("hook")));
        assert_eq!(brought(&repository).items, expected);
    }
}

#[test]
fn a_changed_script_changes_the_fingerprint() {
    let repository = Repository::with_a_commit();
    let hook = repository.top.join(".git/hooks/pre-commit");
    let filter = repository.top.join("tools/clean.sh");
    script(&hook, "one", 0o755);
    script(&filter, "one", 0o755);
    repository.git(&["config", "filter.x.clean", "sh ./tools/clean.sh %f"]);
    let before = brought(&repository).fingerprint;
    assert_eq!(brought(&repository).fingerprint, before);
    for path in [hook, filter] {
        script(&path, "two", 0o755);
        assert_ne!(brought(&repository).fingerprint, before, "{path:?}");
        script(&path, "one", 0o755);
    }
}

#[test]
fn a_moved_work_tree_is_refused() {
    let repository = Repository::with_a_commit();
    repository.git(&["config", "core.worktree", "/"]);
    assert_eq!(
        brought_programs(&repository.top, &AtomicBool::new(false)),
        None
    );
}

#[test]
fn hooks_behind_a_link_out_of_the_repository_are_found() {
    let repository = Repository::with_a_commit();
    let outside = repository.directory.path().join("outside");
    script(&outside.join("pre-commit"), "#!/bin/sh\n", 0o755);
    let hooks = repository.top.join(".git/hooks");
    fs::remove_dir_all(&hooks).expect("samples");
    std::os::unix::fs::symlink(&outside, &hooks).expect("link");
    let hook = outside.join("pre-commit").canonicalize().expect("hook");
    assert_eq!(brought(&repository).items, [Brought::Hook(hook)]);
}

#[test]
fn a_checked_out_submodule_is_looked_through_too() {
    let repository = Repository::with_a_commit();
    repository.git(&["init", "-q", "sub"]);
    repository.git(&["-C", "sub", "commit", "-q", "--allow-empty", "-m", "x"]);
    repository.git(&["add", "sub"]);
    assert_eq!(brought(&repository).items, []);
    for key in ["core.fsmonitor", "filter.x.clean"] {
        repository.git(&["-C", "sub", "config", key, "run me"]);
        let expected = Brought::Setting {
            key: format!("{key} (sub)"),
            value: "run me".into(),
        };
        assert_eq!(brought(&repository).items, [expected]);
        repository.git(&["-C", "sub", "config", "--unset", key]);
    }
}
