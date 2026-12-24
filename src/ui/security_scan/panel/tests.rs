// SPDX-License-Identifier: MIT

use super::{
    super::tests::{
        Desk, add_project, button, finished, problems, published_repository, pushed, refused,
        repository, scanned, shows, texts, turn_on, view, wait_until, with_scans,
    },
    *,
};
use crate::{
    services::git::Upstream,
    test_support::{gtk_test, scan_server as fake},
};

const PROJECT: &str = "shop";

fn local(pushed_commit: Option<&str>) -> Repository {
    Repository {
        top: "/srv/shop-api".into(),
        on_github: repository(),
        upstream: Some(Upstream {
            remote: "origin".to_owned(),
            branch: "main".to_owned(),
            pushed: pushed_commit.map(str::to_owned),
        }),
    }
}

fn idle() -> Standing {
    Standing {
        connected: true,
        step: None,
        trouble: None,
        running: None,
        last: None,
    }
}

#[test]
fn the_state_follows_what_the_user_has_to_do_next() {
    let busy = refused(Code::RateLimitExceeded, 429);
    let result = |found| Some(finished(1, found));
    let checking = Standing {
        step: Some(Step::Checking),
        running: Some(scanned(1)),
        ..idle()
    };
    for (standing, expected) in [
        (
            Standing {
                connected: false,
                last: result(problems(1, 0)),
                ..idle()
            },
            State::NotConnected,
        ),
        (idle(), State::Ready),
        (checking.clone(), State::Scanning(Step::Checking)),
        (
            Standing {
                trouble: Some(busy),
                ..checking.clone()
            },
            State::Scanning(Step::Checking),
        ),
        (
            Standing {
                trouble: Some(Trouble::Unreachable),
                last: result(problems(1, 0)),
                ..checking
            },
            State::Attention {
                trouble: Trouble::Unreachable,
                results: true,
            },
        ),
        (
            Standing {
                trouble: Some(busy),
                ..idle()
            },
            State::Attention {
                trouble: busy,
                results: false,
            },
        ),
        (
            Standing {
                last: result(problems(1, 3)),
                ..idle()
            },
            State::Found(problems(1, 3)),
        ),
        (
            Standing {
                last: result(problems(0, 0)),
                ..idle()
            },
            State::Clean,
        ),
    ] {
        let state = state(&standing, Some(&local(Some("abc"))));
        assert_eq!(state, expected, "{standing:?}");
    }
    assert_eq!(state(&idle(), Some(&local(None))), State::NotPushed);
}

#[test]
fn a_project_without_a_repository_on_github_has_no_panel() {
    assert_eq!(contents(&idle(), &[]), None);
    let shown = contents(&idle(), &[local(Some("abc"))]).expect("a repository");
    assert_eq!(shown.repository, "example/shop-api");
    assert_eq!(shown.branch.as_deref(), Some("main"));
    let scanned_before = Standing {
        last: Some(finished(1, problems(1, 0))),
        ..idle()
    };
    assert!(
        contents(&scanned_before, &[]).is_some(),
        "results stay when the folder is gone"
    );
}

#[test]
fn results_stay_when_the_page_is_refreshed_and_go_when_scans_are_turned_off() {
    gtk_test(
        "ui::security_scan::panel::tests::results_stay_when_the_page_is_refreshed_and_go_when_scans_are_turned_off",
        || {
            let _desk = Desk::new();
            let directory = tempfile::tempdir().expect("directory");
            published_repository(directory.path());
            add_project(PROJECT, directory.path());
            turn_on(with_scans(PROJECT, |scans| {
                scans.last = Some(finished(1, problems(1, 3)));
            }));
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let section = |frame: &gtk::Box, _: &str| {
                let section = gtk::Box::new(gtk::Orientation::Vertical, 0);
                frame.append(&section);
                section
            };
            let view = view();
            let panel = Panel::new(section, &page, &view, PROJECT);
            let widget: &gtk::Widget = page.upcast_ref();
            panel.refresh();
            wait_until("the results", || shows(widget, "4 problems found"));
            panel.refresh();
            assert!(shows(widget, "4 problems found"), "{:?}", texts(widget));

            super::super::setting_changed(false);
            assert_eq!(texts(widget), Vec::<String>::new());
        },
    );
}

#[test]
fn the_panel_follows_a_scan_without_drawing_the_page_again() {
    gtk_test(
        "ui::security_scan::panel::tests::the_panel_follows_a_scan_without_drawing_the_page_again",
        || {
            let desk = Desk::connected();
            let directory = tempfile::tempdir().expect("directory");
            published_repository(directory.path());
            add_project(PROJECT, directory.path());
            let route = format!("GET /scans/{}", fake::id(1));
            desk.server.reply(&route, fake::scan(1, "running"));
            desk.server
                .reply(&fake::scans_route("POST"), fake::submitted(1));
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let view = view();
            let panel = Panel::new(|frame, _| frame.clone(), &page, &view, PROJECT);
            let widget: &gtk::Widget = page.upcast_ref();
            panel.refresh();
            wait_until("the panel", || shows(widget, "Ready to scan"));
            watch::start(PROJECT, pushed(1), false);
            assert!(shows(widget, "Scanning"), "{:?}", texts(widget));
            wait_until("the scan", || desk.server.count(&route) > 0);
            button(widget, "Stop waiting").emit_clicked();
            assert!(shows(widget, "Ready to scan"), "{:?}", texts(widget));
        },
    );
}

#[test]
fn a_scan_goes_on_while_the_page_is_closed() {
    gtk_test(
        "ui::security_scan::panel::tests::a_scan_goes_on_while_the_page_is_closed",
        || {
            let desk = Desk::connected();
            // The window's bottom bar goes on listening.
            let _window = connect_changed(|| {});
            let directory = tempfile::tempdir().expect("directory");
            published_repository(directory.path());
            add_project(PROJECT, directory.path());
            let route = format!("GET /scans/{}", fake::id(1));
            desk.server.reply(&route, fake::scan(1, "running"));
            desk.server
                .reply(&format!("{route}/report"), fake::report(1, 3));
            desk.server
                .reply(&fake::scans_route("POST"), fake::submitted(1));
            let view = view();
            let open = || {
                let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
                let panel = Panel::new(|frame, _| frame.clone(), &page, &view, PROJECT);
                panel.refresh();
                (page, panel)
            };
            let (page, panel) = open();
            wait_until("the panel", || shows(page.upcast_ref(), "Ready to scan"));
            watch::start(PROJECT, pushed(1), false);
            wait_until("the scan", || desk.server.count(&route) > 0);
            drop((page, panel));

            desk.server.reply(&route, fake::scan(1, "done"));
            wait_until("the result", || {
                standing(PROJECT).is_some_and(|standing| standing.last.is_some())
            });
            let (page, _panel) = open();
            wait_until("the results", || {
                shows(page.upcast_ref(), "4 problems found")
            });
        },
    );
}
