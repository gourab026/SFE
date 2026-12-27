// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::scan_server as fake;

fn findings(list: &[(&str, &str, &str)]) -> Vec<Finding> {
    (1..)
        .zip(list)
        .map(|(number, (file, severity, message))| {
            serde_json::from_value(fake::finding(number, file, severity, message)).expect("finding")
        })
        .collect()
}

fn example() -> Vec<Finding> {
    findings(&[
        ("web/app.py", "LOW", "Weak hash"),
        (
            "src/db/orders.py",
            "CRITICAL",
            "Open query. Anyone can read it.",
        ),
        (
            "./src/db/users.py",
            "CRITICAL",
            "Open query. Anyone can read it.",
        ),
        ("setup.py", "CRITICAL", "Leaked key"),
        ("web/app.py", "MEDIUM", "Weak hash"),
    ])
}

#[test]
fn the_same_problem_in_several_places_is_one_row_and_the_worst_comes_first() {
    let rows: Vec<_> = problems(&example())
        .iter()
        .map(|problem| {
            (
                problem.title().to_owned(),
                problem.severity,
                problem.places.len(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Open query".to_owned(), Severity::Critical, 2),
            ("Leaked key".to_owned(), Severity::Critical, 1),
            ("Weak hash".to_owned(), Severity::Medium, 1),
            ("Weak hash".to_owned(), Severity::Low, 1),
        ]
    );
}

#[test]
fn the_first_sentence_is_the_title() {
    for (message, title, explanation) in [
        ("Leaked key", "Leaked key", ""),
        ("Leaked key.", "Leaked key", ""),
        (
            "Reads os.environ badly. Fix it.",
            "Reads os.environ badly",
            "Fix it.",
        ),
        ("One line\nand another.", "One line", "and another."),
        ("  ", "", ""),
        ("漏洩。次", "漏洩。次", ""),
        (
            "Package: tar\nInstalled Version: 6.2.0\nFixed Version: 6.2.1",
            "tar",
            "",
        ),
    ] {
        let problems = problems(&findings(&[("a.py", "LOW", message)]));
        assert_eq!(
            (problems[0].title(), problems[0].explanation()),
            (title, explanation),
            "{message:?}"
        );
    }
}

#[test]
fn folders_are_counted_by_findings() {
    assert_eq!(
        folders(&example()),
        [
            ("src".to_owned(), 2),
            ("web".to_owned(), 2),
            (String::new(), 1)
        ]
    );
}

#[test]
fn filters_narrow_the_rows_together() {
    let problems = problems(&example());
    let shown = |filter: Filter| problems.iter().filter(|row| filter.shows(row)).count();
    assert_eq!(shown(Filter::default()), 4);
    let folder = |name: &str| Filter {
        folder: Some(name.to_owned()),
        ..Filter::default()
    };
    assert_eq!(shown(folder("web")), 2);
    assert_eq!(shown(folder("")), 1);
    assert_eq!(
        shown(Filter {
            severity: Some(Severity::Low),
            ..folder("web")
        }),
        1
    );
    let text = |text: &str| Filter {
        text: text.to_owned(),
        ..Filter::default()
    };
    assert_eq!(shown(text(" ORDERS ")), 1, "a file");
    assert_eq!(shown(text("anyone")), 1, "the explanation");
    assert_eq!(shown(text("nothing like it")), 0);
    assert_eq!(
        shown(Filter {
            category: Some(Category::Secret),
            ..Filter::default()
        }),
        0
    );
}
