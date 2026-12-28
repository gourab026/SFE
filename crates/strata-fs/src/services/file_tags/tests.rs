// SPDX-License-Identifier: MIT

use std::path::Path;

use super::*;

#[test]
fn parses_kde_style_values_and_drops_blanks_and_repeats() {
    assert_eq!(
        parse(b"work, urgent,,work,  ,\xffx"),
        ["work", "urgent", "\u{fffd}x"]
    );
    assert!(parse(b"").is_empty());
    assert_eq!(join(&["a b".into(), "c".into()]), "a b,c");
}

#[test]
fn typed_text_becomes_a_tag_only_without_separators_or_excess_length() {
    for (typed, expected) in [
        ("  music ", Ok("music".to_owned())),
        ("   ", Err(TagInput::Empty)),
        ("a,b", Err(TagInput::HasSeparator)),
        ("line\nbreak", Err(TagInput::HasSeparator)),
        (&"x".repeat(MAX_TAG_CHARS), Ok("x".repeat(MAX_TAG_CHARS))),
        (&"é".repeat(MAX_TAG_CHARS + 1), Err(TagInput::TooLong)),
    ] {
        assert_eq!(clean(typed), expected, "{typed:?}");
    }
}

/// Some filesystems store no user attributes; then every call must say so.
fn round_trip_or_unsupported(path: &Path) -> bool {
    match write(path, &["one".into(), "two".into()]) {
        Ok(()) => true,
        Err(TagError::Unsupported) => {
            assert!(
                matches!(read(path), Ok(tags) if tags.is_empty())
                    || matches!(read(path), Err(TagError::Unsupported))
            );
            false
        }
        Err(error) => panic!("tags could not be written: {error:?}"),
    }
}

#[test]
fn tags_round_trip_on_files_and_folders_and_vanish_when_cleared() {
    let directory = tempfile::tempdir().expect("tag directory");
    let file = directory.path().join("notes.txt");
    std::fs::write(&file, "x").expect("file");
    let folder = directory.path().join("folder");
    std::fs::create_dir(&folder).expect("folder");

    for path in [&file, &folder] {
        if !round_trip_or_unsupported(path) {
            return;
        }
        assert_eq!(read(path).expect("read"), ["one", "two"]);
        write(path, &[]).expect("clear");
        assert!(read(path).expect("read cleared").is_empty());
        assert!(matches!(
            rustix::fs::getxattr(path.as_path(), ATTRIBUTE, &mut [0u8; 16][..]),
            Err(Errno::NODATA)
        ));
        write(path, &[]).expect("clearing twice is fine");
    }
}

#[test]
fn links_and_special_files_are_refused_and_limits_hold() {
    let directory = tempfile::tempdir().expect("tag directory");
    let file = directory.path().join("target.txt");
    std::fs::write(&file, "x").expect("file");
    let link = directory.path().join("link");
    std::os::unix::fs::symlink(&file, &link).expect("link");
    let fifo = directory.path().join("fifo");
    rustix::fs::mknodat(CWD, &fifo, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).expect("fifo");

    for path in [&link, &fifo] {
        assert!(
            matches!(read(path), Err(TagError::NotAFileOrFolder)),
            "{path:?}"
        );
        assert!(
            matches!(write(path, &["x".into()]), Err(TagError::NotAFileOrFolder)),
            "{path:?}"
        );
    }
    let too_many: Vec<String> = (0..=MAX_TAGS).map(|index| index.to_string()).collect();
    assert!(matches!(write(&file, &too_many), Err(TagError::TooMany)));
    assert!(matches!(
        read(&directory.path().join("missing")),
        Err(TagError::Io(_))
    ));
}

#[test]
fn a_note_is_kept_until_it_is_emptied() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("scan.pdf");
    std::fs::write(&path, "x").expect("file");
    if matches!(note::write(&path, "a"), Err(TagError::Unsupported)) {
        return;
    }
    let text = "Signed copy.\nThe original is with Ana, 2nd drawer.";
    note::write(&path, text).expect("note");
    assert_eq!(note::read(&path).expect("note"), text);
    let long = "x".repeat(note::MAX_NOTE_CHARS + 1);
    assert!(matches!(note::write(&path, &long), Err(TagError::TooMany)));
    assert_eq!(note::read(&path).expect("note"), text);
    note::write(&path, " \n").expect("note");
    assert_eq!(note::read(&path).expect("note"), "");
    let link = folder.path().join("link");
    std::os::unix::fs::symlink(&path, &link).expect("link");
    assert!(matches!(
        note::write(&link, "a"),
        Err(TagError::NotAFileOrFolder)
    ));
}
