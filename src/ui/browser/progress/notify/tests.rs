// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn only_a_long_operation_nobody_watches_is_told() {
    let long = LONG_OPERATION;
    let short = LONG_OPERATION - Duration::from_millis(1);
    for (took, window_active, enabled, told) in [
        (long, false, true, true),
        (short, false, true, false),
        (long, true, true, false),
        (long, false, false, false),
    ] {
        assert_eq!(
            is_worth_telling(took, window_active, enabled),
            told,
            "{took:?}, active {window_active}, enabled {enabled}"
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
        copy.ending(&BrowserEvent::TransferCompleted),
        Some("Copy complete")
    );
    assert_eq!(copy.ending(&archive_done), None);
    assert_eq!(
        copy.ending(&BrowserEvent::DeletionFinished { succeeded: true }),
        None
    );
}
