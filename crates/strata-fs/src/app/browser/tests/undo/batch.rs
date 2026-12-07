// SPDX-License-Identifier: MIT

use super::*;

fn location(name: &str) -> Location {
    Location::local(format!("/fixture/{name}"))
}

fn rename_to(browser: &Rc<Browser>, name: &str, renamed: &str) {
    browser
        .rename(
            fixture_entry(&format!("/fixture/{name}")),
            renamed.to_owned(),
        )
        .expect("rename starts");
}

fn replay_requests_after(start: impl FnOnce() -> bool, count: usize) -> Vec<(Location, Location)> {
    forget_requests(&UNDO_RENAME_REQUESTS);
    assert!(start(), "the replay starts");
    pump_until(|| requests_in(&UNDO_RENAME_REQUESTS).len() >= count);
    drain_main_context();
    requests_in(&UNDO_RENAME_REQUESTS)
}

fn batched_entries() -> usize {
    PENDING_UNDO.with(|pending| {
        pending
            .borrow()
            .history
            .iter()
            .filter(|pending| pending.batch.is_some())
            .count()
    })
}

#[test]
fn one_undo_reverts_a_rename_batch_and_one_redo_repeats_it() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("the async test lock should not be poisoned");
    let browser = operating_browser();
    rename_to(&browser, "solo.txt", "solo-new.txt");
    browser.begin_undo_batch();
    for name in ["a", "b", "c"] {
        rename_to(&browser, &format!("{name}.txt"), &format!("{name}-new.txt"));
    }
    browser.end_undo_batch();

    let undone = replay_requests_after(|| undo_pending_rename(&browser), 3);
    assert_eq!(
        undone,
        ["c", "b", "a"].map(|name| (
            location(&format!("{name}-new.txt")),
            location(&format!("{name}.txt"))
        )),
        "newest first, and the rename before the batch stays"
    );
    let (_, current, _) = browser.pending_undo_rename().expect("solo rename");
    assert_eq!(current, location("solo-new.txt"));

    let (generation, _, _) = browser.pending_redo_rename().expect("batch redo");
    let redone = replay_requests_after(|| browser.redo_rename(generation), 3);
    assert_eq!(
        redone,
        ["a", "b", "c"].map(|name| (
            location(&format!("{name}.txt")),
            location(&format!("{name}-new.txt"))
        ))
    );
    assert_eq!(pending_redo_entry(), None);
    assert_eq!(
        batched_entries(),
        3,
        "the redone batch undoes as one step again"
    );
}

#[test]
fn the_history_limit_drops_a_rename_batch_only_as_a_whole() {
    let browser = operating_browser();
    let size = MAX_UNDO_HISTORY + 8;
    browser.begin_undo_batch();
    for index in 0..size {
        rename_to(
            &browser,
            &format!("{index}.txt"),
            &format!("{index}-new.txt"),
        );
    }
    browser.end_undo_batch();
    for index in 1..MAX_UNDO_HISTORY {
        push_pending_undo(trash_undo(vec![location(&format!("other-{index}.txt"))]));
    }
    assert_eq!(
        batched_entries(),
        size,
        "the batch is one of the kept steps"
    );

    push_pending_undo(trash_undo(vec![location("one-more.txt")]));
    assert_eq!(batched_entries(), 0);
    PENDING_UNDO.with(|pending| assert_eq!(pending.borrow().history.len(), MAX_UNDO_HISTORY));
}
