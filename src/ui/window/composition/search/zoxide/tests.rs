// SPDX-License-Identifier: MIT

use std::{cell::Cell, time::Duration};

use super::*;
use crate::test_support::gtk_test;

fn settle_until(done: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() && std::time::Instant::now() < deadline {
        context.iteration(false);
    }
}

fn listed(history: &NavigationHistory, path: &str) -> bool {
    history
        .search("")
        .iter()
        .any(|item| item.path.as_os_str() == path)
}

#[test]
fn jump_lists_zoxide_folders_only_while_the_setting_is_on() {
    gtk_test(
        "ui::window::composition::search::zoxide::tests::jump_lists_zoxide_folders_only_while_the_setting_is_on",
        || {
            let directory = tempfile::tempdir().expect("history directory");
            let history = Rc::new(NavigationHistory::open(
                directory.path().join("history.json"),
            ));
            let refreshed = Rc::new(Cell::new(0));

            let count = refreshed.clone();
            refresh(
                &history,
                true,
                || Ok(vec![(PathBuf::from("/from/zoxide"), 12.0)]),
                move || count.set(count.get() + 1),
            );
            settle_until(|| refreshed.get() == 1);
            assert!(listed(&history, "/from/zoxide"));

            let count = refreshed.clone();
            refresh(
                &history,
                true,
                || Err(io::Error::other("zoxide failed")),
                move || count.set(count.get() + 1),
            );
            settle_until(|| refreshed.get() == 2);
            assert!(
                listed(&history, "/from/zoxide"),
                "a failed read keeps the last list"
            );

            let count = refreshed.clone();
            refresh(
                &history,
                false,
                || unreachable!(),
                move || count.set(count.get() + 1),
            );
            assert_eq!(refreshed.get(), 3);
            assert!(!listed(&history, "/from/zoxide"));
        },
    );
}
