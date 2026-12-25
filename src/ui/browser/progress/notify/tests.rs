// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_long_operation_or_a_problem_nobody_watches_is_told() {
    let long = LONG_OPERATION;
    let short = LONG_OPERATION - Duration::from_millis(1);
    for (took, problem, window_active, enabled, told) in [
        (long, false, false, true, true),
        (short, false, false, true, false),
        (long, false, true, true, false),
        (long, false, false, false, false),
        (short, true, false, true, true),
        (short, true, true, true, false),
        (long, true, false, false, false),
    ] {
        assert_eq!(
            is_worth_telling(took, problem, window_active, enabled),
            told,
            "{took:?}, problem {problem}, active {window_active}, enabled {enabled}"
        );
    }
}

#[test]
fn an_event_of_another_operation_does_not_end_a_task() {
    let copy = RunningTask::new("Copying items", 3, "Backup".to_owned());
    let archive_done = BrowserEvent::ArchiveCompleted {
        select_name: String::new(),
    };
    assert_eq!(
        copy.ending(&BrowserEvent::TransferCompleted { not_copied: 0 }),
        Some(Ending::done("Copy complete"))
    );
    assert_eq!(copy.ending(&archive_done), None);
    assert_eq!(
        copy.ending(&BrowserEvent::DeletionFinished { succeeded: true }),
        None
    );
}

#[test]
fn a_copy_with_items_missing_is_not_told_as_complete() {
    for (heading, count) in [
        ("Copying items", "items_not_copied"),
        ("Moving items", "items_kept"),
    ] {
        let task = RunningTask::new(heading, 5, String::new());
        let ending = task.ending(&BrowserEvent::TransferCompleted { not_copied: 2 });
        assert_eq!(
            ending,
            Some(Ending {
                title: "Completed with errors",
                problem: Some(crate::i18n::count(count, 2)),
            })
        );
    }
}
