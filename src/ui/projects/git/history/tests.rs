// SPDX-License-Identifier: MIT

use super::*;

fn entry(names: &[&str]) -> HistoryEntry {
    HistoryEntry {
        id: "4e1c9a2f".to_owned(),
        parents: Vec::new(),
        author: String::new(),
        written: 0,
        names: names.iter().map(|name| (*name).to_owned()).collect(),
        subject: String::new(),
        path: None,
    }
}

#[test]
fn names_at_a_commit_are_told_apart() {
    let names = ["HEAD -> main", "tag: v2", "origin/main", "origin/HEAD"];
    let expected = [
        ("main".to_owned(), "current"),
        ("v2".to_owned(), "tag"),
        ("origin/main".to_owned(), "branch"),
    ];
    assert_eq!(names_of(&entry(&names)), expected);
}

#[test]
fn the_place_in_the_list_is_named() {
    let mut page = Page {
        entries: vec![entry(&[]), entry(&[])],
        total: Some(18),
        ..Page::default()
    };
    assert_eq!(place_of(&page, 16), "17–18 of 18");
    page.total = None;
    assert_eq!(place_of(&page, 0), "1–2");
}
