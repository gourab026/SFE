// SPDX-License-Identifier: MIT

use std::{
    cell::RefCell,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

use super::*;

fn until(done: impl Fn() -> bool) {
    let limit = Instant::now() + Duration::from_secs(10);
    while !done() && Instant::now() < limit {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(done(), "it took too long");
}

fn note(log: &Rc<RefCell<Vec<String>>>, text: &str) {
    log.borrow_mut().push(text.to_owned());
}

#[test]
fn work_in_one_repository_runs_in_order_and_ends_with_a_new_look() {
    crate::test_support::gtk_test(
        "ui::projects::git::work::tests::work_in_one_repository_runs_in_order_and_ends_with_a_new_look",
        || {
            let (top, other) = (Path::new("/one"), Path::new("/two"));
            let log = Rc::new(RefCell::new(Vec::new()));
            let (release, held) = mpsc::channel::<()>();
            let first = log.clone();
            queue(
                top,
                move || held.recv_timeout(Duration::from_secs(10)).is_ok(),
                move |released| {
                    assert_eq!(released, Some(true));
                    note(&first, "first");
                },
            );
            let second = log.clone();
            queue(top, || (), move |_| note(&second, "second"));
            let looked = log.clone();
            when_idle(top, move || note(&looked, "look"));
            let elsewhere = log.clone();
            queue(other, || (), move |_| note(&elsewhere, "other"));

            until(|| !log.borrow().is_empty());
            assert_eq!(
                *log.borrow(),
                ["other"],
                "repositories do not wait for each other"
            );
            assert!(is_busy(top) && !is_busy(other));
            release.send(()).expect("release");
            until(|| !is_busy(top) && log.borrow().len() == 4);
            assert_eq!(*log.borrow(), ["other", "first", "second", "look"]);
        },
    );
}

#[test]
fn a_panic_does_not_block_what_comes_after_it() {
    crate::test_support::gtk_test(
        "ui::projects::git::work::tests::a_panic_does_not_block_what_comes_after_it",
        || {
            let top = Path::new("/one");
            let log = Rc::new(RefCell::new(Vec::new()));
            let failed = log.clone();
            let broken = || -> usize { panic!("on purpose") };
            queue(top, broken, move |result| {
                assert_eq!(result, None);
                note(&failed, "failed");
            });
            let after = log.clone();
            queue(top, || (), move |_| note(&after, "after"));
            until(|| log.borrow().len() == 2);
            assert_eq!(*log.borrow(), ["failed", "after"]);
        },
    );
}
