// SPDX-License-Identifier: MIT

use std::{
    net::{Ipv4Addr, TcpStream},
    time::{Duration, Instant},
};

use gtk::prelude::*;

use super::{SendToPhoneView, error_text, remaining};
use crate::services::lan_share::{LIFETIME, Share, ShareError};

#[test]
fn each_failure_says_what_to_do() {
    assert!(error_text(&ShareError::NoNetwork).contains("same network"));
    assert_eq!(
        error_text(&ShareError::NothingToSend),
        "Choose files or folders to send."
    );
    assert!(error_text(&ShareError::FolderTooLarge).contains("10,000 items"));
    assert!(error_text(&ShareError::NoSpace).contains("free space"));
    assert!(error_text(&ShareError::Folder("denied".into())).ends_with("denied"));
    assert!(error_text(&ShareError::Network("port busy".into())).ends_with("port busy"));
}

#[test]
fn the_time_left_reads_as_minutes_and_seconds() {
    assert_eq!(remaining(Duration::from_secs(600)), "10:00");
    assert_eq!(remaining(Duration::from_secs(61)), "1:01");
    assert_eq!(remaining(Duration::from_millis(900)), "0:00");
}

fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut found = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        found.extend(descendants(&current));
    }
    found
}

fn wait_until(condition: impl Fn() -> bool, waiting_for: &str) {
    let started = Instant::now();
    while !condition() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "timed out waiting for {waiting_for}"
        );
        gtk::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_dialog_shows_the_code_and_link_and_stop_closes_the_link() {
    crate::test_support::gtk_test(
        "ui::browser::send_to_phone::view::tests::the_dialog_shows_the_code_and_link_and_stop_closes_the_link",
        || {
            let directory = tempfile::tempdir().expect("fixture");
            let file = directory.path().join("notes.txt");
            std::fs::write(&file, b"hello").expect("file");
            let share = Share::start_at(&[file], Ipv4Addr::LOCALHOST, LIFETIME).expect("share");
            let url = share.url().to_owned();
            let host = url
                .trim_start_matches("http://")
                .split('/')
                .next()
                .expect("host")
                .to_owned();
            let view = SendToPhoneView::new();
            let window = gtk::Window::builder().child(&view.widget).build();
            window.present();
            view.show(share);

            assert!(view.code.is_visible(), "the QR code shows");
            let link = descendants(view.widget.upcast_ref())
                .into_iter()
                .find_map(|widget| widget.downcast::<gtk::Entry>().ok())
                .expect("link field");
            assert_eq!(link.text(), url);
            assert!(!link.is_editable());
            assert_eq!(view.files.text(), "Sending: notes.txt");
            assert!(
                view.status
                    .text()
                    .starts_with("Waiting for your phone · stops in")
            );

            view.stop();
            assert!(
                TcpStream::connect(&host).is_err(),
                "the link stops working at once"
            );
            window.destroy();
        },
    );
}

#[test]
fn an_expired_link_is_hidden_and_explained() {
    crate::test_support::gtk_test(
        "ui::browser::send_to_phone::view::tests::an_expired_link_is_hidden_and_explained",
        || {
            let directory = tempfile::tempdir().expect("fixture");
            let file = directory.path().join("a.txt");
            std::fs::write(&file, b"a").expect("file");
            let share = Share::start_at(&[file], Ipv4Addr::LOCALHOST, Duration::from_millis(300))
                .expect("share");
            let view = SendToPhoneView::new();
            view.show(share);
            wait_until(
                || view.status.text().starts_with("The link expired"),
                "the link to expire",
            );
            assert!(!view.code.is_visible() && !view.link.is_visible());
        },
    );
}

#[test]
fn closing_while_starting_ends_the_share_once_it_starts() {
    crate::test_support::gtk_test(
        "ui::browser::send_to_phone::view::tests::closing_while_starting_ends_the_share_once_it_starts",
        || {
            let directory = tempfile::tempdir().expect("fixture");
            let file = directory.path().join("a.txt");
            std::fs::write(&file, b"a").expect("file");
            let view = SendToPhoneView::new();
            view.start(vec![file]);
            view.stop();
            pump_for(Duration::from_secs(1));
            assert!(
                view.share.borrow().is_none(),
                "no share is kept after closing"
            );
            assert!(!view.code.is_visible());
            assert_eq!(view.status.text(), "Starting…");
        },
    );
}

/// Runs the main loop long enough for a background start to finish.
fn pump_for(length: Duration) {
    let started = Instant::now();
    while started.elapsed() < length {
        gtk::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn removing_the_dialog_from_its_window_stops_the_share() {
    crate::test_support::gtk_test(
        "ui::browser::send_to_phone::view::tests::removing_the_dialog_from_its_window_stops_the_share",
        || {
            let directory = tempfile::tempdir().expect("fixture");
            let file = directory.path().join("a.txt");
            std::fs::write(&file, b"a").expect("file");
            let share = Share::start_at(&[file], Ipv4Addr::LOCALHOST, LIFETIME).expect("share");
            let host = share
                .url()
                .trim_start_matches("http://")
                .split('/')
                .next()
                .expect("host")
                .to_owned();
            let view = SendToPhoneView::new();
            view.stop_when_removed();
            let window = gtk::Window::builder().child(&view.widget).build();
            window.present();
            view.show(share);
            assert!(
                TcpStream::connect(&host).is_ok(),
                "the link works while shown"
            );
            window.destroy();
            assert!(
                TcpStream::connect(&host).is_err(),
                "the link stops with the window"
            );
        },
    );
}
