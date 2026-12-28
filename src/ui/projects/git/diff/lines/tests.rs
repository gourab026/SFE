// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::DiffLine;

fn hunk(before: usize, section: &str, lines: &[(LineKind, &str)]) -> Hunk {
    let lines = lines.iter().map(|(kind, text)| DiffLine {
        kind: *kind,
        text: format!("{text}\n").into_bytes(),
    });
    Hunk {
        before,
        lines: lines.collect(),
        section: section.to_owned(),
    }
}

fn diff_of(hunks: Vec<Hunk>) -> Diff {
    let mut diff = Diff::default();
    diff.hunks = hunks;
    diff
}

fn diff() -> Diff {
    use LineKind::{Added, Removed, Same};
    diff_of(vec![
        hunk(
            17,
            "total",
            &[(Same, "a"), (Removed, "b"), (Added, "c"), (Added, "d")],
        ),
        hunk(40, "", &[(Added, "e"), (Same, "f")]),
    ])
}

#[test]
fn lines_are_numbered_as_in_each_version_and_changes_through_all_blocks() {
    let rows = rows_of(&diff());
    let numbers: Vec<_> = rows
        .iter()
        .filter_map(|row| match row.kind {
            RowKind::Line { old, new, .. } => Some((old, new, row.covers.clone())),
            RowKind::Block | RowKind::Plain { .. } => None,
        })
        .collect();
    assert_eq!(
        numbers,
        [
            (Some(18), Some(18), 0..0),
            (Some(19), None, 0..1),
            (None, Some(19), 1..2),
            (None, Some(20), 2..3),
            (None, Some(42), 3..4),
            (Some(41), Some(43), 4..4),
        ]
    );
}

#[test]
fn a_block_is_named_as_git_names_it_and_stands_for_its_changes() {
    let rows = rows_of(&diff());
    let blocks: Vec<_> = rows
        .iter()
        .filter(|row| row.kind == RowKind::Block)
        .map(|row| (row.text.as_str(), row.covers.clone()))
        .collect();
    assert_eq!(
        blocks,
        [
            ("@@ -18,2 +18,3 @@ total", 0..3),
            ("@@ -41,1 +42,2 @@", 3..4),
        ]
    );
}

#[test]
fn a_new_file_starts_at_line_zero_of_nothing() {
    let new = diff_of(vec![hunk(0, "", &[(LineKind::Added, "a\r")])]);
    let rows = rows_of(&new);
    assert_eq!(rows[0].text, "@@ -0,0 +1,1 @@");
    assert_eq!(rows[1].text, "a");
}
