// SPDX-License-Identifier: MIT

use std::os::unix::fs::symlink;

use super::*;

const COMMIT: &str = "489bb3dc0967e14c";

fn sample() -> Flatpak {
    Flatpak::parse(&format!(
        "[Application]\nname=app.sfe.Sfe\nruntime=runtime/org.gnome.Platform/x86_64/51\n\n\
         [Instance]\napp-path=/var/lib/flatpak/app/app.sfe.Sfe/x86_64/stable/1a/files\n\
         runtime-path=/var/lib/flatpak/runtime/org.gnome.Platform/x86_64/51/2b/files\n\
         runtime-extensions=org.gnome.Platform.Locale=49aa;{CODECS}={COMMIT}\n"
    ))
    .expect("a readable description")
}

fn words(command: &Command) -> Vec<String> {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|word| word.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_description_without_an_app_is_not_a_flatpak() {
    assert_eq!(Flatpak::parse("[Instance]\nruntime-path=/x\n"), None);
    assert_eq!(sample().codecs_commit.as_deref(), Some(COMMIT));
}

#[test]
fn an_extension_version_that_is_no_version_is_ignored() {
    let info = format!("name=a\napp-path=/a\nruntime-path=/r\nruntime-extensions={CODECS}=../x\n");
    let parsed = Flatpak::parse(&info).expect("a readable description");
    assert_eq!(parsed.codecs_commit, None);
}

#[test]
fn paths_name_the_same_file_on_the_computer() {
    let runtime = "/var/lib/flatpak/runtime/org.gnome.Platform/x86_64/51/2b/files";
    let app = "/var/lib/flatpak/app/app.sfe.Sfe/x86_64/stable/1a/files";
    for (inside, outside) in [
        ("/usr/bin/ffmpeg", format!("{runtime}/bin/ffmpeg")),
        ("/lib64", format!("{runtime}/lib64")),
        ("/etc/fonts", format!("{runtime}/etc/fonts")),
        ("/app/bin/sfe", format!("{app}/bin/sfe")),
        ("/run/host/usr/bin/git", "/usr/bin/git".to_owned()),
        ("/home/me/a photo.jpg", "/home/me/a photo.jpg".to_owned()),
        ("/usrlocal", "/usrlocal".to_owned()),
    ] {
        assert_eq!(
            sample().on_host(Path::new(inside)),
            PathBuf::from(outside),
            "{inside}"
        );
    }
}

#[test]
fn a_command_keeps_its_folder_settings_and_arguments() {
    let mut command = Command::new("/usr/bin/git");
    command
        .args(["-C", "/home/me/my repo", "status"])
        .env("GIT_CONFIG_VALUE_0", "two\nlines = 1")
        .env_remove("GIT_DIR")
        .current_dir("/");
    assert_eq!(
        words(&sample().spawned(&command, Ends::WithSfe)),
        [
            SPAWN,
            "--host",
            "--watch-bus",
            "--directory=/",
            "--env=GIT_CONFIG_VALUE_0=two\nlines = 1",
            "--unset-env=GIT_DIR",
            "/usr/bin/git",
            "-C",
            "/home/me/my repo",
            "status",
        ]
    );
}

#[test]
fn a_program_the_user_opens_outlives_sfe() {
    let started = sample().spawned(&Command::new("/usr/bin/kitty"), Ends::ByItself);
    assert!(!words(&started).contains(&"--watch-bus".to_owned()));
}

#[test]
fn a_folder_of_the_runtime_is_translated_for_the_command() {
    let mut command = Command::new("ls");
    command.current_dir("/run/host/usr/share");
    let started = words(&sample().spawned(&command, Ends::WithSfe));
    assert!(started.contains(&"--directory=/usr/share".to_owned()));
}

#[test]
fn absolute_links_are_followed_on_the_computer() {
    let host = tempfile::tempdir().expect("a folder");
    let at = |path: &str| host.path().join(path);
    fs::create_dir_all(at("usr/bin")).expect("programs");
    fs::create_dir_all(at("etc/alternatives")).expect("links");
    fs::write(at("usr/bin/kitty"), "").expect("a program");
    symlink("/etc/alternatives/terminal", at("usr/bin/terminal")).expect("a link");
    symlink("/usr/bin/kitty", at("etc/alternatives/terminal")).expect("a link");
    symlink("../bin/kitty", at("usr/bin/near")).expect("a link");
    symlink("loop", at("usr/bin/loop")).expect("a link");

    let found =
        |name: &str| follow(host.path(), &Path::new("/usr/bin").join(name)).map(|file| file.path);
    assert_eq!(found("terminal"), Some(PathBuf::from("/usr/bin/kitty")));
    assert_eq!(found("near"), Some(PathBuf::from("/usr/bin/kitty")));
    assert_eq!(found("loop"), None);
    assert_eq!(found("missing"), None);
    assert!(follow(host.path(), Path::new("/usr/bin")).is_none());
}

#[test]
fn the_environment_is_read_with_line_breaks_and_equal_signs() {
    let listed = parse_variables(b"PATH=/usr/bin:/bin\0ODD=a=b\nc\0broken\0");
    assert_eq!(
        listed,
        [("PATH", "/usr/bin:/bin"), ("ODD", "a=b\nc")]
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
    );
}

#[test]
fn nothing_changes_outside_a_flatpak() {
    if is_flatpak() {
        return;
    }
    let mut command = Command::new("git");
    command.arg("status");
    assert_eq!(words(&attached(command)), ["git", "status"]);
    assert_eq!(variable("PATH"), std::env::var_os("PATH"));
}
