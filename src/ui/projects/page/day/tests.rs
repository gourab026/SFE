// SPDX-License-Identifier: MIT

use super::*;

fn day(counted: u64, dated: u64, named: usize) -> Shown {
    let file = RecentFile {
        path: "/work/site/a.txt".into(),
        modified: std::time::SystemTime::UNIX_EPOCH,
    };
    Shown {
        day: 0,
        title: String::new(),
        work: DayWork {
            files: counted,
            commits: 1,
        },
        commits: Vec::new(),
        files: Some(Files {
            latest: vec![file; named],
            dated,
        }),
    }
}

#[test]
fn files_that_are_counted_but_not_named_are_explained() {
    assert_eq!(what_is_left_out(&day(0, 0, 0)), None);
    assert_eq!(what_is_left_out(&day(3, 3, 3)), None);
    let many = what_is_left_out(&day(3_608, 3_608, FILES_NAMED)).expect("text");
    assert!(many.contains(&FILES_NAMED.to_string()), "{many}");
    let gone = what_is_left_out(&day(5, 2, 2)).expect("text");
    assert_ne!(gone, many);

    let unread = Shown {
        files: None,
        ..day(5, 0, 0)
    };
    assert_eq!(what_is_left_out(&unread).as_deref(), Some("Measuring…"));
}
