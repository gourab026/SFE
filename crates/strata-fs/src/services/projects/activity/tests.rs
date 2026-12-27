// SPDX-License-Identifier: MIT

use super::*;

const TODAY: Day = 20_000;

fn found(days: &[(Day, u64)]) -> Summary {
    Summary {
        days: days.iter().copied().collect(),
        bytes: 10,
        ..Summary::default()
    }
}

#[test]
fn a_day_keeps_its_highest_count_and_old_days_go() {
    let mut activity = Activity::default();
    let oldest = TODAY + 1 - ACTIVITY_DAYS as Day;
    activity.note(&found(&[(oldest, 4), (TODAY, 7)]), TODAY);
    // Five of today's files change again tomorrow, so they no longer carry today's date.
    activity.note(&found(&[(TODAY, 2), (TODAY + 1, 5)]), TODAY + 1);

    let days = activity.until(TODAY + 1);
    assert_eq!(days.len(), ACTIVITY_DAYS);
    assert_eq!(days[ACTIVITY_DAYS - 2..], [7, 5]);
    assert_eq!(days.iter().sum::<u64>(), 12, "the oldest day is forgotten");
    assert_eq!(activity.measured, TODAY + 1);
}

#[test]
fn projects_are_kept_apart_and_a_deleted_one_is_forgotten() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("sfe/project-activity.json");
    note_in(&path, "a", &found(&[(TODAY, 3)]), TODAY).expect("saved");
    let noted = note_in(&path, "b", &found(&[(TODAY, 1)]), TODAY).expect("saved");
    assert_eq!(noted.days[&TODAY], 1);

    forget_in(&path, "a").expect("forgotten");

    let all = read_all(&path).expect("read");
    assert_eq!(all.keys().collect::<Vec<_>>(), ["b"]);
}

#[test]
fn a_damaged_file_starts_over_and_a_newer_one_is_left_alone() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("project-activity.json");
    std::fs::write(&path, "{").expect("file");
    note_in(&path, "a", &found(&[(TODAY, 3)]), TODAY).expect("saved");

    let newer = r#"{"version":2,"projects":"moved"}"#;
    std::fs::write(&path, newer).expect("file");
    assert!(note_in(&path, "a", &found(&[]), TODAY).is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("file"), newer);
}
