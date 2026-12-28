// SPDX-License-Identifier: MIT

use super::*;

fn record(visits: &mut Visits, folder: &str, names: &[&str]) -> bool {
    visits.record(Path::new(folder), names.iter().map(OsStr::new))
}

#[test]
fn only_names_that_came_after_the_last_visit_are_new() {
    let mut visits = Visits::default();
    assert!(visits.known(Path::new("/downloads")).is_none());
    assert!(record(&mut visits, "/downloads", &["a.pdf", "b.pdf"]));
    let known = visits.known(Path::new("/downloads")).expect("visit");
    assert!(known.has(OsStr::new("a.pdf")));
    assert!(!known.has(OsStr::new("c.pdf")));
    assert!(visits.known(Path::new("/other")).is_none());
    assert!(!record(&mut visits, "/downloads", &["b.pdf", "a.pdf"]));
    assert!(record(&mut visits, "/downloads", &["b.pdf"]));
}

#[test]
fn no_name_can_be_read_from_what_is_kept() {
    let mut visits = Visits::default();
    record(&mut visits, "/home/someone/secret", &["diary.txt"]);
    let kept = format!("{visits:?}");
    assert!(!kept.contains("secret") && !kept.contains("diary"));
    let mut other = Visits::default();
    record(&mut other, "/home/someone/secret", &["diary.txt"]);
    assert_ne!(visits.folders, other.folders);
}

#[test]
fn the_oldest_folders_and_very_full_ones_are_let_go() {
    let mut visits = Visits::default();
    for number in 0..=MAX_FOLDERS {
        record(&mut visits, &format!("/{number}"), &["a"]);
    }
    assert!(visits.known(Path::new("/0")).is_none());
    assert!(visits.known(Path::new("/1")).is_some());
    let many: Vec<String> = (0..=MAX_NAMES).map(|number| number.to_string()).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(record(&mut visits, "/1", &many));
    assert!(visits.known(Path::new("/1")).is_none());
}
