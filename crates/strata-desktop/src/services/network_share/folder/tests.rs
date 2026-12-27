// SPDX-License-Identifier: MIT

use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

fn allow(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set permissions");
}

#[test]
fn only_own_folders_inside_the_home_folder_or_beside_it_are_shared() {
    let place = tempfile::tempdir().expect("place");
    let home = place.path().join("ann");
    let photos = home.join("Photos");
    let elsewhere = place.path().join("data");
    let odd = home.join("two\nlines");
    for folder in [&photos, &elsewhere, &odd] {
        fs::create_dir_all(folder).expect("folder");
    }
    fs::write(home.join("file"), "").expect("file");
    symlink(&home, elsewhere.join("way-back")).expect("link");
    let user = rustix::process::getuid().as_raw();

    for (folder, user, expected) in [
        (photos.clone(), user, Ok(())),
        (elsewhere.clone(), user, Ok(())),
        (home.clone(), user, Err(Refusal::TooMuch)),
        (place.path().to_owned(), user, Err(Refusal::TooMuch)),
        ("/".into(), user, Err(Refusal::TooMuch)),
        (photos.join("../"), user, Err(Refusal::TooMuch)),
        (elsewhere.join("way-back"), user, Err(Refusal::TooMuch)),
        (photos, user + 1, Err(Refusal::NotYours)),
        (odd, user, Err(Refusal::Name)),
        (home.join("file"), user, Err(Refusal::Gone)),
        (home.join("missing"), user, Err(Refusal::Gone)),
    ] {
        assert_eq!(
            check_for(&folder, &home, user).map(|_| ()),
            expected,
            "{folder:?}"
        );
    }
}

#[test]
fn visitors_get_only_what_every_account_has() {
    let home = tempfile::tempdir().expect("home");
    let home = home.path().canonicalize().expect("home");
    let photos = home.join("Photos");
    fs::create_dir(&photos).expect("folder");
    for (above, folder, expected) in [
        (0o711, 0o755, Reach::Read),
        (0o755, 0o777, Reach::Change),
        (0o700, 0o777, Reach::Nothing),
        (0o755, 0o750, Reach::Nothing),
        (0o755, 0o773, Reach::Nothing),
    ] {
        allow(&home, above);
        allow(&photos, folder);
        assert_eq!(
            reach_below(&photos, &home),
            expected,
            "{above:o} {folder:o}"
        );
    }
    allow(&home, 0o700);
}

#[test]
fn the_folder_behind_a_link_is_what_is_shared() {
    let place = tempfile::tempdir().expect("place");
    let place = place.path().canonicalize().expect("place");
    let photos = place.join("Photos");
    fs::create_dir(&photos).expect("folder");
    symlink(&photos, place.join("link")).expect("link");
    let user = rustix::process::getuid().as_raw();
    assert_eq!(
        check_for(&place.join("link"), &place.join("home"), user),
        Ok(photos)
    );
}
