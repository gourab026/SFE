// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::Tracking;

const NOW: i64 = 1_800_000_000;
const SETTLED: i64 = 2 * DAY;

fn repository(changes: usize, ahead: usize, last_commit: Option<i64>) -> Repository {
    Repository {
        top: PathBuf::from("/work/site"),
        status: git::Status {
            tracking: Some(Tracking { ahead, behind: 0 }),
            changes,
            ..git::Status::default()
        },
        commits: last_commit
            .map(|time| git::Commit {
                id: "0".repeat(40),
                time,
                subject: "Work".to_owned(),
            })
            .into_iter()
            .collect(),
    }
}

fn for_repository(repository: Repository) -> Vec<Advice> {
    let facts = Facts {
        repositories: vec![repository],
        ..Facts::default()
    };
    advice(&facts, &BTreeMap::new(), NOW)
}

#[test]
fn a_project_in_order_needs_nothing() {
    assert!(advice(&Facts::default(), &BTreeMap::new(), NOW).is_empty());
    assert!(for_repository(repository(0, 0, Some(NOW - SETTLED * 9))).is_empty());
}

#[test]
fn unsaved_work_is_mentioned_only_once_it_was_left() {
    let old = NOW - SETTLED;
    assert_eq!(
        for_repository(repository(3, 2, Some(old))),
        [
            Advice::NotCommitted {
                top: PathBuf::from("/work/site"),
                changes: 3,
                last_commit: old,
            },
            Advice::NotPushed {
                top: PathBuf::from("/work/site"),
                commits: 2,
                last_commit: old,
            },
        ]
    );
    assert!(for_repository(repository(3, 2, Some(old + 1))).is_empty());
    assert!(for_repository(repository(3, 0, None)).is_empty());
}

fn problems(scan: &str) -> Option<Problems> {
    Some(Problems {
        found: "1 critical problem".to_owned(),
        scan: scan.to_owned(),
    })
}

fn missing(targets: &[&str]) -> BTreeSet<String> {
    targets.iter().map(ToString::to_string).collect()
}

fn waiting(files: &[&str]) -> BTreeSet<PathBuf> {
    files.iter().map(PathBuf::from).collect()
}

#[test]
fn the_most_urgent_comes_first() {
    let facts = Facts {
        problems: problems("one"),
        missing: missing(&["file:///a"]),
        waiting: waiting(&["/in/a.pdf"]),
        repositories: vec![repository(1, 0, Some(0))],
        ..Facts::default()
    };
    let keys: Vec<_> = advice(&facts, &BTreeMap::new(), NOW)
        .iter()
        .map(Advice::key)
        .collect();
    assert_eq!(
        keys,
        ["problems", "missing", "waiting", "not-committed /work/site"]
    );
}

#[test]
fn a_serious_problem_in_the_last_project_is_not_crowded_out() {
    let of = |id: &str, advice| (id.to_owned(), advice);
    let files = || Advice::Waiting(waiting(&["/in/a.pdf"]));
    let found = Advice::Problems(problems("one").expect("problems"));
    let all = vec![of("a", files()), of("b", files()), of("c", found)];
    let shown: Vec<_> = most_urgent(all, 2).into_iter().map(|(id, _)| id).collect();
    assert_eq!(shown, ["c", "a"]);
}

#[test]
fn dismissed_advice_returns_for_other_things_in_the_same_number() {
    let cases = [
        (
            Facts {
                problems: problems("monday"),
                ..Facts::default()
            },
            Facts {
                problems: problems("friday"),
                ..Facts::default()
            },
        ),
        (
            Facts {
                missing: missing(&["file:///a"]),
                ..Facts::default()
            },
            Facts {
                missing: missing(&["file:///b"]),
                ..Facts::default()
            },
        ),
        (
            Facts {
                waiting: waiting(&["/in/a.pdf"]),
                ..Facts::default()
            },
            Facts {
                waiting: waiting(&["/in/b.pdf"]),
                ..Facts::default()
            },
        ),
    ];
    for (before, after) in cases {
        let shown = &advice(&before, &BTreeMap::new(), NOW)[0];
        let dismissed = BTreeMap::from([(shown.key(), shown.state())]);
        assert!(advice(&before, &dismissed, NOW).is_empty(), "{shown:?}");
        assert_eq!(advice(&after, &dismissed, NOW).len(), 1, "{shown:?}");
    }
}

#[test]
fn reminders_follow_the_project_s_own_choice() {
    let mut facts = Facts {
        repositories: vec![repository(1, 1, Some(NOW - 3 * DAY))],
        ..Facts::default()
    };
    let count = |facts: &Facts| advice(facts, &BTreeMap::new(), NOW).len();
    assert_eq!(count(&facts), 2);
    facts.git.uncommitted_days = 7;
    assert_eq!(count(&facts), 1);
    facts.git.remind_unpushed = false;
    assert_eq!(count(&facts), 0);
}
