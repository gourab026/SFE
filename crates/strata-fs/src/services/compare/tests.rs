// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use super::*;

fn compared(left: &[u8], right: &[u8]) -> Comparison {
    let directory = tempfile::tempdir().expect("files");
    let (old, new) = (
        directory.path().join("old.txt"),
        directory.path().join("new.txt"),
    );
    std::fs::write(&old, left).expect("old");
    std::fs::write(&new, right).expect("new");
    compare(
        (&old, "old.txt"),
        (&new, "new.txt"),
        &AtomicBool::new(false),
    )
    .expect("readable")
    .expect("not cancelled")
}

#[test]
fn text_gets_a_counted_unified_diff_and_other_files_say_why_not() {
    let Comparison::Text {
        patch,
        added,
        removed,
        truncated,
    } = compared(b"one\ntwo\nthree\n", b"one\n2\nthree\nfour\n")
    else {
        panic!("text files differ line by line");
    };
    assert_eq!((added, removed, truncated), (2, 1, false));
    assert!(patch.starts_with("--- old.txt\n+++ new.txt\n@@"), "{patch}");
    assert!(patch.contains("-two\n+2\n"), "{patch}");

    for (left, right, expected) in [
        (&b"same\n"[..], &b"same\n"[..], Comparison::Identical),
        (b"", b"", Comparison::Identical),
        (b"text\n", b"\x00\x01binary", Comparison::Binary),
        (b"caf\xe9\n", b"cafe\n", Comparison::Binary),
    ] {
        assert_eq!(compared(left, right), expected, "{left:?} vs {right:?}");
    }
}

#[test]
fn large_files_compare_by_bytes_and_cancel_stops_the_scan() {
    let directory = tempfile::tempdir().expect("files");
    let big: Vec<u8> = (0..TEXT_LIMIT + 10)
        .map(|index| b'a' + (index % 26) as u8)
        .collect();
    let mut edited = big.clone();
    *edited.last_mut().expect("byte") = b'!';
    let paths: Vec<PathBuf> = ["a", "b", "c"]
        .iter()
        .map(|name| directory.path().join(name))
        .collect();
    std::fs::write(&paths[0], &big).expect("a");
    std::fs::write(&paths[1], &big).expect("b");
    std::fs::write(&paths[2], &edited).expect("c");
    let run = |left: &Path, right: &Path, cancel: bool| {
        compare((left, "left"), (right, "right"), &AtomicBool::new(cancel)).expect("readable")
    };
    assert_eq!(
        run(&paths[0], &paths[1], false),
        Some(Comparison::Identical)
    );
    assert_eq!(run(&paths[0], &paths[2], false), Some(Comparison::TooLarge));
    assert_eq!(run(&paths[0], &paths[1], true), None);
    assert!(
        compare(
            (directory.path(), "folder"),
            (&paths[0], "a"),
            &AtomicBool::new(false)
        )
        .is_err()
    );
}
