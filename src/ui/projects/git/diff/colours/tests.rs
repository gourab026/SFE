// SPDX-License-Identifier: MIT

use super::*;

fn part(old: &str, new: &str) -> Option<(String, String)> {
    let (before, after) = changed_part(old, new)?;
    Some((old[before].to_owned(), new[after].to_owned()))
}

#[test]
fn only_what_differs_between_two_lines_is_marked() {
    for (old, new, before, after) in [
        ("sum += price;", "sum += price * count;", "", " * count"),
        ("\"version\": \"1.4.0\"", "\"version\": \"1.5.0\"", "4", "5"),
        ("return aa;", "return a;", "a", ""),
        ("Straße 1 é", "Straße 2 é", "1", "2"),
    ] {
        let expected = Some((before.to_owned(), after.to_owned()));
        assert_eq!(part(old, new), expected, "{old} → {new}");
    }
}

#[test]
fn different_lines_are_not_compared() {
    for (old, new) in [
        ("let a = 1;", "return total(items);"),
        ("    }", "    serve_all();"),
        ("", "new"),
    ] {
        assert_eq!(part(old, new), None, "{old} → {new}");
    }
}

fn rows(lines: &[(LineKind, &str)]) -> Vec<Row> {
    let rows = lines.iter().map(|(kind, text)| Row {
        kind: RowKind::Line {
            kind: *kind,
            old: None,
            new: None,
        },
        text: (*text).to_owned(),
        covers: 0..0,
    });
    rows.collect()
}

#[test]
fn lines_are_compared_only_when_as_many_came_as_went() {
    use LineKind::{Added, Removed, Same};
    let pairs = rows(&[
        (Same, "start"),
        (Removed, "a = 1"),
        (Removed, "b = 1"),
        (Added, "a = 2"),
        (Added, "b = 3"),
        (Added, "after"),
    ]);
    assert_eq!(marks_of(&pairs[..5])[1..], vec![Some(4..5); 4]);
    assert_eq!(marks_of(&pairs), vec![None; 6]);
}
