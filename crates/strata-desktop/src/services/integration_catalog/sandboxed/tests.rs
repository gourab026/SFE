// SPDX-License-Identifier: MIT

use std::fs;

use super::*;

const ID: &str = "org.example.app_one";

fn requirement(command: Option<&str>, flatpak: Option<&str>, snap: Option<&str>) -> Requirement {
    Requirement {
        command: command.map(Into::into),
        flatpak: flatpak.map(Into::into),
        snap: snap.map(Into::into),
        ..Requirement::default()
    }
}

#[test]
fn manifests_name_valid_flatpaks_and_snaps_beside_a_command() {
    let command = Some("example");
    for (flatpak, snap) in [
        (Some(ID), Some("example-2")),
        (Some(ID), None),
        (None, None),
    ] {
        assert_eq!(validate(&requirement(command, flatpak, snap)), Ok(()));
    }
    for (command, flatpak, snap, expected) in [
        (None, Some(ID), None, "belong to a command"),
        (None, None, Some("example"), "belong to a command"),
        (command, Some("example"), None, "application id"),
        (
            command,
            Some("org.example/../x.app"),
            None,
            "application id",
        ),
        (command, Some("org..app"), None, "application id"),
        (command, None, Some("../example"), "snap name"),
        (command, None, Some("--help"), "snap name"),
        (command, None, Some(""), "snap name"),
    ] {
        let error = validate(&requirement(command, flatpak, snap)).expect_err(expected);
        assert!(error.contains(expected), "{expected:?} in {error:?}");
    }
}

#[test]
fn copies_are_recognized_only_while_they_can_run() {
    let system = tempfile::tempdir().expect("system");
    let user = tempfile::tempdir().expect("user");
    let roots = [user.path(), system.path()];
    let app = system.path().join("app").join(ID);
    fs::create_dir_all(app.join("x86_64/stable")).expect("deployment");
    assert!(
        !flatpak_installed(ID, &roots),
        "no deployment is active after an uninstall"
    );
    fs::create_dir_all(app.join("current/active")).expect("active deployment");
    assert!(flatpak_installed(ID, &roots));
    assert!(!flatpak_installed("org.example.other", &roots));

    let meta = system.path().join("example/current/meta");
    fs::create_dir_all(&meta).expect("mount point");
    assert!(!snap_installed("example", &roots), "the snap is unmounted");
    fs::write(meta.join("snap.yaml"), "name: example").expect("metadata");
    assert!(snap_installed("example", &roots));
}
