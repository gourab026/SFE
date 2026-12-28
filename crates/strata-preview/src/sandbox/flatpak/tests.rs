// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use super::*;

const RUNTIME: &str = "/var/lib/flatpak/runtime/org.gnome.Platform/x86_64/51/2b/files";
const APP: &str = "/var/lib/flatpak/app/app.sfe.Sfe/x86_64/stable/1a/files";

fn moved(arguments: &[&str]) -> Vec<String> {
    let flatpak = Flatpak::for_test(Path::new(APP), Path::new(RUNTIME));
    let mut command = Command::new("/usr/bin/bwrap");
    command.args(arguments);
    let libraries = vec![(PathBuf::from("/codecs"), PathBuf::from("/usr/lib/codecs"))];
    on_computer(&command, &flatpak, libraries)
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_box_never_holds_the_computers_own_system_folder() {
    let arguments = moved(&[
        "--unshare-all",
        "--ro-bind",
        "/usr",
        "/usr",
        "--ro-bind",
        "/app/bin/sfe",
        "/app/strata",
        "--ro-bind",
        "/home/me/photo.jpg",
        "/input.jpg",
        "--",
        "/app/strata",
        "--ro-bind",
        "/usr",
    ]);
    let runtime_program = format!("{APP}/bin/sfe");
    assert_eq!(
        arguments,
        [
            "--unshare-all",
            "--ro-bind",
            RUNTIME,
            "/usr",
            "--ro-bind",
            &runtime_program,
            "/app/strata",
            "--ro-bind",
            "/home/me/photo.jpg",
            "/input.jpg",
            "--ro-bind-try",
            "/codecs",
            "/usr/lib/codecs",
            "--setenv",
            "LD_LIBRARY_PATH",
            "/usr/lib/codecs:/usr/lib/codecs/lib",
            "--ro-bind-try",
            "/usr/share/fonts",
            "/run/host/fonts",
            "--",
            "/app/strata",
            "--ro-bind",
            "/usr",
        ]
    );
}
