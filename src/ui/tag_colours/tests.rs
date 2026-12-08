// SPDX-License-Identifier: MIT

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use super::*;
use crate::test_support::gtk_test;

fn wait_until(done: impl Fn() -> bool) -> bool {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
}

fn dot_classes(dots: &gtk::Box) -> Vec<String> {
    let mut classes = Vec::new();
    let mut child = dots.first_child();
    while let Some(dot) = child {
        child = dot.next_sibling();
        classes.extend(
            dot.css_classes()
                .iter()
                .filter(|class| class.starts_with("tag-") && *class != "tag-dot")
                .map(ToString::to_string),
        );
    }
    classes
}

#[test]
fn the_stylesheet_names_every_colour_in_both_shades() {
    for light in [false, true] {
        let css = palette_css(light);
        for colour in TagColour::ALL {
            assert!(css.contains(&format!("@define-color strata_tag_{} #", colour.id())));
        }
    }
    assert_ne!(palette_css(false), palette_css(true));
}

#[test]
fn dots_show_an_items_colours_and_follow_changes_made_in_sfe() {
    gtk_test(
        "ui::tag_colours::tests::dots_show_an_items_colours_and_follow_changes_made_in_sfe",
        || {
            let directory = tempfile::tempdir().expect("folder");
            let path = directory.path().join("plan.txt");
            std::fs::write(&path, b"x").expect("file");
            if file_tags::write(&path, &["Blue".into(), "work".into()]).is_err() {
                return;
            }
            let dots = dots();
            bind(&dots, Some(&path));
            assert!(wait_until(|| dots.is_visible()), "the colour is read");
            assert_eq!(dot_classes(&dots), ["tag-blue"]);
            assert_eq!(cached(&path).map(|colours| colours.iter().count()), Some(1));

            let done = Rc::new(Cell::new(None));
            set_colour(vec![path.clone()], TagColour::Red, true, {
                let done = done.clone();
                move |failed| done.set(Some(failed))
            });
            assert!(wait_until(|| done.get().is_some()));
            assert_eq!(done.get(), Some(0));
            assert_eq!(dot_classes(&dots), ["tag-red", "tag-blue"]);
            assert_eq!(
                file_tags::read(&path).expect("tags"),
                ["Blue", "work", "Red"]
            );

            bind(&dots, None);
            assert!(!dots.is_visible(), "an unbound row shows no dots");
        },
    );
}

#[test]
fn items_that_cannot_take_tags_are_counted_as_failures() {
    gtk_test(
        "ui::tag_colours::tests::items_that_cannot_take_tags_are_counted_as_failures",
        || {
            let directory = tempfile::tempdir().expect("folder");
            let missing = directory.path().join("gone");
            let done = Rc::new(Cell::new(None));
            set_colour(vec![missing], TagColour::Green, true, {
                let done = done.clone();
                move |failed| done.set(Some(failed))
            });
            assert!(wait_until(|| done.get().is_some()));
            assert_eq!(done.get(), Some(1));
        },
    );
}
