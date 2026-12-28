// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::Upstreamed;

fn branch(name: &str, remote: bool, changed: i64) -> Branch {
    Branch {
        name: name.to_owned(),
        id: String::new(),
        remote,
        current: false,
        upstream: None,
        changed,
        subject: String::new(),
    }
}

#[test]
fn branches_are_found_by_name_and_shown_once() {
    let mut main = branch("main", false, 1);
    main.current = true;
    main.upstream = Some(Upstreamed {
        name: "origin/main".to_owned(),
        tracking: None,
    });
    let look = Look {
        branches: vec![
            branch("old", false, 2),
            branch("Reminders", false, 3),
            main,
            branch("origin/main", true, 1),
            branch("origin/csv", true, 1),
        ],
        ..Look::default()
    };
    let names = |query, remote| -> Vec<&str> {
        let found = matching(&look, query, remote).into_iter();
        found.map(|branch| branch.name.as_str()).collect()
    };
    assert_eq!(names("", false), ["main", "Reminders", "old"]);
    assert_eq!(names("", true), ["origin/csv"]);
    assert_eq!(names(" REM ", false), ["Reminders"]);
    assert!(names("none", true).is_empty());
}
