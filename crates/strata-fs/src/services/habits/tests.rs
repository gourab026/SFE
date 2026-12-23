// SPDX-License-Identifier: MIT

use super::*;

fn files(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn moved(habits: &mut Habits, times: u32, names: &[&str], to: &str) {
    for _ in 0..times {
        habits.record(&files(names), Path::new(to));
    }
}

#[test]
fn likely_folders_follow_the_kind_of_file_and_then_the_folder() {
    let mut habits = Habits::default();
    moved(&mut habits, 2, &["/in/a.pdf"], "/invoices");
    moved(&mut habits, 2, &["/in/a.jpg"], "/pictures");
    moved(&mut habits, 1, &["/in/a.pdf"], "/once");
    moved(&mut habits, 5, &["/other/a.zip"], "/archives");

    let likely = |name: &str| habits.likely_destinations(&files(&[name]), 3);
    assert_eq!(likely("/in/new.PDF"), files(&["/invoices", "/pictures"]));
    assert_eq!(likely("/elsewhere/new.pdf"), files(&["/invoices"]));
    assert_eq!(likely("/elsewhere/new.txt"), files(&[]));
    assert_eq!(
        likely("/invoices/new.pdf"),
        files(&[]),
        "the folder the file is in is no suggestion"
    );
}

#[test]
fn a_repeated_move_is_offered_as_a_rule_once_and_can_be_declined() {
    let mut habits = Habits::default();
    moved(
        &mut habits,
        1,
        &["/in/a.pdf", "/in/b.pdf", "/in/c.pdf"],
        "/invoices",
    );
    assert_eq!(habits.take_offer(), None, "several files are one move");
    moved(&mut habits, 2, &["/in/a.pdf"], "/invoices");
    moved(&mut habits, 3, &["/in/folder"], "/projects");
    let offer = habits.take_offer().expect("a regular move");
    assert_eq!((offer.extension.as_str(), offer.moves), ("pdf", 3));
    assert_eq!(habits.take_offer(), None);
    assert_eq!(habits.possible_rules().count(), 1);
    habits.decline(&offer);
    assert_eq!(habits.possible_rules().count(), 0);
}
