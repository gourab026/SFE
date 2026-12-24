// SPDX-License-Identifier: MIT

use super::{
    super::tests::{
        Desk, account, add_project, finished, problems, scanned, texts, view, wait_until,
        with_scans,
    },
    *,
};
use crate::{services::sentrint, test_support::gtk_test};

const PROJECT: &str = "shop";

#[test]
fn the_mark_says_what_is_new_about_a_project() {
    let idle = Standing {
        connected: true,
        step: None,
        trouble: None,
        running: None,
        last: None,
    };
    let checking = Standing {
        step: Some(Step::Checking),
        running: Some(scanned(1)),
        ..idle.clone()
    };
    let done = |found| Standing {
        last: Some(finished(1, found)),
        ..idle.clone()
    };
    let with = |standing: &Standing, trouble| Standing {
        trouble: Some(trouble),
        ..standing.clone()
    };
    let stopped = Trouble::KeyStopped;
    for (standing, expected) in [
        (idle.clone(), None),
        (with(&idle, stopped), None),
        (
            with(&idle, Trouble::DidNotFinish),
            Some(Mark::Attention(Trouble::DidNotFinish)),
        ),
        (checking.clone(), Some(Mark::Scanning(Step::Checking))),
        (
            with(&checking, Trouble::Unreachable),
            Some(Mark::Scanning(Step::Checking)),
        ),
        (with(&checking, stopped), Some(Mark::Attention(stopped))),
        (done(problems(0, 0)), Some(Mark::Clean)),
        (done(problems(1, 3)), Some(Mark::Problems(4))),
        (
            with(&done(problems(1, 3)), stopped),
            Some(Mark::Attention(stopped)),
        ),
        (
            Standing {
                connected: false,
                ..done(problems(1, 3))
            },
            None,
        ),
    ] {
        assert_eq!(mark(&standing), expected, "{standing:?}");
    }
}

#[test]
fn both_windows_follow_the_setting_at_once() {
    gtk_test(
        "ui::security_scan::chip::tests::both_windows_follow_the_setting_at_once",
        || {
            let _desk = Desk::new();
            let directory = tempfile::tempdir().expect("directory");
            add_project(PROJECT, directory.path());
            sentrint::save(&with_scans(PROJECT, |scans| {
                scans.last = Some(finished(1, problems(1, 3)));
            }));
            let preferences = PreferenceManager::shared();
            let folder = Location::local(directory.path());
            let windows = [view(), view()].map(|view| {
                view.navigate_location(folder.clone());
                wait_until("the folder", || view.browser().active_location().is_some());
                let chip = Chip::new(&view, &preferences);
                (view, chip)
            });
            let shown =
                |index: usize| -> Vec<String> { texts(windows[index].1.widget().upcast_ref()) };
            assert!(shown(0).is_empty() && shown(1).is_empty());
            for _ in 0..2 {
                preferences.set_security_scans(true);
                wait_until("both marks", || shown(0) == ["4"] && shown(1) == ["4"]);
                preferences.set_security_scans(false);
                assert!(shown(0).is_empty() && shown(1).is_empty());
            }
        },
    );
}

#[test]
fn another_place_shows_a_scan_that_is_under_way_but_no_old_results() {
    gtk_test(
        "ui::security_scan::chip::tests::another_place_shows_a_scan_that_is_under_way_but_no_old_results",
        || {
            let _desk = Desk::new();
            add_project(PROJECT, std::path::Path::new("/srv/shop-api"));
            let mut saved = account();
            let scans = saved.projects.entry(PROJECT.to_owned()).or_default();
            scans.last = Some(finished(1, problems(1, 3)));
            super::super::tests::turn_on(saved.clone());
            assert_eq!(shown(None), None);
            assert_eq!(
                shown(Some(PROJECT)).map(|shown| shown.mark),
                Some(Mark::Problems(4))
            );

            super::super::change_saved(|saved| {
                let scans = saved.projects.get_mut(PROJECT).expect("scans");
                scans.running = Some(scanned(2));
            });
            assert_eq!(
                shown(None).map(|shown| (shown.name, shown.mark)),
                Some(("Shop".to_owned(), Mark::Scanning(Step::Checking)))
            );
        },
    );
}
