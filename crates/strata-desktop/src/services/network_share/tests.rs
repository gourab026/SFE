// SPDX-License-Identifier: MIT

use super::*;

fn share(name: &str) -> Share {
    Share {
        name: name.to_owned(),
        folder: "/srv/a".into(),
        access: Access::Password,
        can_change: false,
        ours: true,
    }
}

#[test]
fn names_samba_would_misread_are_refused() {
    let longest = "a".repeat(80);
    for name in ["Photos", "Fotos de años", "2026 trip (1)", "写真", &longest] {
        assert!(is_valid_name(name), "{name:?}");
    }
    let too_long = "a".repeat(81);
    for name in [
        "", " ", " Photos", "Photos ", "a/b", "a\\b", "a:b", "a\nb", "[a]", "--help", "homes",
        "GLOBAL", "IPC$", "root", "ROOT", &too_long,
    ] {
        assert!(!is_valid_name(name), "{name:?}");
    }
}

#[test]
fn a_free_name_is_suggested_after_the_folder() {
    let taken = [share("photos"), share("Photos 2")];
    for (folder, taken, expected) in [
        ("/home/ann/Photos", &[][..], "Photos"),
        ("/home/ann/Photos", &taken[..], "Photos 3"),
        ("/home/ann/a: b?", &[], "a b"),
        ("/home/ann/???", &[], "Shared"),
        ("/home/root", &[], "Shared"),
        ("/", &[], "Shared"),
    ] {
        assert_eq!(suggested_name(Path::new(folder), taken), expected);
    }
}

#[test]
fn a_password_is_one_line() {
    assert!(is_usable_password("pä ss\"$word'"));
    for password in ["", "a\nb", "a\rb", "a\0b"] {
        assert!(!is_usable_password(password));
    }
}

#[test]
fn a_dismissed_prompt_is_not_reported_as_samba_failing() {
    for (code, expected) in [
        (Some(126), SetUpError::Dismissed),
        (Some(127), SetUpError::Dismissed),
        (Some(10), SetUpError::NoSamba),
        (Some(13), SetUpError::Password),
        (Some(14), SetUpError::Service),
        (Some(12), SetUpError::Settings),
        (Some(1), SetUpError::Settings),
        (None, SetUpError::Settings),
    ] {
        assert_eq!(SetUpError::from_exit(code), expected);
    }
}
