// SPDX-License-Identifier: MIT

use std::collections::HashSet;

use super::{PlannedName, RenameRule, plan, shown};

/// Plans `batch` in a folder holding the batch plus `others`.
fn planned(batch: &[&str], others: &[&str], rule: &RenameRule) -> Vec<PlannedName> {
    let names: Vec<String> = batch.iter().map(|name| (*name).to_owned()).collect();
    let folder: HashSet<String> = batch
        .iter()
        .chain(others)
        .map(|name| (*name).to_owned())
        .collect();
    plan(&names, &folder, rule)
}

fn replacing(find: &str, replace: &str) -> RenameRule {
    RenameRule {
        find: find.into(),
        replace: replace.into(),
        number: false,
    }
}

fn new(name: &str) -> PlannedName {
    PlannedName::New(name.into())
}

#[test]
fn numbers_keep_extensions_and_pad_to_the_batch_size() {
    let rule = RenameRule {
        number: true,
        ..RenameRule::default()
    };
    let result = planned(
        &[
            "a.jpg", "b.jpg", "c.jpg", "d", "e", "f", "g", "h", "i", ".j",
        ],
        &[],
        &rule,
    );
    assert_eq!(result[0], new("a 01.jpg"));
    assert_eq!(result[3], new("d 04"));
    assert_eq!(result[9], new(".j 10"));
}

#[test]
fn find_and_replace_changes_names_but_not_extensions() {
    assert_eq!(
        planned(
            &["txt draft.txt", "other.md"],
            &[],
            &replacing("txt", "note")
        ),
        [new("note draft.txt"), PlannedName::Unchanged]
    );
}

/// Batch, other names in the folder, rule, index of the item that must block, and why.
type ClashCase = (
    &'static [&'static str],
    &'static [&'static str],
    RenameRule,
    usize,
    &'static str,
);

#[test]
fn blocks_every_name_that_could_overwrite_or_clash() {
    let cases: &[ClashCase] = &[
        (
            &["old.txt"],
            &["new.txt"],
            replacing("old", "new"),
            0,
            "a name in the folder",
        ),
        (
            &["x1", "x2"],
            &[],
            replacing("1", "2"),
            0,
            "the name another item holds",
        ),
        (
            &["n1", "n1x"],
            &[],
            replacing("x", ""),
            1,
            "an unchanged item's name",
        ),
        (&["a"], &[], replacing("a", "/"), 0, "a slash"),
        (&["a"], &[], replacing("a", ""), 0, "an empty name"),
    ];
    for (batch, others, rule, index, why) in cases {
        let result = planned(batch, others, rule);
        assert!(result[*index].blocks(), "{why}: {result:?}");
    }
}

#[test]
fn two_items_wanting_the_same_free_name_both_block() {
    assert_eq!(
        planned(&["h1", "h11"], &[], &replacing("1", "")),
        [
            PlannedName::Taken("h".into()),
            PlannedName::Taken("h".into())
        ]
    );
    assert_eq!(
        planned(&["b-1", "b-2"], &[], &replacing("-", "")),
        [new("b1"), new("b2")]
    );
}

#[test]
fn a_long_batch_shows_the_names_that_block_it_first() {
    let taken = PlannedName::Taken("b".into());
    let batch = [new("a"), PlannedName::Unchanged, taken, new("c")];

    assert_eq!(shown(&batch, 4), [0, 1, 2, 3]);
    assert_eq!(shown(&batch, 2), [2, 0]);
}
