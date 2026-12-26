// SPDX-License-Identifier: MIT

use std::{fs, thread, time::Duration};

use super::*;

#[test]
fn a_file_made_just_after_a_folder_opened_in_place_is_shown() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("async lock");
    let folder = tempfile::tempdir().expect("folder");
    let trip = folder.path().join("trip");
    fs::create_dir(&trip).expect("subfolder");
    fs::write(trip.join("first.txt"), "first").expect("file");
    // The later change needs another timestamp than this one.
    thread::sleep(Duration::from_millis(20));
    let source = Rc::new(LateWatchSource::default());
    let browser = Browser::new(source.clone());
    browser.set_opens_in_place(true);
    browser.navigate(Location::local(folder.path()));
    pump_until(|| browser.settled(0));
    let shows = |name: &str| {
        let location = Location::local(trip.join(name));
        let state = browser.state.borrow();
        let mut entries = state.columns[0].entries.iter();
        entries.any(|entry| entry.location == location)
    };
    browser.toggle_in_place(0, 0);
    pump_until(|| shows("first.txt"));

    fs::write(trip.join("second.txt"), "second").expect("file");
    source.watches_go_live();
    pump_until(|| shows("second.txt"));

    assert!(shows("first.txt") && shows("second.txt"));
    drain_main_context();
}
