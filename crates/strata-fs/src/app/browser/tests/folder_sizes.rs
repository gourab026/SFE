// SPDX-License-Identifier: MIT

use super::*;
use crate::services::file_activity::{self, OperationScope};

fn listing() -> (
    Rc<Browser>,
    Rc<RefCell<Vec<BrowserEvent>>>,
    Rc<ScriptedSource>,
) {
    let mut source = ScriptedSource::scripted(vec!["note.txt"], Vec::new());
    source.dirs = vec!["large", "medium", "small"];
    source.watched = true;
    let (browser, events, source) = scripted_browser(source);
    browser.navigate(Location::local("/fixture"));
    browser.set_folder_sizes(true);
    (browser, events, source)
}

fn names(browser: &Browser) -> Vec<String> {
    browser.state.borrow().columns[0]
        .entries
        .iter()
        .map(|entry| entry.display_name.clone())
        .collect()
}

fn position(browser: &Browser, name: &str) -> usize {
    names(browser)
        .iter()
        .position(|entry| entry == name)
        .expect("a listed name")
}

fn size(browser: &Browser, name: &str) -> MetadataValue<u64> {
    browser
        .entry_at(0, position(browser, name))
        .expect("a listed name")
        .size
}

fn show(browser: &Rc<Browser>, source: &ScriptedSource, name: &str, bytes: u64) {
    let directory = browser
        .state
        .borrow()
        .request_id_for_depth(0)
        .expect("a listing");
    // An out-of-date position, as after rows moved while the folder was measured.
    browser.show_folder_size((0, directory), (3, source.entry_location(name)), bytes);
}

#[test]
fn sorting_by_size_orders_folders_by_the_totals_that_arrive() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let (browser, _, source) = listing();
    for entry in &mut browser.state.borrow_mut().columns[0].entries {
        entry.modified_unix_seconds = MetadataValue::Known(1);
        if !entry.is_directory() {
            entry.size = MetadataValue::Known(5);
        }
    }
    browser.set_sort(0, SortKey::Size, SortDirection::Descending);
    pump_until(|| !browser.sort_in_flight());

    show(&browser, &source, "small", 10);
    show(&browser, &source, "large", 1_000);
    show(&browser, &source, "medium", 100);
    pump_until(|| names(&browser) == ["large", "medium", "small", "note.txt"]);

    assert_eq!(names(&browser), ["large", "medium", "small", "note.txt"]);
    assert_eq!(size(&browser, "large"), MetadataValue::Known(1_000));
}

#[test]
fn an_operation_inside_a_folder_and_switching_off_forget_its_total() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let (browser, events, source) = listing();
    show(&browser, &source, "large", 1_000);
    show(&browser, &source, "small", 10);

    drop(file_activity::begin(OperationScope {
        roots: vec!["/fixture/large/deep/inside/film.mkv".into()],
        folders: vec!["/fixture/large/deep/inside".into()],
    }));
    assert_eq!(size(&browser, "large"), MetadataValue::Unknown);
    assert_eq!(size(&browser, "small"), MetadataValue::Known(10));

    events.borrow_mut().clear();
    browser.set_folder_sizes(false);
    assert_eq!(size(&browser, "small"), MetadataValue::Unknown);
    assert!(matches!(
        events.borrow().as_slice(),
        [BrowserEvent::MetadataFilled { depth: 0, updates }]
            if updates.len() == 1 && updates[0].1.display_name == "small"
    ));
}

#[test]
fn a_total_for_a_folder_that_was_left_changes_nothing() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let (browser, events, source) = listing();
    let left = browser
        .state
        .borrow()
        .request_id_for_depth(0)
        .expect("a listing");
    browser.navigate(Location::local("/elsewhere"));
    events.borrow_mut().clear();

    browser.show_folder_size((0, left), (0, source.entry_location("large")), 1_000);

    assert!(events.borrow().is_empty());
}
