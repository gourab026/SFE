// SPDX-License-Identifier: MIT

use std::time::{Duration, Instant};

use super::{
    super::tests::{
        Desk, button, descendants, finished, id, problems, shows, texts, turn_on, view, wait_until,
        with_scans,
    },
    *,
};
use crate::{
    services::sentrint::{Problems, Saved},
    test_support::{
        gtk_test,
        scan_server::{self as fake, Reply},
    },
};

const PROJECT: &str = "shop";

struct Open {
    desk: Desk,
    view: BrowserView,
    page: gtk::Widget,
    window: gtk::Window,
}

fn open(saved: Saved, prepare: impl FnOnce(&Desk)) -> Open {
    let desk = Desk::connected();
    super::super::setting_changed(false);
    // Results of a project that does not exist are forgotten.
    let folder = tempfile::tempdir().expect("project folder");
    super::super::tests::add_project(PROJECT, folder.path());
    prepare(&desk);
    turn_on(saved);
    let view = view();
    let page = build(&view, PROJECT);
    let window = gtk::Window::builder().child(&page).build();
    crate::test_support::present_window(&window);
    Open {
        desk,
        view,
        page,
        window,
    }
}

impl Open {
    fn wait_for(&self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !shows(&self.page, text) && Instant::now() < deadline {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            shows(&self.page, text),
            "no {text:?}: {:?}",
            texts(&self.page)
        );
    }
}

fn with_results(problems: Problems) -> Saved {
    with_scans(PROJECT, |scans| scans.last = Some(finished(1, problems)))
}

fn report_route() -> String {
    format!("GET /scans/{}/report", fake::id(1))
}

fn detail_route(number: u32) -> String {
    format!("GET /findings/{}", fake::id(number))
}

#[test]
fn results_are_listed_filtered_and_explained_and_kept_for_the_next_visit() {
    gtk_test(
        "ui::security_scan::problems_page::tests::results_are_listed_filtered_and_explained_and_kept_for_the_next_visit",
        || {
            let markup = "<b>Weak</b> hash &amp; more";
            let open = open(with_results(problems(1, 1)), |desk| {
                desk.server.reply(&report_route(), fake::report(1, 1));
                let findings = [
                    fake::finding(
                        1,
                        "src/orders.py",
                        "CRITICAL",
                        "Open query. Anyone can read it.",
                    ),
                    fake::finding(2, "web/app.py", "LOW", markup),
                ];
                desk.server.reply("GET /findings", fake::page(&findings));
                let mut detail = findings[0].clone();
                detail["suggestion"] = "Use a parameter.".into();
                detail["guidance_locked"] = false.into();
                desk.server.reply(&detail_route(1), detail);
                let mut locked = findings[1].clone();
                locked["suggestion"] = serde_json::Value::Null;
                locked["guidance_locked"] = true.into();
                desk.server.reply(&detail_route(2), locked);
            });
            let page = &open.page;
            open.wait_for("Use a parameter.");
            assert!(shows(page, "2 problems found") && shows(page, "Showing 2 of 2"));
            assert!(shows(page, "Anyone can read it."));
            assert!(shows(page, markup), "shown as it is: {:?}", texts(page));
            assert_eq!(
                open.desk.server.count(&detail_route(2)),
                0,
                "not opened yet"
            );

            let search: gtk::Entry = descendants(page)
                .into_iter()
                .find_map(|widget| widget.downcast().ok())
                .expect("search field");
            search.set_text("app.py");
            assert!(shows(page, "Showing 1 of 2"), "{:?}", texts(page));
            wait_until("the other fix", || {
                shows(page, "Your Sentrint plan does not include this.")
            });
            button(page, "Clear filters").emit_clicked();
            assert!(shows(page, "Showing 2 of 2") && search.text().is_empty());

            let again = build(&open.view, PROJECT);
            open.window.set_child(Some(&again));
            wait_until("the same results", || shows(&again, "Showing 2 of 2"));
            assert_eq!(open.desk.server.count(&report_route()), 1);
            open.window.destroy();
        },
    );
}

#[test]
fn results_the_service_no_longer_has_say_so() {
    gtk_test(
        "ui::security_scan::problems_page::tests::results_the_service_no_longer_has_say_so",
        || {
            let open = open(with_results(problems(1, 0)), |desk| {
                let gone = vec![Reply::Refuse(404, "scan_not_found")];
                desk.server.replies(&report_route(), gone);
            });
            open.wait_for("Sentrint no longer has these results");
            open.window.destroy();
        },
    );
}

#[test]
fn an_answer_that_did_not_come_can_be_asked_for_again() {
    gtk_test(
        "ui::security_scan::problems_page::tests::an_answer_that_did_not_come_can_be_asked_for_again",
        || {
            let open = open(with_results(problems(0, 0)), |desk| {
                let answers = vec![Reply::HangUp, Reply::Body(fake::report(0, 0))];
                desk.server.replies(&report_route(), answers);
                desk.server.reply("GET /findings", fake::page(&[]));
            });
            open.wait_for("Can’t reach Sentrint");
            button(&open.page, "Try again").emit_clicked();
            open.wait_for("Moderate risk");
            open.window.destroy();
        },
    );
}

#[test]
fn the_page_is_left_when_scans_are_turned_off() {
    gtk_test(
        "ui::security_scan::problems_page::tests::the_page_is_left_when_scans_are_turned_off",
        || {
            let open = open(with_scans(PROJECT, |_| {}), |_| {});
            let page = Location::for_scan_page(ScanPage::Results(PROJECT)).expect("page");
            open.view.navigate_location(page.clone());
            wait_until("the page", || {
                open.view.browser().active_location().as_ref() == Some(&page)
            });
            assert!(shows(&open.page, "This project has no results yet"));
            super::super::setting_changed(false);
            wait_until("the project's page", || {
                open.view.browser().active_location() == Location::project(PROJECT)
            });
            open.window.destroy();
        },
    );
}

#[test]
fn scans_of_the_branch_make_the_history() {
    gtk_test(
        "ui::security_scan::problems_page::tests::scans_of_the_branch_make_the_history",
        || {
            let directory = tempfile::tempdir().expect("directory");
            let commit = super::super::tests::published_repository(directory.path());
            let mut last = finished(1, problems(1, 0));
            let of = super::super::tests::pushed(1);
            let of = crate::services::sentrint::Pushed {
                top: directory.path().into(),
                ..of
            };
            last.of = ScannedCommit::new(of, last.of.workspace, id(1)).expect("folder");
            let saved = with_scans(PROJECT, |scans| scans.last = Some(last));
            let open = open(saved, |desk| {
                let mut earlier = fake::scan(2, "done");
                earlier["commit_sha"] = commit.into();
                let scans = [fake::scan(1, "done"), earlier, fake::scan(3, "done")];
                desk.server
                    .reply(&fake::scans_route("GET"), fake::page(&scans));
                for number in 1..=3 {
                    let report = format!("GET /scans/{}/report", fake::id(number));
                    desk.server.reply(&report, fake::report(number, 0));
                }
                desk.server.reply("GET /findings", fake::page(&[]));
            });
            wait_until("the history", || {
                HISTORY.with(|history| history.borrow().contains_key(&id(1)))
            });
            let problems: Vec<_> = HISTORY.with(|history| {
                let history = history.borrow();
                history[&id(1)].iter().map(|point| point.problems).collect()
            });
            assert_eq!(problems, [2, 1], "scan 3 is of another branch");
            open.window.destroy();
        },
    );
}
