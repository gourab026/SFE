// SPDX-License-Identifier: MIT

use std::{fs, path::PathBuf};

use super::*;

fn sample_font() -> Vec<u8> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/fonts/RedHatText[wght].ttf");
    fs::read(path).expect("bundled sample font")
}

#[test]
fn imported_fonts_are_named_by_family_and_never_replace_a_file() {
    let source = tempfile::tempdir().expect("source");
    let root = tempfile::tempdir().expect("fonts");
    let chosen = source.path().join("My Font!.ttf");
    fs::write(&chosen, sample_font()).expect("write font");
    let taken = root.path().join("My-Font.ttf");
    fs::write(&taken, b"someone else's file").expect("write existing");

    let font = import(root.path(), &chosen).expect("import");
    assert_eq!(font.families, ["Red Hat Text"]);
    assert_eq!(font.path, root.path().join("My-Font-2.ttf"));
    assert_eq!(fs::read(&taken).expect("existing"), b"someone else's file");

    let again = import(root.path(), &chosen).expect("import again");
    assert_eq!(
        again.path, font.path,
        "an identical font is not copied twice"
    );
    assert_eq!(installed(root.path()), [font.path.clone(), taken]);
    assert_eq!(list(root.path()).len(), 1, "only real fonts are listed");
}

#[test]
fn import_refuses_files_that_are_not_fonts() {
    let source = tempfile::tempdir().expect("source");
    let root = tempfile::tempdir().expect("fonts");
    let text = source.path().join("notes.ttf");
    fs::write(&text, b"plain text that only claims to be a font").expect("write");
    let mut truncated = sample_font();
    truncated.truncate(200);
    let cut = source.path().join("cut.ttf");
    fs::write(&cut, truncated).expect("write");

    for (path, kind) in [
        (text, io::ErrorKind::InvalidData),
        (cut, io::ErrorKind::InvalidData),
        (source.path().to_path_buf(), io::ErrorKind::InvalidInput),
        (PathBuf::from("/dev/null"), io::ErrorKind::InvalidInput),
    ] {
        let error = import(root.path(), &path).expect_err("not a font");
        assert_eq!(error.kind(), kind, "{}", path.display());
    }
    assert!(installed(root.path()).is_empty());
}

#[test]
fn remove_only_deletes_fonts_inside_the_folder() {
    let root = tempfile::tempdir().expect("fonts");
    let elsewhere = tempfile::tempdir().expect("elsewhere");
    let outside = elsewhere.path().join("keep.ttf");
    fs::write(&outside, sample_font()).expect("write");
    let inside = root.path().join("font.ttf");
    fs::write(&inside, sample_font()).expect("write");
    let note = root.path().join("notes.txt");
    fs::write(&note, b"keep").expect("write");

    for path in [&outside, &note] {
        assert_eq!(
            remove(root.path(), path).expect_err("refused").kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(path.exists());
    }
    remove(root.path(), &inside).expect("remove");
    assert!(!inside.exists());
}
