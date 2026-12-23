// SPDX-License-Identifier: MIT

use super::*;
use crate::services::RenameRecord;

fn at(path: &str) -> Location {
    Location::local(path)
}

fn pending(entry: UndoEntry, batch: Option<u64>) -> PendingUndo {
    PendingUndo {
        background: false,
        generation: 0,
        entry,
        completed: None,
        claimed: false,
        batch,
    }
}

fn rename(from: &str, to: &str) -> UndoEntry {
    UndoEntry::Rename(RenameRecord {
        original: at(from),
        current: at(to),
        native_name: at(to).file_name().expect("name").to_owned(),
        display_name: at(to).display_name(),
        is_hidden: false,
    })
}

#[test]
fn steps_are_newest_first_and_a_batch_is_one_step() {
    let stack = [
        pending(UndoEntry::Copy(vec![at("/a/one"), at("/a/two")]), None),
        pending(rename("/a/x", "/a/x1"), Some(4)),
        pending(rename("/a/y", "/a/y1"), Some(4)),
        pending(rename("/a/z", "/a/z1"), Some(5)),
    ];
    let shown: Vec<_> = steps(&stack)
        .into_iter()
        .map(|step| (step.action, step.items, step.first))
        .collect();
    assert_eq!(
        shown,
        [
            (UndoAction::RenamedTo("z1".to_owned()), 1, at("/a/z")),
            (UndoAction::RenamedTo("y1".to_owned()), 2, at("/a/y")),
            (UndoAction::AddedTo(Some(at("/a"))), 2, at("/a/one")),
        ]
    );
}
