// SPDX-License-Identifier: MIT

use super::{
    super::tests::{
        Desk, add_project, button, id, published_repository, shows, texts, view, wait_until,
    },
    *,
};
use crate::{
    services::sentrint::Id,
    test_support::{
        gtk_test,
        scan_server::{self as fake, Reply},
    },
};

const PROJECT: &str = "shop";

fn known(scans_left: u32, scanned: &[u32]) -> Known {
    let scans = scanned.iter().map(|number| {
        serde_json::from_value(fake::scan(*number, "done")).expect("a scan of the service")
    });
    Known {
        scans_left,
        workspace: Id::parse(fake::WORKSPACE).expect("identifier"),
        scans: scans.collect(),
    }
}

#[test]
fn a_scan_is_only_used_up_for_a_new_commit_or_on_request() {
    let commit = Commit {
        id: fake::commit(1),
        time: 0,
        subject: "First version".to_owned(),
    };
    let ask = |known: &Known, force| match offer(Some(known), Some(&commit), force) {
        Offer::Show(scan) => {
            assert_eq!(scan.id, id(1));
            None
        }
        offer => Some(offer),
    };
    assert_eq!(ask(&known(12, &[2]), false), Some(Offer::Scan { left: 12 }));
    assert_eq!(ask(&known(12, &[2, 1]), false), None);
    assert_eq!(
        ask(&known(12, &[2, 1]), true),
        Some(Offer::Scan { left: 12 })
    );
    assert_eq!(ask(&known(0, &[1]), false), None);
    assert_eq!(ask(&known(0, &[1]), true), Some(Offer::NoneLeft));
    assert_eq!(ask(&known(0, &[]), false), Some(Offer::NoneLeft));
    assert_eq!(offer(None, Some(&commit), false), Offer::Wait);
    assert_eq!(offer(Some(&known(12, &[])), None, true), Offer::Wait);
}

/// Opens the dialog for a project whose only commit is on GitHub, as scan 1.
fn with_dialog(prepare: impl FnOnce(&Desk), check: impl FnOnce(&Desk, &gtk::Widget, &str)) {
    let desk = Desk::connected();
    let directory = tempfile::tempdir().expect("directory");
    let commit = published_repository(directory.path());
    add_project(PROJECT, directory.path());
    let mut earlier = fake::scan(1, "done");
    earlier["commit_sha"] = commit.clone().into();
    desk.server
        .reply(&fake::scans_route("GET"), fake::page(&[earlier]));
    prepare(&desk);
    let view = view();
    // Dialogs are shown in the window's own overlay.
    let host = gtk::Overlay::builder().child(&view.widget()).build();
    let window = gtk::Window::builder().child(&host).build();
    crate::test_support::present_window(&window);
    show(&view, PROJECT);
    let host: &gtk::Widget = host.upcast_ref();
    assert!(shows(host, "New scan"), "{:?}", texts(host));
    check(&desk, host, &commit);
    window.destroy();
}

#[test]
fn a_scanned_commit_offers_its_results_and_a_new_scan_only_on_request() {
    gtk_test(
        "ui::security_scan::new_scan::tests::a_scanned_commit_offers_its_results_and_a_new_scan_only_on_request",
        || {
            let post = fake::scans_route("POST");
            let prepare = |desk: &Desk| {
                desk.server.reply(&post, fake::submitted(2));
                let route = format!("GET /scans/{}", fake::id(2));
                desk.server.reply(&route, fake::scan(2, "running"));
            };
            with_dialog(prepare, |desk, dialog, commit| {
                wait_until("the answer", || shows(dialog, "Already scanned"));
                assert!(shows(dialog, "Show results"));
                button(dialog, "Scan again").emit_clicked();
                assert!(
                    shows(dialog, "Uses 1 of your 12 scans left"),
                    "{:?}",
                    texts(dialog)
                );
                assert_eq!(desk.server.count(&post), 0);
                button(dialog, "Scan").emit_clicked();
                wait_until("the request", || desk.server.count(&post) == 1);
                let requests = desk.server.requests();
                let sent = requests.iter().find(|request| request.route == post);
                let body = &sent.expect("request").body;
                let body: serde_json::Value = serde_json::from_str(body).expect("JSON");
                assert_eq!(body["commit_sha"], commit);
                assert_eq!(body["branch"], "main");
                assert_eq!(body["force"], true);
            });
        },
    );
}

#[test]
fn a_dialog_that_got_no_answer_says_so_and_sends_nothing() {
    gtk_test(
        "ui::security_scan::new_scan::tests::a_dialog_that_got_no_answer_says_so_and_sends_nothing",
        || {
            let prepare = |desk: &Desk| desk.server.replies("GET /account", vec![Reply::HangUp]);
            with_dialog(prepare, |_, dialog, _| {
                wait_until("the trouble", || shows(dialog, "Can’t reach Sentrint"));
                assert!(!button(dialog, "Scan").is_sensitive());
            });
        },
    );
}
