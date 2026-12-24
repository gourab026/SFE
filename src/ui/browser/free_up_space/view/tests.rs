// SPDX-License-Identifier: MIT

use std::{fs, sync::atomic::AtomicBool, time::SystemTime};

use super::*;

fn checks(view: &FreeUpSpaceView) -> Vec<gtk::CheckButton> {
    fn walk(widget: &gtk::Widget, found: &mut Vec<gtk::CheckButton>) {
        let mut child = widget.first_child();
        while let Some(current) = child {
            match current.clone().downcast::<gtk::CheckButton>() {
                Ok(check) => found.push(check),
                Err(_) => walk(&current, found),
            }
            child = current.next_sibling();
        }
    }
    let mut found = Vec::new();
    walk(view.groups_box.upcast_ref(), &mut found);
    found
}

#[test]
fn nothing_starts_chosen_and_moving_waits_for_a_choice() {
    crate::test_support::gtk_test(
        "ui::browser::free_up_space::view::tests::nothing_starts_chosen_and_moving_waits_for_a_choice",
        || {
            let dir = tempfile::tempdir().expect("home");
            let home = dir.path().join("home");
            let roots = Roots {
                cache: home.join(".cache"),
                downloads: None,
                trash: home.join(".local/share/Trash/files"),
                keep: Vec::new(),
                home: home.clone(),
            };
            for (name, size) in [("app-a", 3 << 20), ("app-b", 2 << 20)] {
                let folder = roots.cache.join(name);
                fs::create_dir_all(&folder).expect("cache");
                fs::write(folder.join("data.bin"), vec![1u8; size]).expect("data");
            }
            fs::create_dir_all(&roots.trash).expect("trash");
            fs::write(roots.trash.join("old.txt"), vec![1u8; 8192]).expect("trashed");
            let report = cleanup::scan(
                &roots,
                SystemTime::now(),
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .expect("report");

            let trash = gtk::Button::new();
            let view = FreeUpSpaceView::new(trash.clone());
            view.show(report);
            let listed = checks(&view);
            assert_eq!(listed.len(), 2);
            assert!(listed.iter().all(|check| !check.is_active()));
            let first = listed[0].label().unwrap_or_default();
            assert!(first.contains("app-a"), "largest first: {first}");
            assert!(first.contains("in use"), "{first}");
            assert!(!trash.is_sensitive(), "nothing to move yet");
            assert!(
                view.empty_trash.parent().is_some(),
                "the Trash section shows"
            );

            listed[1].set_active(true);
            assert!(trash.is_sensitive());
            assert!(view.total.text().starts_with("Chosen:"));
            listed[1].set_active(false);
            assert!(!trash.is_sensitive());
            assert_eq!(view.total.text(), "");

            listed[0].set_active(true);
            let moved = Rc::new(RefCell::new(None));
            let sink = moved.clone();
            view.confirm(move |paths| *sink.borrow_mut() = Some(paths));
            let context = glib::MainContext::default();
            while moved.borrow().is_none() {
                context.iteration(true);
            }
            assert_eq!(
                moved.borrow().clone().unwrap_or_default(),
                [roots.cache.join("app-a")]
            );
        },
    );
}

#[test]
fn an_empty_home_says_there_is_nothing_to_clean() {
    crate::test_support::gtk_test(
        "ui::browser::free_up_space::view::tests::an_empty_home_says_there_is_nothing_to_clean",
        || {
            let view = FreeUpSpaceView::new(gtk::Button::new());
            view.show(Report::default());
            assert_eq!(view.status.text(), "Nothing to clean up.");
            assert!(!view.scroll.is_visible());
            assert!(view.empty_trash.parent().is_none());
        },
    );
}

#[test]
fn a_project_folder_names_its_project_size_and_last_change() {
    crate::test_support::gtk_test(
        "ui::browser::free_up_space::view::tests::a_project_folder_names_its_project_size_and_last_change",
        || {
            let dir = tempfile::tempdir().expect("home");
            let home = dir.path().join("home");
            let modules = home.join("code/shop/node_modules");
            fs::create_dir_all(&modules).expect("modules");
            fs::write(modules.join("a.js"), vec![1u8; 2 << 20]).expect("module");
            fs::write(home.join("code/shop/yarn.lock"), "").expect("lock");
            let roots = Roots {
                cache: home.join(".cache"),
                downloads: None,
                trash: home.join(".local/share/Trash/files"),
                keep: Vec::new(),
                home,
            };
            let report = cleanup::scan(
                &roots,
                SystemTime::now(),
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .expect("report");
            let trash = gtk::Button::new();
            let view = FreeUpSpaceView::new(trash.clone());
            view.show(report);

            let listed = checks(&view);
            assert_eq!(listed.len(), 1);
            let text = listed[0].label().unwrap_or_default();
            for part in ["code/shop", "node_modules", "last changed", "in use"] {
                assert!(text.contains(part), "{part}: {text}");
            }
            assert!(!listed[0].is_active() && !trash.is_sensitive());
        },
    );
}
